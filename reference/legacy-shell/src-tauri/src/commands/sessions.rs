use super::require_unlocked;
use crate::{
    error::{ApiError, ApiResult},
    host::{Frame, Nav},
    state::AppState,
    workspace,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use threadix_storage::{
    address::{self, Resolved},
    settings::{self, Isolation, Layout, Session, SHARED_KEY},
};

#[derive(Serialize)]
pub struct WorkspaceView {
    pub sessions: Vec<Session>,
    pub layout: Layout,
    pub portable: bool,
}

#[derive(Deserialize)]
pub struct FrameFor {
    pub id: String,
    #[serde(flatten)]
    pub frame: Frame,
}

#[tauri::command]
pub fn get_workspace(state: State<'_, AppState>) -> ApiResult<WorkspaceView> {
    require_unlocked(&state)?;
    let s = state.settings();
    Ok(WorkspaceView {
        sessions: s.sessions,
        layout: s.layout,
        portable: state.paths.edition() == threadix_storage::paths::Edition::Portable,
    })
}

#[tauri::command]
pub fn add_session(
    state: State<'_, AppState>,
    title: String,
    input: String,
    isolated: bool,
) -> ApiResult<Session> {
    require_unlocked(&state)?;
    let resolved = address::resolve(&input, state.settings().search_engine)?;
    let session = settings::new_session(
        &title,
        &resolved.url,
        if isolated {
            Isolation::Isolated
        } else {
            Isolation::Shared
        },
    )?;
    let added = session.clone();
    state.update_settings(|s| s.sessions.push(session))?;
    // The list is capped, so check it really went in.
    if state.settings().sessions.iter().any(|s| s.id == added.id) {
        Ok(added)
    } else {
        Err(ApiError::new(
            "invalid_input",
            format!("You can have at most {} sessions", settings::MAX_SESSIONS),
        ))
    }
}

#[tauri::command]
pub fn remove_session(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    let Some(session) = state.settings().sessions.into_iter().find(|s| s.id == id) else {
        return Err(ApiError::not_found());
    };
    state.host.close(&id);
    state.update_settings(|s| s.sessions.retain(|x| x.id != id))?;
    match session.isolation {
        Isolation::Isolated => {
            state.drop_session_cookies(&id);
            let _ = std::fs::remove_dir_all(state.host_dir.join(&id));
        }
        Isolation::Shared => {
            // The shared profile belongs to every shared tab; forget it only with the last one.
            let any_left = state
                .settings()
                .sessions
                .iter()
                .any(|s| s.isolation == Isolation::Shared);
            if !any_left {
                state.drop_session_cookies(SHARED_KEY);
                let _ = std::fs::remove_dir_all(state.host_dir.join("shared"));
            }
        }
    }
    let _ = state.save_vault();
    Ok(())
}

#[tauri::command]
pub fn rename_session(state: State<'_, AppState>, id: String, title: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.update_settings(|s| {
        if let Some(x) = s.sessions.iter_mut().find(|x| x.id == id) {
            x.title = title;
        }
    })?;
    Ok(())
}

#[tauri::command]
pub fn navigate(state: State<'_, AppState>, id: String, input: String) -> ApiResult<Resolved> {
    require_unlocked(&state)?;
    let resolved = address::resolve(&input, state.settings().search_engine)?;
    if !state.settings().sessions.iter().any(|s| s.id == id) {
        return Err(ApiError::not_found());
    }
    state.update_settings(|s| {
        if let Some(x) = s.sessions.iter_mut().find(|x| x.id == id) {
            x.url = resolved.url.clone();
        }
    })?;
    state
        .host
        .navigate(&id, &resolved.url)
        .map_err(ApiError::internal)?;
    Ok(resolved)
}

/// What the address bar would do with `input`, without doing it (for "Search for ..." hints).
#[tauri::command]
pub fn resolve_address(state: State<'_, AppState>, input: String) -> ApiResult<Resolved> {
    require_unlocked(&state)?;
    Ok(address::resolve(&input, state.settings().search_engine)?)
}

#[tauri::command]
pub fn session_nav(state: State<'_, AppState>, id: String, action: Nav) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.host.nav(&id, action);
    Ok(())
}

#[tauri::command]
pub fn set_layout(state: State<'_, AppState>, layout: Layout) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.update_settings(|s| s.layout = layout)?;
    Ok(())
}

#[tauri::command]
pub async fn set_frames(state: State<'_, AppState>, frames: Vec<FrameFor>) -> ApiResult<()> {
    require_unlocked(&state)?;
    workspace::apply_frames(
        &state,
        frames.into_iter().map(|f| (f.id, f.frame)).collect(),
    )
    .await
}

#[tauri::command]
pub fn move_session(state: State<'_, AppState>, id: String, to: usize) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.update_settings(|s| {
        settings::move_session(&mut s.sessions, &id, to);
    })?;
    Ok(())
}

#[tauri::command]
pub fn session_retry(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    let url = state
        .settings()
        .sessions
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.url)
        .ok_or_else(ApiError::not_found)?;
    state.host.navigate(&id, &url).map_err(ApiError::internal)
}

#[tauri::command]
pub fn focus_session(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.host.focus(&id);
    Ok(())
}
