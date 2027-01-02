//! Logins and the web engine's data.
//!
//! The engine (WebView2) keeps cookies, cache and site storage in its own folder and that folder
//! **stays on disk**, as in any browser: locking and quitting do not clear it, so people stay
//! signed in. Cookies and saved passwords in it are encrypted by the engine for the Windows
//! account, so a portable copy taken to another PC is signed out there.
//!
//! * **Installed:** `%LOCALAPPDATA%\\Threadix\\work\\<key>`. **Portable:** `<data folder>\\engine`.
//! * **Upgrading:** older builds kept logins in `vault.bin` and cleared the engine. What is in the
//!   vault is put into the engine once, after the next unlock, and then removed from the vault (a
//!   copy stays as `vault.before-upgrade.bin`).
//! * **Quit:** cookies that would die with the engine (no expiry date) are given 30 days.
//! * **"Forget saved logins on exit" / "Clear data on exit":** the engine's data is cleared.
//!
//! Anything that reads or writes cookies must run off the main thread (a Windows deadlock).
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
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

/// Session cookies (no expiry) die when the engine closes, which is what logs you out. They are
/// given a long expiry when quitting.
pub const SESSION_COOKIE_TTL_S: i64 = 30 * 24 * 60 * 60;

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
    /// Only what older builds saved; it empties as it is moved into the engine.
    jars: Persisted<VaultData>,
    /// Still to look at after the last unlock.
    restore_pending: AtomicBool,
    /// One cookie operation at a time.
    ops: Mutex<()>,
    dir: PathBuf,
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
            restore_pending: AtomicBool::new(true),
            ops: Mutex::new(()),
            dir: dir.to_path_buf(),
        }
    }

    /// Keeps the vault as it was before its first jar is moved into the engine.
    fn back_up_once(&self) {
        let copy = self.dir.join("vault.before-upgrade.bin");
        if !copy.exists() {
            let _ = std::fs::copy(self.dir.join("vault.bin"), copy);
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

/// Gives cookies that would end with the engine an expiry date, so quitting does not sign out.
fn keep_session_cookies(app: &AppHandle) {
    for (label, _) in with_shared_source(pick_sources(&content_labels(app))) {
        let Some(wv) = app.get_webview(&label) else {
            continue;
        };
        for c in wv.cookies().unwrap_or_default() {
            if c.expires_datetime().is_none() {
                let _ = wv.set_cookie(from_stored(&to_stored(&c)));
            }
        }
    }
}

/// Clears cookies, cache and local storage of every profile in use.
fn wipe_engine(app: &AppHandle) {
    for (_, wv) in app.webviews() {
        let _ = wv.clear_all_browsing_data();
    }
}

/// Moves one jar from the old vault into the engine. It is removed from the vault only if the
/// engine took every cookie.
fn move_into(v: &Vault, wv: &Webview, jar: &str) {
    let saved = v.jar(jar).unwrap_or_default();
    if saved.is_empty() {
        return;
    }
    v.back_up_once();
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let mut all = true;
    for c in saved.iter().filter(|c| !expired(c, now)) {
        all &= wv.set_cookie(from_stored(c)).is_ok();
    }
    if all {
        v.drop_jar(jar);
    }
}

/// For the workspace code: after creating a page for an isolated session and before it loads its
/// address, moves that session's old saved logins into its profile. Call off the main thread.
pub fn restore_into(app: &AppHandle, wv: &Webview, jar: &str) {
    if let Some(v) = app.try_state::<Vault>() {
        let _op = guard(&v.ops);
        move_into(&v, wv, jar);
    }
}

fn restore_shared(app: &AppHandle) {
    let Some(v) = app.try_state::<Vault>() else {
        return;
    };
    let _op = guard(&v.ops);
    // The interface and the shared tabs use one engine profile, so any of them will do.
    let target = pick_sources(&content_labels(app))
        .into_iter()
        .find(|(_, jar)| jar == SHARED_KEY)
        .and_then(|(label, _)| app.get_webview(&label))
        .or_else(|| app.get_webview("ui"));
    match target {
        Some(wv) if app.unlocked() => move_into(&v, &wv, SHARED_KEY),
        _ => v.restore_pending.store(true, Ordering::SeqCst),
    }
}

/// Opens every encrypted file once per unlock (so old plain files are imported and deleted right
/// away) and moves any old saved logins into the engine. Runs on every unlock; `settings_get` and
/// `kv_get` call it too, which retries when no page was there to use. No caller waits for it.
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

/// Runs from `Security::lock` while the key is still held. The pages stay loaded and signed in.
fn on_lock(app: &AppHandle) {
    let (Some(vault), Some(store)) = (app.try_state::<Vault>(), app.try_state::<Store>()) else {
        return;
    };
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

/// Marks "the engine's folder must be deleted at the next start".
fn forget_marker(work: &Path) -> PathBuf {
    work.with_extension("forget")
}

static FORGET: AtomicBool = AtomicBool::new(false);

/// "Forget on exit" is now on or off. While it is on the marker is there from the start, so a crash
/// or a power cut forgets the logins too, when Threadix next starts.
pub fn forget_at_next_start(on: bool) {
    let Some(marker) = work_dir().map(forget_marker) else {
        return;
    };
    if on {
        let _ = std::fs::write(marker, b"");
    } else {
        let _ = std::fs::remove_file(marker);
    }
}

/// Before quitting: keep or forget the logins, then save the documents. The work runs on its own
/// thread because reading cookies must not happen on the main thread, which is where this event
/// arrives. A watchdog quits anyway after a few seconds.
pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if matches!(event, RunEvent::Exit) {
        // The pages are gone now. If asked to forget, delete the engine's folder (best effort: a
        // file the engine still holds goes at the next start, because of the marker).
        if let Some(dir) = work_dir().filter(|_| FORGET.load(Ordering::SeqCst)) {
            if remove_quietly(dir) {
                let _ = std::fs::remove_file(forget_marker(dir));
            }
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
    let forget = app
        .try_state::<Store>()
        .is_some_and(|s| s.forget_logins_on_exit());
    if forget {
        FORGET.store(true, Ordering::SeqCst);
        if let Some(dir) = work_dir() {
            let _ = std::fs::write(forget_marker(dir), b"");
        }
        if let Some(v) = app.try_state::<Vault>() {
            v.delete_files();
            let _ = std::fs::remove_file(v.dir.join("vault.before-upgrade.bin"));
        }
        wipe_engine(app);
    } else {
        keep_session_cookies(app);
    }
    if let Some(sec) = app.try_state::<Security>() {
        sec.lock(Reason::User); // runs the lock hooks: every document is saved
    }
    // The engine writes in the background; give it a moment before the process ends.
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
    /// The engine's folder, one per data folder. It is kept between runs.
    pub work: PathBuf,
    /// Deleted at start: the plain profiles much older builds used.
    pub scrub: Vec<PathBuf>,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn plan(env: &Env) -> Option<Plan> {
    let local = env.local_app_data.as_ref()?;
    let mut scrub = vec![local.join(IDENTIFIER).join("EBWebView")];
    let work = match &env.portable_root {
        // Portable: everything travels with the app.
        Some(root) => {
            scrub.push(root.join("webview"));
            root.join("engine")
        }
        None => {
            let data_root = env.app_data.as_ref()?.join(IDENTIFIER);
            local
                .join("Threadix")
                .join("work")
                .join(key_for(&data_root))
        }
    };
    Some(Plan { work, scrub })
}

/// The lock file is gone while the engine's folder, with its sign-ins, is still there. Deleting one
/// file must not open the accounts a password was guarding, so the sign-ins go with it. Only a file
/// that is known to be absent counts: one that cannot be read keeps the app shut anyway.
#[cfg_attr(not(windows), allow(dead_code))]
fn lost_its_lock(data: &Path, work: &Path) -> bool {
    let gone = matches!(
        std::fs::metadata(data.join(crate::security::CONFIG)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    );
    gone && std::fs::read_dir(work).is_ok_and(|mut d| d.next().is_some())
}

static UNGUARDED: AtomicBool = AtomicBool::new(false);

/// Sign-ins whose lock file is gone could not be deleted (a file was in use): stay shut.
pub fn left_unguarded() -> bool {
    UNGUARDED.load(Ordering::SeqCst)
}

static WORK_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The engine's folder chosen by `prepare()` (Windows). Give it to every page's builder
/// with `.data_directory(...)` so it is used even by an elevated process, which ignores the
/// environment variable. An isolated session adds its own sub-folder: `work_dir()/<session id>`.
pub fn work_dir() -> Option<&'static Path> {
    WORK_DIR.get().map(PathBuf::as_path)
}

/// Call after `portable::prepare()` and before any page exists. Points the engine at its folder.
///
/// This uses the environment variable the engine reads. An elevated (administrator) process
/// ignores it, which is why every page builder is also given the folder.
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
            // "Forget on exit" could not finish last time.
            let marker = forget_marker(&p.work);
            if marker.exists() && remove_quietly(&p.work) {
                let _ = std::fs::remove_file(marker);
            }
            if crate::single::data_dir().is_some_and(|d| lost_its_lock(&d, &p.work)) {
                // the engine of a copy that has just closed can hold its files for a moment
                let gone = (0..20).any(|n| {
                    if n > 0 {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    remove_quietly(&p.work)
                });
                UNGUARDED.store(!gone, Ordering::SeqCst);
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
