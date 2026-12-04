//! The downloads list. Files are always named by download id, never by a path from the interface,
//! so the interface cannot ask the backend to open or reveal an arbitrary file.

use super::require_unlocked;
use crate::{
    downloads,
    error::{ApiError, ApiResult},
    state::AppState,
};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use threadix_storage::downloads::{is_risky, Item};

fn file_of(state: &AppState, id: &str) -> ApiResult<(Item, PathBuf)> {
    let item = state
        .downloads(|d| d.find(id).cloned())
        .ok_or_else(ApiError::not_found)?;
    let path = PathBuf::from(item.path.clone().ok_or_else(ApiError::not_found)?);
    if path.exists() {
        Ok((item, path))
    } else {
        Err(ApiError::new("not_found", "That file is no longer there"))
    }
}

#[tauri::command]
pub fn downloads_list(state: State<'_, AppState>) -> ApiResult<Vec<Item>> {
    require_unlocked(&state)?;
    Ok(state.downloads(|d| d.items.clone()))
}

/// Forgets finished and failed entries. The files themselves are not touched.
#[tauri::command]
pub fn downloads_clear(app: AppHandle, state: State<'_, AppState>) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.edit_downloads(|d| d.clear_finished());
    downloads::broadcast(&app);
    Ok(())
}

#[tauri::command]
pub fn downloads_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    state.edit_downloads(|d| d.remove(&id));
    downloads::broadcast(&app);
    Ok(())
}

#[tauri::command]
pub fn downloads_reveal(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    let (_, path) = file_of(&state, &id)?;
    downloads::reveal(&path).map_err(ApiError::internal)
}

/// Opens the file with its usual program, except programs and scripts, which are only shown in
/// their folder.
#[tauri::command]
pub fn downloads_open(state: State<'_, AppState>, id: String) -> ApiResult<()> {
    require_unlocked(&state)?;
    let (item, path) = file_of(&state, &id)?;
    if is_risky(&item.file_name) {
        return Err(ApiError::new("invalid_input", "This kind of file can run code, so it isn’t opened from here. Use Show in folder instead."));
    }
    downloads::open_file(&path).map_err(ApiError::internal)
}

#[tauri::command]
pub fn downloads_open_folder(app: AppHandle) -> ApiResult<()> {
    let dir = app.path().download_dir().map_err(ApiError::internal)?;
    webbrowser::open(&dir.to_string_lossy()).map_err(ApiError::internal)
}
