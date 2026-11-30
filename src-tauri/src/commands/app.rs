//! Settings, diagnostics and opening folders.

use super::require_unlocked;
use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use threadix_storage::paths::Edition;

#[derive(Serialize)]
pub struct SettingsView {
    pub idle_unload_minutes: u32,
    pub suspend_after_minutes: u32,
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> ApiResult<SettingsView> {
    require_unlocked(&state)?;
    let s = state.settings();
    Ok(SettingsView {
        idle_unload_minutes: s.idle_unload_minutes,
        suspend_after_minutes: s.suspend_after_minutes,
    })
}

#[tauri::command]
pub fn set_idle_unload(state: State<'_, AppState>, minutes: u32) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.update_settings(|s| s.idle_unload_minutes = minutes)?;
    Ok(())
}

#[tauri::command]
pub fn set_suspend_after(state: State<'_, AppState>, minutes: u32) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.update_settings(|s| s.suspend_after_minutes = minutes)?;
    Ok(())
}

#[derive(Serialize)]
pub struct Diagnostics {
    pub version: &'static str,
    pub edition: &'static str,
    pub data_dir: String,
    pub webview: String,
}

/// Safe to show on the lock screen too: no secrets, only where things live.
#[tauri::command]
pub fn get_diagnostics(state: State<'_, AppState>) -> Diagnostics {
    Diagnostics {
        version: env!("CARGO_PKG_VERSION"),
        edition: if state.paths.edition() == Edition::Portable {
            "portable"
        } else {
            "installed"
        },
        data_dir: state.paths.root().display().to_string(),
        webview: tauri::webview_version().unwrap_or_else(|_| "unknown".into()),
    }
}

/// Only these folders, never a path the UI supplies.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathTarget {
    Data,
    Logs,
    Downloads,
}

#[tauri::command]
pub fn open_path(app: AppHandle, state: State<'_, AppState>, target: PathTarget) -> ApiResult<()> {
    let dir = match target {
        PathTarget::Data => state.paths.root().to_path_buf(),
        PathTarget::Logs => state.paths.logs(),
        PathTarget::Downloads => app.path().download_dir().map_err(ApiError::internal)?,
    };
    webbrowser::open(&dir.to_string_lossy()).map_err(ApiError::internal)
}
