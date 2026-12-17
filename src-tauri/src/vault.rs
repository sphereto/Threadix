//! Saved logins and the web engine's working data.
//!
//! While the app runs, the engine (WebView2) keeps cookies, cache and local storage in a *working
//! folder* on the computer's disk. That folder is not part of the data folder and is treated as
//! disposable:
//!
//! * **Lock and exit:** logins are read out of the live pages and sealed into `vault.bin`
//!   (encrypted, with a backup), then the engine's data is cleared.
//! * **Unlock:** the saved logins are put back before the pages need them.
//! * **Start:** whatever a crash or a forced quit left in the working folder is deleted, and so is
//!   the plain profile older builds kept (`ThreadixData/webview`, `%LOCALAPPDATA%/app.threadix.browser`).
//!
//! Cookie jars: every shared tab uses one jar (`@shared`); every isolated session has its own,
//! named by its id. "Forget saved logins on exit" deletes the vault instead of saving into it.
//!
//! Anything that reads or writes cookies must run off the main thread (a Windows deadlock).
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex,
    },
    time::Duration,
};
use tauri::{
    webview::cookie::{time::OffsetDateTime, Cookie, SameSite},
    AppHandle, Manager, RunEvent, Webview,
};
use threadix_security::vault::{typed_file, StoredCookie, VaultData};
use threadix_storage::settings::SHARED_KEY;

use crate::{
    downloads::Downloads,
    persist::{guard, KeySource, Persisted},
    security::{Reason, Security},
    store::Store,
    util::is_content_label,
    workspace::WorkspaceState,
};

#[cfg_attr(not(windows), allow(dead_code))]
/// Must match `identifier` in `tauri.conf.json` (a test checks).
pub const IDENTIFIER: &str = "app.threadix.browser";

/// Session cookies (no expiry) die on exit, which is what logs you out. They are given a long
/// expiry on restore so logins survive a lock or a restart.
pub const SESSION_COOKIE_TTL_S: i64 = 30 * 24 * 60 * 60;

/// How long a lock waits for the pages to hand over their cookies.
const READ_TIMEOUT: Duration = Duration::from_secs(8);

// ---- which jar does a page use? --------------------------------------------------------------

/// Shared tabs (`tab-<id>`) and, until the workspace work lands, the old per-tab panes
/// (`pane-<tab>-<pane>`) use the shared jar. An isolated session's pane, `pane-iso-<id>`, uses a jar named
/// by its id. Anything else (the interface, the popout) has none.
pub fn jar_for_label(label: &str) -> Option<String> {
    // A private page belongs to no jar: nothing of it is read or kept.
    if !is_content_label(label) || label.starts_with("tab-p") {
        return None;
    }
    if let Some(id) = label.strip_prefix("pane-iso-") {
        return (!id.is_empty()).then(|| id.to_string());
    }
    Some(SHARED_KEY.to_string())
}

/// The interface uses the same engine profile as the shared tabs, so it can answer for them when
/// no shared page is loaded (all closed or unloaded).
pub fn with_shared_source(mut sources: Vec<(String, String)>) -> Vec<(String, String)> {
    if !sources.iter().any(|(_, jar)| jar == SHARED_KEY) {
        sources.push(("ui".into(), SHARED_KEY.into()));
    }
    sources
}

/// Which page to ask for each jar: every isolated session for its own jar, and just one page for
/// the shared jar (they all return the same cookies). Returns `(label, jar)`.
pub fn pick_sources(labels: &[String]) -> Vec<(String, String)> {
    let mut sorted: Vec<&String> = labels.iter().collect();
    sorted.sort();
    let mut have: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for label in sorted {
        let Some(jar) = jar_for_label(label) else {
            continue;
        };
        // An isolated jar has exactly one page; a shared jar is read from the first one found.
        if have.insert(jar.clone()) {
            out.push((label.clone(), jar));
        }
    }
    out
}

// ---- cookies <-> the storable form -----------------------------------------------------------

pub fn to_stored(c: &Cookie<'static>) -> StoredCookie {
    StoredCookie {
        name: c.name().to_string(),
        value: c.value().to_string(),
        domain: c.domain().map(str::to_string),
        path: c.path().map(str::to_string),
        secure: c.secure().unwrap_or(false),
        http_only: c.http_only().unwrap_or(false),
        same_site: c.same_site().map(|s| s.to_string()),
        expires: c.expires_datetime().map(|d| d.unix_timestamp()),
    }
}

pub fn from_stored(s: &StoredCookie) -> Cookie<'static> {
    let mut b = Cookie::build((s.name.clone(), s.value.clone()))
        .secure(s.secure)
        .http_only(s.http_only);
    if let Some(d) = &s.domain {
        b = b.domain(d.clone());
    }
    if let Some(p) = &s.path {
        b = b.path(p.clone());
    }
    b = match s.same_site.as_deref() {
        Some("Strict") => b.same_site(SameSite::Strict),
        Some("Lax") => b.same_site(SameSite::Lax),
        Some("None") => b.same_site(SameSite::None),
        _ => b,
    };
    let ts = s
        .expires
        .unwrap_or_else(|| OffsetDateTime::now_utc().unix_timestamp() + SESSION_COOKIE_TTL_S);
    if let Ok(dt) = OffsetDateTime::from_unix_timestamp(ts) {
        b = b.expires(dt);
    }
    b.build()
}

fn expired(c: &StoredCookie, now: i64) -> bool {
    c.expires.is_some_and(|e| e <= now)
}

// ---- the vault -------------------------------------------------------------------------------

pub struct Vault {
    jars: Persisted<VaultData>,
    /// True after logins were put back (or there was nothing to put back) and until the engine's
    /// data is cleared. Cookies are saved only while this is true: right after a wipe the engine
    /// is empty, and saving then would overwrite the real logins with nothing.
    cookies_valid: AtomicBool,
    /// Logins still have to be put back after the last unlock.
    restore_pending: AtomicBool,
    /// One cookie operation at a time: a wipe must not run in the middle of a restore.
    ops: Mutex<()>,
}

impl Vault {
    pub fn new(
        dir: &Path,
        keys: std::sync::Arc<dyn KeySource>,
        status: Option<crate::persist::Status>,
    ) -> Self {
        Self {
            jars: Persisted::new(
                typed_file(dir.join("vault.bin"), dir.join("vault.bak")),
                "saved logins",
                keys,
            )
            .with_status(status),
            cookies_valid: AtomicBool::new(false),
            restore_pending: AtomicBool::new(true),
            ops: Mutex::new(()),
        }
    }

    pub fn jar(&self, jar: &str) -> Option<Vec<StoredCookie>> {
        self.jars.read(|d| d.cookies.get(jar).cloned()).flatten()
    }

    /// True if the jar changed. `None` while locked.
    pub fn set_jar(&self, jar: &str, cookies: Vec<StoredCookie>) -> Option<bool> {
        self.jars.edit(|d| {
            if d.cookies.get(jar) == Some(&cookies) {
                return false;
            }
            d.cookies.insert(jar.to_string(), cookies);
            true
        })
    }

    /// An isolated session was removed: its logins go with it.
    pub fn drop_jar(&self, jar: &str) {
        self.jars.edit(|d| d.cookies.remove(jar));
        let _ = self.jars.save();
    }

    pub fn save(&self) -> Result<(), String> {
        self.jars.save()
    }

    /// "Forget saved logins": deletes the vault files. Needs no key.
    pub fn delete_files(&self) {
        self.jars.delete_files();
    }

    pub fn take_notes(&self) -> Vec<String> {
        self.jars.take_notes()
    }
}

/// An isolated session was deleted: its saved logins go with it.
pub fn forget_session(app: &AppHandle, jar: &str) {
    if let Some(v) = app.try_state::<Vault>() {
        v.drop_jar(jar);
    }
}

/// What the storage layer recovered or could not do since the last call (a damaged file used
/// from its backup or set aside, a failed save). Plain sentences, no private data: for the
/// diagnostics report (T07) and any banner.
pub fn take_notes(app: &AppHandle) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(s) = app.try_state::<Store>() {
        notes.extend(s.take_notes());
    }
    if let Some(d) = app.try_state::<Downloads>() {
        notes.extend(d.take_notes());
    }
    if let Some(v) = app.try_state::<Vault>() {
        notes.extend(v.take_notes());
    }
    notes.extend(crate::sitedata::take_notes(app));
    notes
}

// ---- talking to the engine -------------------------------------------------------------------

fn content_labels(app: &AppHandle) -> Vec<String> {
    app.webviews()
        .keys()
        .filter(|l| is_content_label(l))
        .cloned()
        .collect()
}

/// Reads each jar from one live page. A page that does not answer is skipped, and its jar is
/// left as it was saved.
fn read_cookies(app: &AppHandle) -> Vec<(String, Vec<StoredCookie>)> {
    let mut out = Vec::new();
    for (label, jar) in with_shared_source(pick_sources(&content_labels(app))) {
        let Some(wv) = app.get_webview(&label) else {
            continue;
        };
        if let Ok(list) = wv.cookies() {
            // The interface only stands in for the shared pages. An empty answer from it keeps
            // what was saved before.
            if label == "ui" && list.is_empty() {
                continue;
            }
            out.push((jar, list.iter().map(to_stored).collect()));
        }
    }
    out
}

/// Clears cookies, cache and local storage of every profile in use.
fn wipe_engine(app: &AppHandle) {
    for (_, wv) in app.webviews() {
        let _ = wv.clear_all_browsing_data();
    }
}

/// Saves an isolated session's logins before its page is closed. False means they cannot be saved
/// now, so the page must stay. Shared pages need nothing: their profile stays readable.
pub fn keep_cookies(app: &AppHandle, wv: &Webview) -> bool {
    let Some(jar) = jar_for_label(wv.label()) else {
        return false;
    };
    if jar == SHARED_KEY {
        return true;
    }
    let Some(v) = app.try_state::<Vault>() else {
        return false;
    };
    let _op = guard(&v.ops); // a lock waits here, so it cannot wipe the engine mid-read
    if !app.unlocked() || !v.cookies_valid.load(Ordering::SeqCst) {
        return false;
    }
    let Ok(list) = wv.cookies() else {
        return false;
    };
    v.set_jar(&jar, list.iter().map(to_stored).collect())
        .is_some()
        && v.save().is_ok()
}

/// For the workspace code (T06): after creating a page for `jar` and before it loads its address, put
/// that jar's saved logins into its profile. Call off the main thread.
pub fn restore_into(app: &AppHandle, wv: &Webview, jar: &str) {
    let Some(v) = app.try_state::<Vault>() else {
        return;
    };
    let now = OffsetDateTime::now_utc().unix_timestamp();
    for c in v.jar(jar).unwrap_or_default() {
        if !expired(&c, now) {
            let _ = wv.set_cookie(from_stored(&c));
        }
    }
}

fn restore_shared(app: &AppHandle) {
    let Some(v) = app.try_state::<Vault>() else {
        return;
    };
    let _op = guard(&v.ops);
    let Some(saved) = v.jars.read(|d| d.cookies.get(SHARED_KEY).cloned()) else {
        v.restore_pending.store(true, Ordering::SeqCst); // locked again already
        return;
    };
    // In this build the interface and the shared tabs use one engine profile, so any of them will do.
    let target = pick_sources(&content_labels(app))
        .into_iter()
        .find(|(_, jar)| jar == SHARED_KEY)
        .and_then(|(label, _)| app.get_webview(&label))
        .or_else(|| app.get_webview("ui"));
    let Some(wv) = target else {
        v.restore_pending.store(true, Ordering::SeqCst);
        return;
    };
    let now = OffsetDateTime::now_utc().unix_timestamp();
    for c in saved.unwrap_or_default() {
        if !expired(&c, now) {
            let _ = wv.set_cookie(from_stored(&c));
        }
    }
    v.cookies_valid.store(true, Ordering::SeqCst);
}

/// Opens every encrypted file once per unlock (so old plain files are imported and deleted right
/// away) and puts the saved logins back. Runs on every unlock; `settings_get` and `kv_get` call it
/// too, which retries a restore that found no page to use. No caller waits for it.
pub fn on_unlocked(app: &AppHandle) {
    let Some(v) = app.try_state::<Vault>() else {
        return;
    };
    if app.unlocked() && v.restore_pending.swap(false, Ordering::SeqCst) {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Some(d) = app.try_state::<Downloads>() {
                d.open_now();
            }
            restore_shared(&app);
        });
    }
}

// ---- lock and exit ---------------------------------------------------------------------------

static EXIT_BEGUN: AtomicBool = AtomicBool::new(false);
static EXIT_ALLOWED: AtomicBool = AtomicBool::new(false);

/// Has the app begun to close?
pub fn exiting() -> bool {
    EXIT_BEGUN.load(Ordering::SeqCst)
}

/// Runs from `Security::lock` while the key is still held.
fn on_lock(app: &AppHandle) {
    let (Some(vault), Some(store)) = (app.try_state::<Vault>(), app.try_state::<Store>()) else {
        return;
    };
    let forget = EXIT_BEGUN.load(Ordering::SeqCst) && store.forget_logins_on_exit();
    let save = vault.cookies_valid.swap(false, Ordering::SeqCst) && !forget;

    // The pages are asked on another thread, with a time limit, so a stuck page cannot hold the
    // lock open. The engine is cleared on that thread right after the read, with no key needed.
    let (tx, rx) = mpsc::channel();
    let a = app.clone();
    std::thread::spawn(move || {
        let Some(v) = a.try_state::<Vault>() else {
            return;
        };
        let _op = guard(&v.ops);
        let read = if save { read_cookies(&a) } else { Vec::new() };
        let _ = tx.send(read);
        wipe_engine(&a);
    });
    let read = rx.recv_timeout(READ_TIMEOUT).unwrap_or_default();

    if forget {
        vault.delete_files();
    } else {
        // `cookies_valid` means the jars were loaded by the restore, so `set_jar` works even though
        // `unlocked()` already reads false inside the lock.
        for (jar, list) in read {
            vault.set_jar(&jar, list);
        }
        let _ = vault.save();
    }
    // Every document is flushed even if an earlier one lost changes.
    let logins_lost = vault.jars.flush_and_forget();
    let store_lost = store.flush_and_forget();
    let downloads_lost = app
        .try_state::<Downloads>()
        .is_some_and(|d| d.flush_and_forget());
    if logins_lost || store_lost || downloads_lost {
        crate::diag::lost_on_lock();
    }
    vault.restore_pending.store(true, Ordering::SeqCst);
}

/// Is a save failing right now, in any of the encrypted documents (logins, settings, state,
/// downloads, workspace)? Used to hold the idle lock back for a while (see `power::idle_lock_due`).
pub fn saves_failing(app: &AppHandle) -> bool {
    app.try_state::<Vault>().is_some_and(|v| v.jars.failing())
        || app.try_state::<Store>().is_some_and(|s| s.saves_failing())
        || app
            .try_state::<Downloads>()
            .is_some_and(|d| d.saves_failing())
        || app
            .try_state::<WorkspaceState>()
            .is_some_and(|w| w.saves_failing())
        || crate::sitedata::saves_failing(app)
}

/// Writes whatever an earlier failed save left behind, in every document.
pub fn retry_saves(app: &AppHandle) {
    if let Some(v) = app.try_state::<Vault>() {
        let _ = v.save();
    }
    if let Some(s) = app.try_state::<Store>() {
        s.retry_saves();
    }
    if let Some(d) = app.try_state::<Downloads>() {
        d.retry_save();
    }
    if let Some(w) = app.try_state::<WorkspaceState>() {
        w.retry_save();
    }
    crate::sitedata::retry_save(app);
}

/// Hooks the lock. Call once in `setup`, after `Store`, `Security` and `Downloads` are managed.
pub fn install(app: &AppHandle) {
    let Some(store) = app.try_state::<Store>() else {
        return;
    };
    app.manage(Vault::new(&store.dir, store.keys(), store.status()));
    if let Some(sec) = app.try_state::<Security>() {
        let a = app.clone();
        sec.on_lock(move |_| on_lock(&a));
        let a = app.clone();
        sec.on_unlock(move || on_unlocked(&a));
    }
}

/// Deletes a folder and everything in it; whatever cannot be deleted right now is left alone.
/// Returns whether the folder is gone.
fn remove_quietly(dir: &Path) -> bool {
    let _ = std::fs::remove_dir_all(dir);
    !dir.exists()
}

/// Quitting does what locking does (save logins, clear the engine's data), then really quits.
/// The work runs on its own thread because reading cookies must not happen on the main thread,
/// which is where this event arrives. A watchdog quits anyway after a few seconds.
pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if matches!(event, RunEvent::Exit) {
        // The pages are gone now. Delete the engine's working folder (best effort: a file the engine
        // still holds stays until the next start, which deletes the folder first).
        if let Some(dir) = work_dir() {
            remove_quietly(dir);
        }
        return;
    }
    let RunEvent::ExitRequested { api, .. } = event else {
        return;
    };
    if EXIT_ALLOWED.load(Ordering::SeqCst) {
        return;
    }
    api.prevent_exit();
    if EXIT_BEGUN.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::diag::event("exit");
    let worker = app.clone();
    std::thread::spawn(move || {
        finish(&worker);
        EXIT_ALLOWED.store(true, Ordering::SeqCst);
        worker.exit(0);
    });
    let watchdog = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(12));
        EXIT_ALLOWED.store(true, Ordering::SeqCst);
        watchdog.exit(0);
    });
}

fn finish(app: &AppHandle) {
    if let Some(sec) = app.try_state::<Security>() {
        // Runs `on_lock` if we are unlocked: saves logins, clears the engine, empties memory.
        if !sec.lock(Reason::User) {
            // Already locked: the engine was cleared then. Only the "forget" switch is left.
            if let (Some(v), Some(s)) = (app.try_state::<Vault>(), app.try_state::<Store>()) {
                if s.forget_logins_on_exit() {
                    v.delete_files();
                }
            }
        }
    }
    // The engine clears its data in the background; give it a moment before the process ends.
    std::thread::sleep(Duration::from_millis(400));
}

// ---- where the engine keeps its working data -------------------------------------------------

/// Stable across runs and Rust versions (unlike `DefaultHasher`), case-insensitive like Windows paths.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn key_for(data_root: &Path) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data_root.to_string_lossy().to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", (h >> 32) ^ (h & 0xffff_ffff))
}

#[cfg_attr(not(windows), allow(dead_code))]
pub struct Env {
    pub local_app_data: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub portable_root: Option<PathBuf>,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub struct Plan {
    /// The engine's working folder, on the computer's disk, one per data folder.
    pub work: PathBuf,
    /// Deleted at start: leftovers of the last run, and the plain profiles older builds used.
    pub scrub: Vec<PathBuf>,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn plan(env: &Env) -> Option<Plan> {
    let local = env.local_app_data.as_ref()?;
    let data_root = env
        .portable_root
        .clone()
        .or_else(|| env.app_data.as_ref().map(|a| a.join(IDENTIFIER)))?;
    let work = local
        .join("Threadix")
        .join("work")
        .join(key_for(&data_root));
    let mut scrub = vec![work.clone(), local.join(IDENTIFIER).join("EBWebView")];
    if let Some(root) = &env.portable_root {
        scrub.push(root.join("webview"));
    }
    Some(Plan { work, scrub })
}

static WORK_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The engine's working folder chosen by `prepare()` (Windows). Give it to every page's builder
/// with `.data_directory(...)` so it is used even by an elevated process, which ignores the
/// environment variable. An isolated session adds its own sub-folder: `work_dir()/<session id>`.
pub fn work_dir() -> Option<&'static Path> {
    WORK_DIR.get().map(PathBuf::as_path)
}

/// Call after `portable::prepare()` and before any page exists. Points the engine at a working
/// folder outside the data folder and deletes stale working data.
///
/// This uses the environment variable the engine reads. An elevated (administrator) process
/// ignores it (see HANDOFF); clearing on lock and exit works wherever the engine puts its data.
pub fn prepare() {
    // WINDOWS-ONLY: the engine's working folder.
    #[cfg(windows)]
    {
        let env = Env {
            local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            app_data: std::env::var_os("APPDATA").map(PathBuf::from),
            portable_root: crate::portable::data_dir(),
        };
        if let Some(p) = plan(&env) {
            for dir in &p.scrub {
                let _ = std::fs::remove_dir_all(dir);
            }
            if std::fs::create_dir_all(&p.work).is_ok() {
                std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &p.work);
                let _ = WORK_DIR.set(p.work);
            }
        }
    }
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod vault_tests;
