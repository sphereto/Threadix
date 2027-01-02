//! Durable app data. Settings and the interface's state (tabs, history, bookmarks, recents, focus
//! time: the interface keeps those in `kv`) live in encrypted files, `settings.bin` and `kv.bin`,
//! each with a backup copy. They are readable only while the app is unlocked and are emptied from
//! memory on lock. Rust owns them, not webview local storage, so "clear browsing data" can never
//! wipe them.
//!
//! The first unlock after an upgrade imports the old plain files (`settings.json`, `data/*.json`)
//! and deletes them once the encrypted copy is safely on disk.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{AppHandle, Manager, State};
use threadix_security::{
    crypto,
    keystore::VaultKey,
    sealed::{Source, TypedFile},
};
use threadix_storage::fsutil::atomic_write;

use crate::{
    content,
    persist::{Imported, KeySource, Persisted, Status},
    util, vault,
};

const SETTINGS_AAD: &[u8] = b"threadix/settings/v2";
const KV_AAD: &[u8] = b"threadix/kv/v1";
const ASIDE_AAD: &[u8] = b"threadix/aside/v1";

/// Same limits as before the values were encrypted, plus a ceiling on the whole file.
pub const MAX_VALUE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_KEYS: usize = 64;

/// The interface's key/value state. Values are the JSON text the interface wrote.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct KvDoc {
    pub version: u32,
    pub map: BTreeMap<String, String>,
}

// The values are private; show only how many there are.
impl std::fmt::Debug for KvDoc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KvDoc")
            .field("keys", &self.map.len())
            .finish()
    }
}

pub struct Store {
    pub dir: PathBuf,
    keys: Arc<dyn KeySource>,
    status: Option<Status>,
    settings: Persisted<Map<String, Value>>,
    state: Persisted<KvDoc>,
    /// Last known value of the "forget saved logins on exit" setting. Kept in memory past a lock
    /// (it is one switch, not private data) so quitting while locked still honours it.
    forget_logins: AtomicBool,
}

impl Store {
    pub fn init(app: &AppHandle) -> Result<Self, String> {
        let dir = match crate::portable::data_dir() {
            Some(d) => d,
            None => app.path().app_config_dir().map_err(|e| e.to_string())?,
        };
        // The interface shows its "could not save" banner from this.
        let a = app.clone();
        let status: Status = Arc::new(move |ok| {
            crate::diag::event(if ok { "save-ok" } else { "save-failed" });
            util::emit_ui(&a, "vault://status", &serde_json::json!({ "ok": ok }));
        });
        Self::open_with(dir, Arc::new(app.clone()), Some(status))
    }

    /// Nothing is read here: the files are opened on the first use after an unlock.
    #[cfg(test)]
    pub fn open(dir: PathBuf, keys: Arc<dyn KeySource>) -> Result<Self, String> {
        Self::open_with(dir, keys, None)
    }

    pub fn open_with(
        dir: PathBuf,
        keys: Arc<dyn KeySource>,
        status: Option<Status>,
    ) -> Result<Self, String> {
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let settings = Persisted::new(
            TypedFile::new(
                dir.join("settings.bin"),
                dir.join("settings.bak"),
                SETTINGS_AAD,
                "settings",
            ),
            "settings",
            keys.clone(),
        )
        .with_status(status.clone())
        .after_load(Box::new({
            let dir = dir.clone();
            move |data, source, key| import_settings(&dir, data, source, key)
        }));
        let state = Persisted::new(
            TypedFile::new(
                dir.join("kv.bin"),
                dir.join("kv.bak"),
                KV_AAD,
                "saved state",
            ),
            "saved state",
            keys.clone(),
        )
        .with_status(status.clone())
        .after_load(Box::new({
            let dir = dir.clone();
            move |data, source, _key| import_kv(&dir, data, source)
        }));
        Ok(Self {
            dir,
            keys,
            status,
            settings,
            state,
            forget_logins: AtomicBool::new(false),
        })
    }

    pub fn keys(&self) -> Arc<dyn KeySource> {
        self.keys.clone()
    }

    pub fn status(&self) -> Option<Status> {
        self.status.clone()
    }

    /// A setting that is not there, not a real boolean, or not readable right now (locked) is the default.
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.settings
            .read(|s| s.get(key).and_then(Value::as_bool))
            .flatten()
            .unwrap_or(default)
    }

    pub fn string(&self, key: &str) -> Option<String> {
        self.settings
            .read(|s| {
                s.get(key)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .filter(|s| !s.is_empty())
            })
            .flatten()
    }

    /// Empty while locked.
    #[cfg(test)]
    pub fn snapshot(&self) -> Value {
        self.snapshot_checked()
            .unwrap_or_else(|_| Value::Object(Map::new()))
    }

    pub fn snapshot_checked(&self) -> Result<Value, String> {
        self.settings
            .read(|s| Value::Object(s.clone()))
            .ok_or_else(|| "locked".to_string())
    }

    /// "Forget saved logins on exit" or "Clear data on exit". Still answers after a lock.
    pub fn forget_logins_on_exit(&self) -> bool {
        if let Some(v) = self.settings.read(|s| {
            ["forgetLoginsOnExit", "clearOnExit"]
                .iter()
                .any(|k| s.get(*k).and_then(Value::as_bool) == Some(true))
        }) {
            if self.forget_logins.swap(v, Ordering::SeqCst) != v {
                vault::forget_at_next_start(v);
            }
        }
        self.forget_logins.load(Ordering::SeqCst)
    }

    /// Shallow merge (null deletes a key), saved at once. Err while locked.
    pub fn merge(&self, patch: &Map<String, Value>) -> Result<Value, String> {
        let snap = self
            .settings
            .edit(|s| {
                for (k, v) in patch {
                    if v.is_null() {
                        s.remove(k);
                    } else {
                        s.insert(k.clone(), v.clone());
                    }
                }
                Value::Object(s.clone())
            })
            .ok_or("locked")?;
        let _ = self.settings.save(); // a failure is kept as a note and retried on the next change
        self.forget_logins_on_exit();
        Ok(snap)
    }

    pub fn kv_get(&self, key: &str) -> Result<Option<String>, String> {
        if !valid_key(key) {
            return Err("invalid key".into());
        }
        self.state
            .read(|d| d.map.get(key).cloned())
            .ok_or_else(|| "locked".to_string())
    }

    pub fn kv_set(&self, key: &str, value: String) -> Result<(), String> {
        if !valid_key(key) {
            return Err("invalid key".into());
        }
        if value.len() > MAX_VALUE_BYTES {
            return Err("value too large".into());
        }
        self.state
            .edit(|d| {
                let others: usize = d
                    .map
                    .iter()
                    .filter(|(k, _)| k.as_str() != key)
                    .map(|(_, v)| v.len())
                    .sum();
                if !d.map.contains_key(key) && d.map.len() >= MAX_KEYS {
                    return Err("too many stored items".to_string());
                }
                if others + value.len() > MAX_TOTAL_BYTES {
                    return Err("not enough storage space".to_string());
                }
                d.version = 1;
                d.map.insert(key.to_string(), value);
                Ok(())
            })
            .ok_or("locked")??;
        self.state.save()
    }

    /// The lock: save what is unsaved, then empty memory. Runs while the vault key is still held.
    /// True if a failed save meant changes were lost.
    pub fn flush_and_forget(&self) -> bool {
        self.forget_logins_on_exit(); // remember the switch before the settings are emptied
        let settings = self.settings.flush_and_forget();
        let state = self.state.flush_and_forget();
        settings || state
    }

    /// A save failed and its changes are still waiting.
    pub fn saves_failing(&self) -> bool {
        self.settings.failing() || self.state.failing()
    }

    /// Writes anything an earlier failed save left behind.
    pub fn retry_saves(&self) {
        let _ = self.settings.save();
        let _ = self.state.save();
    }

    /// Recoveries and failures worth telling the person about. Each is returned once.
    pub fn take_notes(&self) -> Vec<String> {
        let mut notes = self.settings.take_notes();
        notes.extend(self.state.take_notes());
        notes
    }
}

pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 40
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

// ---- importing the old plain files ---------------------------------------------------------

pub(crate) fn remove_stale_tmp(dir: &Path) {
    let Ok(read) = fs::read_dir(dir) else { return };
    for e in read.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "tmp") && p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
}

/// Keeps the raw bytes of a plain file we could not understand, encrypted, so nothing is lost and
/// nothing stays readable. Returns false if it could not be kept (then the plain file must stay).
pub(crate) fn keep_encrypted(raw: &[u8], to: &Path, key: &VaultKey) -> bool {
    crypto::seal(key.as_bytes(), ASIDE_AAD, raw)
        .ok()
        .is_some_and(|blob| atomic_write(to, &blob).is_ok())
}

fn import_settings(
    dir: &Path,
    data: &mut Map<String, Value>,
    source: Source,
    key: &VaultKey,
) -> Imported {
    let plain = dir.join("settings.json");
    let tmp_dir = dir.to_path_buf();
    let raw = match fs::read(&plain) {
        Ok(r) => r,
        Err(_) => {
            remove_stale_tmp(dir);
            return Imported::default();
        }
    };
    let cleanup = {
        let plain = plain.clone();
        Box::new(move || {
            let _ = fs::remove_file(&plain);
            remove_stale_tmp(&tmp_dir);
        }) as Box<dyn FnOnce() + Send>
    };
    if source != Source::Fresh {
        // Already encrypted (an interrupted earlier import): the encrypted copy wins.
        return Imported {
            cleanup: Some(cleanup),
            ..Imported::default()
        };
    }
    match serde_json::from_slice::<Value>(&raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
    {
        Some(map) => {
            *data = map;
            Imported {
                changed: true,
                cleanup: Some(cleanup),
                notes: vec![],
            }
        }
        None => {
            let aside = dir.join("settings.json.damaged.bin");
            if keep_encrypted(&raw, &aside, key) {
                Imported {
                    cleanup: Some(cleanup),
                    notes: vec![
                        "Your old settings file was damaged, so defaults are used. A protected copy was kept as settings.json.damaged.bin."
                            .into(),
                    ],
                    ..Imported::default()
                }
            } else {
                Imported {
                    notes: vec!["Your old settings file could not be read or protected.".into()],
                    ..Imported::default()
                }
            }
        }
    }
}

fn import_kv(dir: &Path, data: &mut KvDoc, source: Source) -> Imported {
    let folder = dir.join("data");
    let Ok(read) = fs::read_dir(&folder) else {
        return Imported::default();
    };
    let mut found: Vec<(String, String, PathBuf)> = Vec::new();
    let mut other: Vec<PathBuf> = Vec::new();
    for e in read.flatten() {
        let p = e.path();
        let stem = p.file_stem().and_then(|s| s.to_str()).map(str::to_owned);
        match (p.extension().and_then(|x| x.to_str()), stem, fs::read(&p)) {
            (Some("json"), Some(stem), Ok(bytes)) if valid_key(&stem) => {
                found.push((stem, String::from_utf8_lossy(&bytes).into_owned(), p));
            }
            _ => other.push(p),
        }
    }
    let mut changed = false;
    if source == Source::Fresh {
        for (k, v, _) in &found {
            if data.map.len() < MAX_KEYS && !data.map.contains_key(k) {
                data.map.insert(k.clone(), v.clone());
                changed = true;
            }
        }
        data.version = 1;
    }
    let paths: Vec<PathBuf> = found.into_iter().map(|(_, _, p)| p).chain(other).collect();
    let cleanup = Box::new(move || {
        for p in &paths {
            let _ = fs::remove_file(p);
        }
        let _ = fs::remove_dir(&folder); // only if empty
    }) as Box<dyn FnOnce() + Send>;
    Imported {
        changed,
        cleanup: Some(cleanup),
        notes: vec![],
    }
}

// ---- commands ------------------------------------------------------------------------------

#[tauri::command]
pub async fn settings_get(app: AppHandle, store: State<'_, Store>) -> Result<Value, String> {
    let snap = store.snapshot_checked()?;
    store.forget_logins_on_exit(); // known from here on, whatever happens next
    vault::on_unlocked(&app);
    Ok(snap)
}

/// Shallow-merge `patch` into settings (null deletes a key), persist, tell every
/// UI surface, and push privacy flags into already-open web views.
#[tauri::command]
pub async fn settings_patch(
    app: AppHandle,
    store: State<'_, Store>,
    patch: Value,
) -> Result<Value, String> {
    let obj = patch
        .as_object()
        .ok_or("settings patch must be an object")?;
    let snap = store.merge(obj)?;
    util::emit_ui(&app, "settings://changed", &snap);
    content::apply_config(&app);
    Ok(snap)
}

#[tauri::command]
pub async fn kv_get(
    app: AppHandle,
    store: State<'_, Store>,
    key: String,
) -> Result<Option<String>, String> {
    let value = store.kv_get(&key)?;
    vault::on_unlocked(&app);
    Ok(value)
}

#[tauri::command]
pub async fn kv_set(store: State<'_, Store>, key: String, value: String) -> Result<(), String> {
    store.kv_set(&key, value)
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub(crate) mod store_tests;
