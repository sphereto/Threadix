//! Shared state. Locks are short and never held across an `.await`.

use crate::host::SessionHost;
use std::{
    ops::Deref,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use threadix_security::{
    history::{Entry, History, HistoryFile},
    keystore::{Keystore, VaultKey},
    secret::SecretKind,
    vault::{StoredCookie, Vault, VaultData},
    Error as SecError,
};
use threadix_storage::{
    paths::DataPaths,
    settings::{Settings, SettingsStore},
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
    history: Mutex<History>,
    history_file: HistoryFile,
    history_dirty: AtomicBool,
    settings: Mutex<SettingsStore>,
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
        let history_file = HistoryFile::new(paths.history(), paths.history_backup());
        let vault = Vault::new(paths.vault(), paths.vault_backup());
        Self(Arc::new(Inner {
            paths,
            host_dir,
            host,
            keystore: Mutex::new(keystore),
            key: Mutex::new(None),
            vault,
            vault_data: Mutex::new(VaultData::default()),
            history: Mutex::new(History::default()),
            history_file,
            history_dirty: AtomicBool::new(false),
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
        *lock(&self.history) = History::default();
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
        let history = self.history_file.load(&key).unwrap_or_else(|_| {
            log::warn!("history could not be read; starting empty");
            History::default()
        });
        log::info!("unlocked");
        *lock(&self.history) = history;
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
        *lock(&self.history) = History::default();
        self.history_dirty.store(false, Ordering::SeqCst);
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

    // ---- history (shared sessions only; see threadix_security::history)
    pub fn record_visit(&self, url: &str) {
        if self.is_unlocked()
            && self.settings().record_history
            && lock(&self.history).record(url, "", now_unix())
        {
            self.history_dirty.store(true, Ordering::SeqCst);
        }
    }

    pub fn set_history_title(&self, url: &str, title: &str) {
        if self.is_unlocked() && lock(&self.history).set_title(url, title) {
            self.history_dirty.store(true, Ordering::SeqCst);
        }
    }

    pub fn search_history(&self, query: &str, limit: usize) -> Vec<Entry> {
        lock(&self.history).search(query, limit)
    }

    pub fn remove_history(&self, url: &str) {
        if lock(&self.history).remove(url) {
            self.history_dirty.store(true, Ordering::SeqCst);
        }
    }

    /// Forgets everything, including the encrypted file on the drive.
    pub fn clear_history(&self) {
        lock(&self.history).clear();
        self.history_file.delete();
        self.history_dirty.store(false, Ordering::SeqCst);
    }

    pub fn history_dirty(&self) -> bool {
        self.history_dirty.load(Ordering::SeqCst)
    }

    pub fn save_history(&self) -> Result<(), SecError> {
        if !self.history_dirty() {
            return Ok(());
        }
        let key = lock(&self.key);
        let Some(key) = key.as_ref() else {
            return Ok(());
        };
        let data = lock(&self.history).clone();
        self.history_file.save(key, &data)?;
        self.history_dirty.store(false, Ordering::SeqCst);
        Ok(())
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
