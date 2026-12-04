//! Popouts, window controls, stats and focus time.

use super::require_unlocked;
use crate::{
    error::{ApiError, ApiResult},
    popout,
    state::AppState,
    workspace,
};
use serde::Serialize;
use std::{collections::BTreeMap, sync::atomic::Ordering};
use tauri::{AppHandle, Manager, State};

// ---- popouts

/// Opens a popout (`menu`, `downloads`, `settings`), or closes it if it is already open.
/// `chrome_height` is how tall the title bar plus toolbar is, so the popout can hang below it.
#[tauri::command]
pub fn popout_open(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    chrome_height: Option<f64>,
) -> ApiResult<()> {
    require_unlocked(&state)?;
    popout::toggle(
        &app,
        state.popout_guard_ref(),
        &kind,
        chrome_height.unwrap_or(popout::DEFAULT_CHROME_HEIGHT),
    )
    .map_err(ApiError::internal)
}

/// Called by the popout itself when it loses focus or finishes its job.
#[tauri::command]
pub fn popout_close(app: AppHandle, state: State<'_, AppState>, kind: String) -> ApiResult<()> {
    popout::dismiss(&app, state.popout_guard_ref(), &kind);
    Ok(())
}

// ---- window (for the interface's own title bar)

#[tauri::command]
pub fn window_minimize(app: AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = w.minimize();
    }
}

#[tauri::command]
pub fn window_toggle_maximize(app: AppHandle) {
    if let Some(w) = app.get_window("main") {
        let _ = if w.is_maximized().unwrap_or(false) {
            w.unmaximize()
        } else {
            w.maximize()
        };
    }
}

/// Same as Lock and quit: logins are saved and the working data wiped before the app exits.
#[tauri::command]
pub async fn window_close(app: AppHandle, state: State<'_, AppState>) -> ApiResult<()> {
    workspace::quit(&app, &state).await;
    Ok(())
}

// ---- stats and focus time

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub trackers_blocked: u64,
    pub uptime_secs: u64,
    pub memory_mb: Option<u64>,
    pub version: &'static str,
    pub download_dir: Option<String>,
}

#[tauri::command]
pub fn get_stats(app: AppHandle, state: State<'_, AppState>) -> ApiResult<Stats> {
    require_unlocked(&state)?;
    Ok(Stats {
        trackers_blocked: state.blocked.load(Ordering::Relaxed),
        uptime_secs: state.started.elapsed().as_secs(),
        memory_mb: memory_stats::memory_stats().map(|m| (m.physical_mem / (1024 * 1024)) as u64),
        version: env!("CARGO_PKG_VERSION"),
        download_dir: app
            .path()
            .download_dir()
            .ok()
            .map(|p| p.display().to_string()),
    })
}

/// One minute of use on `day` (`YYYY-MM-DD`, the user's own date). Returns every day's minutes.
#[tauri::command]
pub fn focus_tick(state: State<'_, AppState>, day: String) -> ApiResult<BTreeMap<String, u32>> {
    require_unlocked(&state)?;
    Ok(state.focus_tick(&day)?)
}

#[tauri::command]
pub fn focus_get(state: State<'_, AppState>) -> ApiResult<BTreeMap<String, u32>> {
    require_unlocked(&state)?;
    Ok(state.focus_days())
}
