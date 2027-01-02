//! The workspace (tabs, isolated sessions, profiles, panes) and what makes an isolated session
//! really isolated.
//!
//! **The workspace** lives in `workspace.bin`, encrypted with a backup copy, like the other private
//! files (`persist.rs`). It is readable only while the app is unlocked. The first time it is used
//! after an upgrade it brings over what the older interfaces kept (kv `workspace`, then kv `app`).
//! The rules (limits, profiles, which panes may be open) are in `threadix_storage::workspace`.
//!
//! **Isolation.** Every isolated session is a WebView2 *profile* of its own inside the engine's
//! working folder (`vault::work_dir()`): its cookies, local storage and cache live in
//! `WV2Profile_<name>` next to, never mixed with, those of the shared tabs. The profile name is
//! derived from the session id (`profile_bytes`), so the same session always lands in the same
//! profile and two sessions never do. One browser process serves all profiles, so twelve sessions do
//! not cost twelve browsers. See HANDOFF.md for why this and not one data folder per session.
//!
//! Isolation fails closed: if the engine cannot give a page its own profile (a WebView2 runtime older
//! than 101 quietly ignores the request), the page is not created.
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager, State};
use threadix_security::sealed::TypedFile;
use threadix_storage::{
    address::SearchEngine,
    workspace::{
        resolve_session_input, resolve_tab_input, valid_id, IsolatedEdit, IsolatedSession, Profile,
        Tab, Workspace,
    },
};

use crate::{
    persist::{guard, KeySource, Persisted, Status},
    security::Security,
    store::Store,
    vault,
};

const WORKSPACE_AAD: &[u8] = b"threadix/workspace/v1";
/// Longest address-bar text a command accepts.
const MAX_INPUT: usize = 4096;
/// Waits between attempts to delete a removed session's engine profile. The engine releases a
/// closed page's files a moment after the close, so the first try may fail.
#[cfg_attr(not(windows), allow(dead_code))]
const RETRY_DELAYS_MS: [u64; 5] = [300, 1_000, 3_000, 8_000, 20_000];
/// The oldest WebView2 runtime that honours a per-page profile.
#[cfg_attr(not(windows), allow(dead_code))]
const MIN_RUNTIME_MAJOR: u32 = 101;

// ---- which profile does a page get? ----------------------------------------------------------

/// Where a page keeps its logins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The profile every shared tab (and the interface) uses.
    Shared,
    /// A profile of its own, named by the session id.
    Isolated(String),
}

/// The only two kinds of page the app creates: `tab-<id>` (shared) and `pane-iso-<id>` (a session).
/// The profile comes from the label, so a session's page can never be created in the shared profile
/// by leaving the argument out or getting it wrong; if the caller does name a profile it must agree.
pub fn target_for(label: &str, profile: Option<&str>) -> Result<Target, String> {
    let from_label = if let Some(id) = label.strip_prefix("pane-iso-") {
        if !valid_id(id) {
            return Err("invalid view label".into());
        }
        Target::Isolated(id.to_string())
    } else if label.strip_prefix("tab-").is_some_and(valid_id) {
        Target::Shared
    } else {
        return Err("invalid view label".into());
    };
    match (profile, &from_label) {
        (None, _) => Ok(from_label),
        (Some("shared"), Target::Shared) => Ok(from_label),
        (Some(p), Target::Isolated(id)) if p.strip_prefix("isolated:") == Some(id.as_str()) => {
            Ok(from_label)
        }
        _ => Err("this page does not belong in that profile".into()),
    }
}

/// The 16 bytes that name a session's engine profile. The length goes first, so two different ids
/// can never give the same bytes (and so never the same profile).
pub fn profile_bytes(id: &str) -> Option<[u8; 16]> {
    if !valid_id(id) {
        return None;
    }
    let mut b = [0u8; 16];
    b[0] = u8::try_from(id.len()).ok()?;
    b[1..=id.len()].copy_from_slice(id.as_bytes());
    Some(b)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn runtime_supports_profiles(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|major| major.trim().parse::<u32>().ok())
        .is_some_and(|major| major >= MIN_RUNTIME_MAJOR)
}

/// Can this computer give a page a profile of its own? Asked before every isolated page is created,
/// because without it the page would silently share the shared logins. Windows only: the check reads
/// the installed WebView2 runtime. (An older runtime ignores a profile request instead of failing.)
#[cfg(windows)]
pub fn isolation_available() -> Result<(), String> {
    match tauri::webview_version() {
        Ok(v) if runtime_supports_profiles(&v) => Ok(()),
        Ok(_) => Err(
            "Isolated sessions need a newer WebView2 runtime. Update Microsoft Edge WebView2 and try again."
                .into(),
        ),
        Err(_) => Err(
            "The web engine's version could not be read, so an isolated session was not opened."
                .into(),
        ),
    }
}

#[cfg(not(windows))]
pub fn isolation_available() -> Result<(), String> {
    Err("Isolated sessions need Windows.".into())
}

/// Which other pages follow a scroll in `label`: the panes open beside it, given `open`, the ids of
/// the open panes (always sessions of the shown profile). A tab, a closed pane and a session of
/// another profile neither lead nor follow. Asked only while "Sync scrolling" is on: with it, a page
/// can move the others and learn how far down they are, which sessions otherwise never share.
pub fn scroll_peers(label: &str, open: &[String]) -> Vec<String> {
    let Some(id) = label.strip_prefix("pane-iso-") else {
        return Vec::new();
    };
    if !open.iter().any(|p| p == id) {
        return Vec::new();
    }
    open.iter()
        .filter(|p| *p != id)
        .map(|p| format!("pane-iso-{p}"))
        .collect()
}

// ---- the state -------------------------------------------------------------------------------

pub struct WorkspaceState {
    doc: Persisted<Workspace>,
    /// One legacy import at a time.
    import: Mutex<()>,
    /// Held while the saved logins are put back into live isolated pages, so a lock waits for it.
    restoring: Mutex<()>,
}

impl WorkspaceState {
    /// Nothing is read here: the file is opened on the first use after an unlock.
    pub fn new(dir: &Path, keys: Arc<dyn KeySource>, status: Option<Status>) -> Self {
        Self {
            doc: Persisted::new(
                TypedFile::new(
                    dir.join("workspace.bin"),
                    dir.join("workspace.bak"),
                    WORKSPACE_AAD,
                    "workspace",
                ),
                "tabs and sessions",
                keys,
            )
            .with_status(status),
            import: Mutex::new(()),
            restoring: Mutex::new(()),
        }
    }

    /// Brings over what an older interface kept, once. `legacy` is asked at most once per file and
    /// is never called while the workspace's own lock is held.
    fn import_once(&self, legacy: &dyn Fn() -> Option<Workspace>) -> Result<(), String> {
        let _one_at_a_time = guard(&self.import);
        let needed = self
            .doc
            .read(|w| !w.legacy_imported)
            .ok_or_else(|| "locked".to_string())?;
        if !needed {
            return Ok(());
        }
        let imported = legacy();
        self.doc.edit(|w| {
            if !w.legacy_imported {
                match imported {
                    Some(found) => *w = found,
                    None => w.legacy_imported = true,
                }
            }
        });
        let _ = self.doc.save(); // a failure is kept as a note and retried on the next change
        Ok(())
    }

    /// A change that is on disk when this returns, as the tests expect.
    #[cfg(test)]
    pub fn mutate<R>(
        &self,
        legacy: &dyn Fn() -> Option<Workspace>,
        f: impl FnOnce(&mut Workspace) -> Result<R, String>,
    ) -> Result<(R, Workspace), String> {
        let done = self.change(legacy, f)?;
        self.save();
        Ok(done)
    }

    /// Writes what has changed. Several changes waiting are written once.
    pub fn save(&self) {
        let _ = self.doc.save();
    }

    /// `mutate` without waiting for the disk.
    fn change<R>(
        &self,
        legacy: &dyn Fn() -> Option<Workspace>,
        f: impl FnOnce(&mut Workspace) -> Result<R, String>,
    ) -> Result<(R, Workspace), String> {
        self.import_once(legacy)?;
        let out = self
            .doc
            .edit(|w| {
                let r = f(w);
                w.sanitize();
                r
            })
            .ok_or_else(|| "locked".to_string())?;
        let value = out?;
        let snapshot = self
            .doc
            .read(Workspace::clone)
            .ok_or_else(|| "locked".to_string())?;
        Ok((value, snapshot))
    }

    /// The ids of every isolated session; empty while locked.
    pub fn session_ids(&self) -> Vec<String> {
        self.doc
            .read(|w| w.isolated.iter().map(|s| s.id.clone()).collect())
            .unwrap_or_default()
    }

    /// The sessions on screen as panes; empty while locked.
    pub fn open_panes(&self) -> Vec<String> {
        self.doc.read(|w| w.panes.clone()).unwrap_or_default()
    }

    /// Does this session exist? Asked before a session's page is created.
    pub fn has_session(&self, id: &str) -> Result<bool, String> {
        self.doc
            .read(|w| w.session(id).is_some())
            .ok_or_else(|| "locked".to_string())
    }

    /// The lock: save what is unsaved, then empty memory. Runs while the vault key is still held.
    /// True if a failed save meant changes were lost.
    pub fn flush_and_forget(&self) -> bool {
        self.doc.flush_and_forget()
    }

    pub fn saves_failing(&self) -> bool {
        self.doc.failing()
    }

    /// Writes what an earlier failed save left behind.
    pub fn retry_save(&self) {
        let _ = self.doc.save();
    }

    pub fn take_notes(&self) -> Vec<String> {
        self.doc.take_notes()
    }
}

// ---- what the interface sees -----------------------------------------------------------------

/// The `Workspace` of docs/plan/CONTRACT.md, exactly: no more fields than it names.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsView {
    tabs: Vec<Tab>,
    active_tab: Option<String>,
    isolated: Vec<IsolatedSession>,
    profiles: Vec<Profile>,
    active_profile: String,
    panes: Vec<String>,
    weights: BTreeMap<String, f32>,
}

impl From<Workspace> for WsView {
    fn from(w: Workspace) -> Self {
        Self {
            tabs: w.tabs,
            active_tab: w.active_tab,
            isolated: w.isolated,
            profiles: w.profiles,
            active_profile: w.active_profile,
            panes: w.panes,
            weights: w.weights,
        }
    }
}

fn engine(app: &AppHandle) -> SearchEngine {
    app.try_state::<Store>()
        .and_then(|s| s.string("searchEngine"))
        .and_then(|v| serde_json::from_value(Value::String(v)).ok())
        .unwrap_or_default()
}

/// What the older interfaces saved: the sessions interface's stand-in (`workspace`) wins over the
/// first interface's tabs (`app`).
fn legacy_import(app: &AppHandle) -> Option<Workspace> {
    let store = app.try_state::<Store>()?;
    if let Ok(Some(raw)) = store.kv_get("workspace") {
        if let Some(w) = Workspace::from_interface_json(&raw) {
            return Some(w);
        }
    }
    if let Ok(Some(raw)) = store.kv_get("app") {
        return Workspace::from_m1_json(&raw);
    }
    None
}

fn check_len(s: &str) -> Result<(), String> {
    if s.len() > MAX_INPUT {
        return Err("That is too long".into());
    }
    Ok(())
}

fn run<R>(
    app: &AppHandle,
    st: &WorkspaceState,
    f: impl FnOnce(&mut Workspace, SearchEngine) -> Result<R, String>,
) -> Result<(R, WsView), String> {
    let engine = engine(app);
    let legacy = || legacy_import(app);
    let (r, w) = st.change(&legacy, |w| f(w, engine))?;
    // The answer does not wait for the encrypted write and flush, which made opening and closing
    // tabs lag. A lock or quit still writes anything outstanding before it finishes.
    let later = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(st) = later.try_state::<WorkspaceState>() {
            st.save();
        }
    });
    Ok((r, WsView::from(w)))
}

fn text(e: threadix_storage::Error) -> String {
    e.to_string()
}

// ---- removing a session's data ---------------------------------------------------------------

/// A session (or a whole profile of them) was removed: close its pages, delete its saved logins and
/// delete its engine profile. Called after the workspace was saved without them.
fn wipe_sessions(app: &AppHandle, ids: Vec<String>) {
    for id in &ids {
        if let Some(wv) = app.get_webview(&format!("pane-iso-{id}")) {
            let _ = wv.close();
        }
        vault::forget_session(app, id);
    }
    remove_profiles_later(app, ids);
}

/// Where the removed sessions whose engine profile is still on disk are remembered, encrypted.
const WIPES: &str = "sessionWipes";
#[cfg_attr(not(windows), allow(dead_code))]
static WIPES_BUSY: Mutex<()> = Mutex::new(());

fn wipes(store: &Store) -> Vec<String> {
    let saved = store.kv_get(WIPES).ok().flatten();
    saved
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Changes that list. Nothing is written when it stays the same.
#[cfg_attr(not(windows), allow(dead_code))]
fn change_wipes(app: &AppHandle, change: impl FnOnce(&mut Vec<String>)) {
    let Some(store) = app.try_state::<Store>() else {
        return;
    };
    let _one_at_a_time = guard(&WIPES_BUSY);
    let before = wipes(&store);
    let mut now = before.clone();
    change(&mut now);
    now.sort();
    now.dedup();
    if now != before {
        let _ = store.kv_set(WIPES, json!(now).to_string());
    }
}

/// Deletes the engine profiles of removed sessions, retrying while the engine still holds the files.
/// They are written down first and crossed off one by one, so whatever is left (the app was closed
/// or locked meanwhile) is tried again after the next unlock.
fn remove_profiles_later(app: &AppHandle, ids: Vec<String>) {
    // WINDOWS-ONLY: `AppHandle::remove_profile` exists only on Windows and Apple builds.
    #[cfg(windows)]
    {
        if ids.is_empty() {
            return;
        }
        let app = app.clone();
        std::thread::spawn(move || {
            change_wipes(&app, |w| w.extend(ids.iter().cloned()));
            for id in ids {
                let Some(bytes) = profile_bytes(&id) else {
                    continue;
                };
                let mut removed = false;
                for wait in RETRY_DELAYS_MS {
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    if tauri::async_runtime::block_on(app.remove_profile(bytes)).is_ok() {
                        removed = true;
                        break;
                    }
                }
                if removed {
                    change_wipes(&app, |w| w.retain(|x| *x != id));
                }
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (app, ids);
}

// ---- lock and unlock -------------------------------------------------------------------------

/// Runs from `Security::lock` while the key is still held.
fn on_lock(app: &AppHandle) {
    let Some(st) = app.try_state::<WorkspaceState>() else {
        return;
    };
    // Wait for logins being put back, so the pages hand over complete cookies to the vault.
    let _restoring = guard(&st.restoring);
    if st.flush_and_forget() {
        crate::diag::lost_on_lock();
    }
}

/// Profiles of removed sessions that are still on disk from an earlier time.
fn on_unlock(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(store) = app.try_state::<Store>() else {
            return;
        };
        // The first unlock comes before the window, which the engine needs.
        for _ in 0..60 {
            if app.get_webview("ui").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        remove_profiles_later(&app, wipes(&store));
    });
}

/// Hooks the lock. Call once in `setup`, after `Store` and `Security` are managed and
/// BEFORE `vault::install`, so that this lock hook runs first.
pub fn install(app: &AppHandle) {
    let Some(store) = app.try_state::<Store>() else {
        return;
    };
    app.manage(WorkspaceState::new(
        &store.dir,
        store.keys(),
        store.status(),
    ));
    if let Some(sec) = app.try_state::<Security>() {
        let a = app.clone();
        sec.on_lock(move |_| on_lock(&a));
        let a = app.clone();
        sec.on_unlock(move || on_unlock(&a));
    }
}

// ---- commands (docs/plan/CONTRACT.md, Workspace) ---------------------------------------------

#[tauri::command]
pub async fn ws_get(app: AppHandle, st: State<'_, WorkspaceState>) -> Result<WsView, String> {
    Ok(run(&app, &st, |_, _| Ok(()))?.1)
}

#[tauri::command]
pub async fn tab_open(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    input: String,
    activate: Option<bool>,
    after: Option<String>,
    private: Option<bool>,
) -> Result<WsView, String> {
    check_len(&input)?;
    Ok(run(&app, &st, |w, engine| {
        let url = resolve_tab_input(&input, engine).map_err(text)?;
        let tab = w
            .open_tab(&url, activate.unwrap_or(false), after.as_deref())
            .map_err(text)?;
        if private.unwrap_or(false) {
            w.make_private(&tab.id).map_err(text)?;
        }
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn tab_close(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
) -> Result<WsView, String> {
    Ok(run(&app, &st, |w, _| {
        w.close_tab(&id);
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn tab_activate(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
) -> Result<WsView, String> {
    Ok(run(&app, &st, |w, _| {
        w.activate_tab(&id);
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn tab_move(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
    to: usize,
) -> Result<WsView, String> {
    Ok(run(&app, &st, |w, _| {
        w.move_tab(&id, to);
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn tab_update(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
    url: Option<String>,
    title: Option<String>,
) -> Result<WsView, String> {
    for s in url.iter().chain(title.iter()) {
        check_len(s)?;
    }
    Ok(run(&app, &st, |w, _| {
        w.update_tab(&id, url.as_deref(), title.as_deref());
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn isolated_add(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    name: String,
    input: String,
    color: Option<String>,
) -> Result<WsView, String> {
    check_len(&input)?;
    check_len(&name)?;
    Ok(run(&app, &st, |w, engine| {
        let url = resolve_session_input(&input, engine).map_err(text)?;
        w.add_isolated(&name, &url, color.as_deref())
            .map(|_| ())
            .map_err(text)
    })?
    .1)
}

#[tauri::command]
pub async fn isolated_edit(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
    edit: IsolatedEdit,
) -> Result<WsView, String> {
    for s in edit.url.iter().chain(edit.name.iter()) {
        check_len(s)?;
    }
    Ok(run(&app, &st, |w, engine| {
        let mut edit = edit;
        if let Some(input) = edit.url.take() {
            edit.url = Some(resolve_session_input(&input, engine).map_err(text)?);
        }
        w.edit_isolated(&id, &edit).map(|_| ()).map_err(text)
    })?
    .1)
}

#[tauri::command]
pub async fn isolated_remove(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
) -> Result<WsView, String> {
    let (removed, view) = run(&app, &st, |w, _| Ok(w.remove_isolated(&id)))?;
    if removed {
        wipe_sessions(&app, vec![id]);
    }
    Ok(view)
}

#[tauri::command]
pub async fn isolated_move(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
    to: usize,
) -> Result<WsView, String> {
    Ok(run(&app, &st, |w, _| {
        w.move_isolated(&id, to);
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn pane_toggle(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
) -> Result<WsView, String> {
    Ok(run(&app, &st, |w, _| {
        w.toggle_pane(&id).map(|_| ()).map_err(text)
    })?
    .1)
}

#[tauri::command]
pub async fn pane_weights_set(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    weights: BTreeMap<String, f32>,
) -> Result<WsView, String> {
    if weights.len() > 64 {
        return Err("Too many widths".into());
    }
    Ok(run(&app, &st, |w, _| {
        w.set_weights(weights);
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn profile_add(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    name: String,
) -> Result<WsView, String> {
    check_len(&name)?;
    Ok(run(&app, &st, |w, _| {
        w.add_profile(&name).map(|_| ()).map_err(text)
    })?
    .1)
}

#[tauri::command]
pub async fn profile_rename(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
    name: String,
) -> Result<WsView, String> {
    check_len(&name)?;
    Ok(run(&app, &st, |w, _| {
        w.rename_profile(&id, &name);
        Ok(())
    })?
    .1)
}

#[tauri::command]
pub async fn profile_remove(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
) -> Result<WsView, String> {
    let (gone, view) = run(&app, &st, |w, _| w.remove_profile(&id).map_err(text))?;
    wipe_sessions(&app, gone);
    Ok(view)
}

#[tauri::command]
pub async fn profile_switch(
    app: AppHandle,
    st: State<'_, WorkspaceState>,
    id: String,
) -> Result<WsView, String> {
    Ok(run(&app, &st, |w, _| {
        w.switch_profile(&id);
        Ok(())
    })?
    .1)
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod workspace_tests;
