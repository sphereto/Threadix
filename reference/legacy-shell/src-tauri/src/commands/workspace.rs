//! Tabs, isolated sessions, panes and the interface's own saved state.
//!
//! Every call that changes the workspace returns the whole new workspace, so the interface can
//! replace its copy instead of patching it and the two can never drift apart.

use super::require_unlocked;
use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::State;
use threadix_storage::{
    address::{self, Kind},
    settings::SHARED_KEY,
    workspace::{self, IsolatedEdit, Tab, Workspace},
};

#[derive(Serialize)]
pub struct TabOpened {
    pub tab: Tab,
    pub workspace: Workspace,
}

fn snapshot(state: &AppState) -> Workspace {
    state.workspace(Clone::clone)
}

/// An isolated session is a website, so typed text must resolve to an address, not a search.
fn site_address(state: &AppState, input: &str) -> ApiResult<String> {
    let r = address::resolve(input, state.settings().search_engine)?;
    match r.kind {
        Kind::Navigate => Ok(r.url),
        Kind::Search => Err(ApiError::new(
            "invalid_input",
            "Enter the address of the site, such as claude.ai",
        )),
    }
}

#[tauri::command]
pub fn workspace_get(state: State<'_, AppState>) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    Ok(snapshot(&state))
}

// ---- tabs (shared)

/// `input` is raw address-bar text or one of the `threadix://` pages. Searching in the address bar
/// opens a tab with `activate: true`.
#[tauri::command]
pub fn tab_open(state: State<'_, AppState>, input: String, activate: bool) -> ApiResult<TabOpened> {
    require_unlocked(&state)?;
    let url = if workspace::is_internal(input.trim()) {
        input.trim().to_string()
    } else {
        address::resolve(&input, state.settings().search_engine)?.url
    };
    let tab = state.edit_workspace(|w| w.open_tab(&url, activate))?;
    Ok(TabOpened {
        tab,
        workspace: snapshot(&state),
    })
}

#[tauri::command]
pub fn tab_close(state: State<'_, AppState>, id: String) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    if !state.edit_workspace(|w| w.close_tab(&id)) {
        return Err(ApiError::not_found());
    }
    // Only the page goes away. The shared logins and cache belong to the profile, as in a browser.
    state.host.close(&id);
    Ok(snapshot(&state))
}

#[tauri::command]
pub fn tab_activate(state: State<'_, AppState>, id: String) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    state.edit_workspace(|w| w.activate_tab(&id));
    Ok(snapshot(&state))
}

#[tauri::command]
pub fn tab_move(state: State<'_, AppState>, id: String, to: usize) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    state.edit_workspace(|w| w.move_tab(&id, to));
    Ok(snapshot(&state))
}

// ---- isolated sessions (the toolbar chips)

#[tauri::command]
pub fn isolated_add(
    state: State<'_, AppState>,
    name: String,
    input: String,
    color: Option<String>,
) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    let url = site_address(&state, &input)?;
    state.edit_workspace(|w| w.add_isolated(&name, &url, color.as_deref()))?;
    Ok(snapshot(&state))
}

#[tauri::command]
pub fn isolated_edit(
    state: State<'_, AppState>,
    id: String,
    edit: IsolatedEdit,
) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    let mut edit = edit;
    if let Some(input) = edit.url.take() {
        edit.url = Some(site_address(&state, &input)?);
    }
    state.edit_workspace(|w| w.edit_isolated(&id, &edit))?;
    Ok(snapshot(&state))
}

/// Removes the session and everything it stored: its page, its saved logins and its working data.
#[tauri::command]
pub fn isolated_remove(state: State<'_, AppState>, id: String) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    if !state.edit_workspace(|w| w.remove_isolated(&id)) {
        return Err(ApiError::not_found());
    }
    state.host.close(&id);
    state.drop_session_cookies(&id);
    debug_assert_ne!(id, SHARED_KEY);
    let _ = std::fs::remove_dir_all(state.host_dir.join(&id));
    let _ = state.save_vault();
    Ok(snapshot(&state))
}

#[tauri::command]
pub fn isolated_move(state: State<'_, AppState>, id: String, to: usize) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    state.edit_workspace(|w| w.move_isolated(&id, to));
    Ok(snapshot(&state))
}

// ---- panes

/// Opens the isolated session as a pane next to the tab's page, or closes it again.
#[tauri::command]
pub fn pane_toggle(state: State<'_, AppState>, id: String) -> ApiResult<Workspace> {
    require_unlocked(&state)?;
    state.edit_workspace(|w| w.toggle_pane(&id))?;
    Ok(snapshot(&state))
}

/// Pane widths after a drag, as relative weights keyed by `tab` or a session id.
#[tauri::command]
pub fn pane_weights_set(
    state: State<'_, AppState>,
    weights: BTreeMap<String, f32>,
) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.edit_workspace(|w| w.set_weights(weights));
    Ok(())
}

// ---- the interface's own saved state (encrypted)

#[tauri::command]
pub fn state_get(state: State<'_, AppState>, key: String) -> ApiResult<Option<serde_json::Value>> {
    require_unlocked(&state)?;
    Ok(state.ui_state(|kv| kv.get(&key).cloned()))
}

#[tauri::command]
pub fn state_set(
    state: State<'_, AppState>,
    key: String,
    value: serde_json::Value,
) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.edit_ui_state(|kv| kv.set(&key, value))?;
    Ok(())
}

#[tauri::command]
pub fn state_remove(state: State<'_, AppState>, key: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.edit_ui_state(|kv| kv.remove(&key));
    Ok(())
}
