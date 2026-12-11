//! Durable app data lives in Rust-owned JSON files (not webview localStorage),
//! so "clear browsing data on exit" can never wipe bookmarks, tabs or settings.
use serde_json::{Map, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager, State};

use crate::{content, util};

pub struct Store {
    pub dir: PathBuf,
    settings: Mutex<Map<String, Value>>,
}

pub fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

impl Store {
    pub fn init(app: &AppHandle) -> Result<Self, String> {
        let dir = match crate::portable::data_dir() {
            Some(d) => d,
            None => app.path().app_config_dir().map_err(|e| e.to_string())?,
        };
        fs::create_dir_all(dir.join("data")).map_err(|e| e.to_string())?;
        let settings = fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        Ok(Self {
            dir,
            settings: Mutex::new(settings),
        })
    }

    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.settings
            .lock()
            .unwrap()
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    pub fn string(&self, key: &str) -> Option<String> {
        self.settings
            .lock()
            .unwrap()
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
    }

    pub fn snapshot(&self) -> Value {
        Value::Object(self.settings.lock().unwrap().clone())
    }

    fn merge(&self, patch: &Map<String, Value>) -> Value {
        let mut s = self.settings.lock().unwrap();
        for (k, v) in patch {
            if v.is_null() {
                s.remove(k);
            } else {
                s.insert(k.clone(), v.clone());
            }
        }
        let snap = Value::Object(s.clone());
        let _ = write_atomic(&self.dir.join("settings.json"), &snap.to_string());
        snap
    }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 40
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[tauri::command]
pub async fn settings_get(store: State<'_, Store>) -> Result<Value, String> {
    Ok(store.snapshot())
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
    let snap = store.merge(obj);
    util::emit_ui(&app, "settings://changed", &snap);
    content::apply_config(&app);
    Ok(snap)
}

#[tauri::command]
pub async fn kv_get(store: State<'_, Store>, key: String) -> Result<Option<String>, String> {
    if !valid_key(&key) {
        return Err("invalid key".into());
    }
    Ok(fs::read_to_string(store.dir.join("data").join(format!("{key}.json"))).ok())
}

#[tauri::command]
pub async fn kv_set(store: State<'_, Store>, key: String, value: String) -> Result<(), String> {
    if !valid_key(&key) {
        return Err("invalid key".into());
    }
    if value.len() > 16 * 1024 * 1024 {
        return Err("value too large".into());
    }
    write_atomic(&store.dir.join("data").join(format!("{key}.json")), &value)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub(crate) mod store_tests;
