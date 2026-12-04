//! Services that act on the whole workspace: save logins, lock, shut down, background upkeep.
//! Commands call these; none of this is UI-specific.

use crate::{error::ApiResult, host::Frame, popup, state::AppState, window_state};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const AUTOSAVE_EVERY: Duration = Duration::from_secs(30);

/// Show these sessions in these rectangles (creating webviews on first use).
pub async fn apply_frames(state: &AppState, frames: Vec<(String, Frame)>) -> ApiResult<()> {
    let frames: Vec<_> = frames.into_iter().filter(|(_, f)| f.valid()).collect();
    // Ids that name nothing (a tab that was just closed, say) are ignored rather than being an error.
    let views: Vec<_> = frames
        .iter()
        .filter_map(|(id, _)| state.view_spec(id))
        .collect();
    let cookies = state.cookies_snapshot();
    state
        .host
        .apply(&views, &frames, &cookies)
        .await
        .map_err(crate::error::ApiError::internal)
}

/// Read every live session's cookies into the vault data. Returns true if anything changed.
/// A session that reads back empty keeps its previous entry, so a glitch can't wipe a login.
pub fn collect_cookies(state: &AppState) -> bool {
    let mut changed = false;
    for (id, key) in state.host.cookie_sources() {
        match state.host.read_cookies(&id) {
            Ok(read) if !read.is_empty() => changed |= state.set_session_cookies(&key, read),
            _ => {}
        }
    }
    changed
}

/// Best effort: the webview may still hold files for a moment after it closes.
fn wipe_host_data(state: &AppState) {
    for _ in 0..3 {
        match std::fs::remove_dir_all(&state.host_dir) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(150)),
        }
    }
}

/// Anything in the host folder at launch is a leftover from a crash or a pulled drive.
pub fn wipe_leftovers(state: &AppState) {
    wipe_host_data(state);
}

/// Save logins, close every session and pop-up, wipe host data and forget the key.
/// Returns a warning if the logins could not be saved.
pub async fn lock(app: &AppHandle, state: &AppState) -> Option<String> {
    log::info!("locking");
    let mut warning = None;
    if collect_cookies(state) && state.save_vault().is_err() {
        warning = Some("Your logins could not be saved. Is the drive still connected?".to_string());
    }
    if let Err(e) = state.save_persisted() {
        log::warn!("workspace data not saved: {e}");
    }
    crate::popout::close(app);
    popup::close_all(app);
    state.host.close_all();
    let st = state.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || wipe_host_data(&st)).await;
    state.forget_key();
    warning
}

/// Locks, wipes and exits. The first request does the work; a second one is ignored.
pub async fn quit(app: &AppHandle, state: &AppState) {
    if state.begin_shutdown() {
        shutdown(app, state).await;
        app.exit(0);
    }
}

pub async fn shutdown(app: &AppHandle, state: &AppState) {
    window_state::remember(app, state);
    let _ = lock(app, state).await;
}

#[derive(serde::Serialize, Clone)]
struct AutoLocked {
    warning: Option<String>,
}

#[derive(serde::Serialize, Clone)]
struct VaultStatus {
    ok: bool,
}

/// Autosave logins and unload sessions that have been hidden for too long.
/// If a save fails (drive pulled out?) it is retried every tick and the UI is told, so a stale
/// vault never goes unnoticed.
pub fn spawn_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(AUTOSAVE_EVERY);
        let mut dirty = false;
        let mut last_ok = true;
        loop {
            tick.tick().await;
            let state = app.state::<AppState>();
            if !state.is_unlocked() {
                dirty = false;
                continue;
            }
            let settings = state.settings();
            let idle = crate::idle::since_last_input();
            if idle.is_some_and(|d| crate::idle::is_idle(d, settings.auto_lock_minutes)) {
                log::info!(
                    "locking after {} minutes without input",
                    settings.auto_lock_minutes
                );
                let warning = lock(&app, &state).await;
                dirty = false;
                let _ = app.emit_to("ui", "auto-locked", AutoLocked { warning });
                continue;
            }
            dirty |= collect_cookies(&state);
            if state.persisted_dirty() {
                if let Err(e) = state.save_persisted() {
                    log::warn!("autosave of workspace data failed: {e}");
                }
            }
            if dirty {
                let ok = match state.save_vault() {
                    Ok(()) => {
                        dirty = false;
                        true
                    }
                    Err(e) => {
                        log::warn!("autosave failed: {e}");
                        false
                    }
                };
                if ok != last_ok {
                    last_ok = ok;
                    let _ = app.emit_to("ui", "vault-status", VaultStatus { ok });
                }
            }
            if settings.suspend_after_minutes > 0 {
                let after = Duration::from_secs(u64::from(settings.suspend_after_minutes) * 60);
                for id in state.host.suspend_idle(after) {
                    log::info!("suspended idle session {id}");
                }
            }
            let minutes = settings.idle_unload_minutes;
            if minutes > 0 {
                for id in state
                    .host
                    .idle(Duration::from_secs(u64::from(minutes) * 60))
                {
                    log::info!("unloading idle session {id}");
                    state.host.close(&id);
                }
            }
        }
    });
}
