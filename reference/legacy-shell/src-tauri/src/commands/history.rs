//! Browsing history of shared sessions.

use super::require_unlocked;
use crate::{error::ApiResult, state::AppState};
use tauri::State;
use threadix_security::history::Entry;

#[tauri::command]
pub fn search_history(
    state: State<'_, AppState>,
    query: String,
    limit: usize,
) -> ApiResult<Vec<Entry>> {
    require_unlocked(&state)?;
    Ok(state.search_history(&query, limit.min(500)))
}

#[tauri::command]
pub fn remove_history_entry(state: State<'_, AppState>, url: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.remove_history(&url);
    Ok(())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.clear_history();
    Ok(())
}
