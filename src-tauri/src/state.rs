//! Shared state. Locks are short and never held across an `.await`.

use crate::{host::SessionHost, persisted::Persisted, popout};
use std::{
    ops::Deref,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use threadix_security::{
    history::{self, Entry, History},
    keystore::{Keystore, VaultKey},
    sealed::TypedFile,
    secret::SecretKind,
    vault::{StoredCookie, Vault, VaultData},
    Error as SecError,
};
use threadix_storage::{
    downloads::DownloadList,
    focus::Focus,
    kv::Kv,
    paths::DataPaths,
    settings::{Settings, SettingsStore},
    workspace::{ViewSpec, Workspace},
};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not turn into a permanent lock-out.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(serde::Serialize)]
pub struct SecurityStatus {
    pub configured: bool,
    pub unlocked: bool,
    pub kind: Option<SecretKind>,
    pub failed_attempts: u32,
    pub retry_after_secs: Option<u64>,
}

pub struct Inner {
    pub paths: DataPaths,
    /// Webview working data on the computer's disk (wiped on lock and exit).
    pub host_dir: PathBuf,
    pub host: SessionHost,
    keystore: Mutex<Keystore>,
    key: Mutex<Option<VaultKey>>,
    vault: Vault,
    vault_data: Mutex<VaultData>,
    history: Persisted<History>,
    /// Tabs, isolated sessions, open panes and their widths (encrypted).
    workspace: Persisted<Workspace>,
    /// The interface's own state: recents, shortcuts, bookmarks, preferences (encrypted).
    ui_state: Persisted<Kv>,
    /// The download list and focus time are records of what you did, so they are encrypted too.
    downloads: Persisted<DownloadList>,
    focus: Persisted<Focus>,
    settings: Mutex<SettingsStore>,
    pub started: Instant,
    /// Trackers blocked since start (filled in by the page script work).
    pub blocked: AtomicU64,
    popout: Mutex<popout::Guard>,
    shutting_down: AtomicBool,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(
        paths: DataPaths,
        host_dir: PathBuf,
        host: SessionHost,
        keystore: Keystore,
        settings: SettingsStore,
    ) -> Self {
        let history = Persisted::new(
            history::typed_file(paths.history(), paths.history_backup()),
            "history",
        );
        let workspace = Persisted::new(
            TypedFile::new(
                paths.workspace(),
                paths.workspace_backup(),
                b"threadix/workspace/v1",
                "workspace",
            ),
            "workspace",
        );
        let ui_state = Persisted::new(
            TypedFile::new(
                paths.ui_state(),
                paths.ui_state_backup(),
                b"threadix/state/v1",
                "state",
            ),
            "state",
        );
        let downloads = Persisted::new(
            TypedFile::new(
                paths.root().join("downloads.bin"),
                paths.root().join("downloads.bak"),
                b"threadix/downloads/v1",
                "downloads",
            ),
            "downloads",
        );
        let focus = Persisted::new(
            TypedFile::new(
                paths.root().join("focus.bin"),
                paths.root().join("focus.bak"),
                b"threadix/focus/v1",
                "focus",
            ),
            "focus",
        );
        let vault = Vault::new(paths.vault(), paths.vault_backup());
        Self(Arc::new(Inner {
            paths,
            host_dir,
            host,
            keystore: Mutex::new(keystore),
            key: Mutex::new(None),
            vault,
            vault_data: Mutex::new(VaultData::default()),
            history,
            workspace,
            ui_state,
            downloads,
            focus,
            started: Instant::now(),
            blocked: AtomicU64::new(0),
            popout: Mutex::new(popout::Guard::default()),
            settings: Mutex::new(settings),
            shutting_down: AtomicBool::new(false),
        }))
    }

    // ---- security
    pub fn status(&self) -> SecurityStatus {
        let ks = lock(&self.keystore);
        SecurityStatus {
            configured: ks.is_configured(),
            unlocked: self.is_unlocked(),
            kind: ks.kind(),
            failed_attempts: ks.failed_attempts(),
            retry_after_secs: ks.retry_after_secs(now_unix()),
        }
    }

    pub fn is_unlocked(&self) -> bool {
        lock(&self.key).is_some()
    }

    /// Returns a warning if saved logins could not be read (the app still opens, logged out).
    pub fn setup(&self, secret: &str) -> Result<Option<String>, SecError> {
        let key = lock(&self.keystore).setup(secret)?;
        *lock(&self.vault_data) = VaultData::default();
        self.forget_persisted();
        *lock(&self.key) = Some(key);
        Ok(None)
    }

    pub fn unlock(&self, secret: &str) -> Result<Option<String>, SecError> {
        let key = lock(&self.keystore).unlock(secret, now_unix())?;
        let (data, warning) = match self.vault.load(&key) {
            Ok(d) => (d, None),
            Err(SecError::Corrupt(_)) => (
                VaultData::default(),
                Some(
                    "Your saved logins could not be read, so you will need to sign in again."
                        .to_string(),
                ),
            ),
            Err(e) => return Err(e),
        };
        if warning.is_some() {
            log::warn!("vault could not be read; starting empty");
        }
        self.history.load(&key);
        self.workspace.load(&key);
        self.ui_state.load(&key);
        self.downloads.load(&key);
        self.focus.load(&key);
        // A download that was still running when we locked or crashed did not finish.
        self.downloads.edit(|d| d.mark_interrupted());
        log::info!("unlocked");
        *lock(&self.vault_data) = data;
        *lock(&self.key) = Some(key);
        Ok(warning)
    }

    pub fn change_secret(&self, old: &str, new: &str) -> Result<(), SecError> {
        lock(&self.keystore).change_secret(old, new, now_unix())
    }

    pub fn forget_key(&self) {
        *lock(&self.key) = None;
        *lock(&self.vault_data) = VaultData::default();
        self.forget_persisted();
    }

    fn forget_persisted(&self) {
        self.history.forget();
        self.workspace.forget();
        self.ui_state.forget();
        self.downloads.forget();
        self.focus.forget();
    }

    // ---- vault
    pub fn cookies_snapshot(&self) -> std::collections::BTreeMap<String, Vec<StoredCookie>> {
        lock(&self.vault_data).cookies.clone()
    }

    /// Returns true if anything changed.
    pub fn set_session_cookies(&self, id: &str, cookies: Vec<StoredCookie>) -> bool {
        let mut d = lock(&self.vault_data);
        if d.cookies.get(id) == Some(&cookies) {
            return false;
        }
        d.cookies.insert(id.to_string(), cookies);
        true
    }

    pub fn drop_session_cookies(&self, id: &str) {
        lock(&self.vault_data).cookies.remove(id);
    }

    pub fn save_vault(&self) -> Result<(), SecError> {
        let key = lock(&self.key);
        let Some(key) = key.as_ref() else {
            return Ok(());
        };
        let data = lock(&self.vault_data).clone();
        self.vault.save(key, &data)
    }

    // ---- history (shared tabs only; see threadix_security::history)
    pub fn record_visit(&self, url: &str) {
        if self.is_unlocked() && self.settings().record_history {
            self.history.edit(|h| h.record(url, "", now_unix()));
        }
    }

    pub fn set_history_title(&self, url: &str, title: &str) {
        if self.is_unlocked() {
            self.history.edit(|h| h.set_title(url, title));
        }
    }

    pub fn search_history(&self, query: &str, limit: usize) -> Vec<Entry> {
        self.history.read(|h| h.search(query, limit))
    }

    pub fn remove_history(&self, url: &str) {
        self.history.edit(|h| h.remove(url));
    }

    /// Forgets everything, including the encrypted file on the drive.
    pub fn clear_history(&self) {
        self.history.wipe();
    }

    // ---- workspace and interface state (encrypted, saved when changed)
    pub fn workspace<R>(&self, f: impl FnOnce(&Workspace) -> R) -> R {
        self.workspace.read(f)
    }

    pub fn edit_workspace<R>(&self, f: impl FnOnce(&mut Workspace) -> R) -> R {
        self.workspace.edit(f)
    }

    pub fn ui_state<R>(&self, f: impl FnOnce(&Kv) -> R) -> R {
        self.ui_state.read(f)
    }

    pub fn edit_ui_state<R>(&self, f: impl FnOnce(&mut Kv) -> R) -> R {
        self.ui_state.edit(f)
    }

    /// What to show for `id`: a shared tab, an isolated session, or (until the old interface is
    /// retired) a session from the legacy list in the settings.
    pub fn view_spec(&self, id: &str) -> Option<ViewSpec> {
        self.workspace.read(|w| w.view(id)).or_else(|| {
            self.settings()
                .sessions
                .into_iter()
                .find(|s| s.id == id)
                .map(|s| ViewSpec {
                    id: s.id,
                    url: s.url,
                    isolation: s.isolation,
                })
        })
    }

    pub fn downloads<R>(&self, f: impl FnOnce(&DownloadList) -> R) -> R {
        self.downloads.read(f)
    }

    pub fn edit_downloads<R>(&self, f: impl FnOnce(&mut DownloadList) -> R) -> R {
        self.downloads.edit(f)
    }

    /// One more minute of use on `day`; returns every day's minutes.
    pub fn focus_tick(
        &self,
        day: &str,
    ) -> Result<std::collections::BTreeMap<String, u32>, threadix_storage::Error> {
        self.focus.edit(|f| f.tick(day).cloned())
    }

    pub fn focus_days(&self) -> std::collections::BTreeMap<String, u32> {
        self.focus.read(|f| f.days.clone())
    }

    pub fn popout_guard_ref(&self) -> &Mutex<popout::Guard> {
        &self.popout
    }

    pub fn persisted_dirty(&self) -> bool {
        self.history.dirty()
            || self.workspace.dirty()
            || self.ui_state.dirty()
            || self.downloads.dirty()
            || self.focus.dirty()
    }

    /// Saves whatever changed. Failing to save one does not stop the others.
    pub fn save_persisted(&self) -> Result<(), SecError> {
        let key = lock(&self.key);
        let Some(key) = key.as_ref() else {
            return Ok(());
        };
        let results = [
            self.history.save(key),
            self.workspace.save(key),
            self.ui_state.save(key),
            self.downloads.save(key),
            self.focus.save(key),
        ];
        results.into_iter().collect()
    }

    // ---- settings
    pub fn settings(&self) -> Settings {
        lock(&self.settings).get().clone()
    }

    pub fn update_settings(
        &self,
        f: impl FnOnce(&mut Settings),
    ) -> Result<bool, threadix_storage::Error> {
        lock(&self.settings).update(f)
    }

    // ---- shutdown
    /// True for the first caller only.
    pub fn begin_shutdown(&self) -> bool {
        !self.shutting_down.swap(true, Ordering::SeqCst)
    }
}
