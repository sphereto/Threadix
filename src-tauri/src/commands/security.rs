use crate::{
    error::{ApiError, ApiResult},
    state::{AppState, SecurityStatus},
    workspace,
};
use tauri::{AppHandle, State};

#[derive(serde::Serialize)]
pub struct Outcome {
    pub warning: Option<String>,
}

#[tauri::command]
pub fn security_status(state: State<'_, AppState>) -> SecurityStatus {
    state.status()
}

// Key derivation is deliberately slow (about a second), so it runs off the async threads.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(ApiError::internal)?
}

#[tauri::command]
pub async fn setup_secret(state: State<'_, AppState>, secret: String) -> ApiResult<Outcome> {
    let st = state.inner().clone();
    blocking(move || {
        Ok(Outcome {
            warning: st.setup(&secret)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn unlock(state: State<'_, AppState>, secret: String) -> ApiResult<Outcome> {
    let st = state.inner().clone();
    blocking(move || {
        Ok(Outcome {
            warning: st.unlock(&secret)?,
        })
    })
    .await
}

#[tauri::command]
pub async fn change_secret(state: State<'_, AppState>, old: String, new: String) -> ApiResult<()> {
    super::require_unlocked(&state)?;
    let st = state.inner().clone();
    blocking(move || Ok(st.change_secret(&old, &new)?)).await
}

#[tauri::command]
pub async fn lock(app: AppHandle, state: State<'_, AppState>) -> ApiResult<Outcome> {
    Ok(Outcome {
        warning: workspace::lock(&app, &state).await,
    })
}

#[tauri::command]
pub async fn lock_and_quit(app: AppHandle, state: State<'_, AppState>) -> ApiResult<()> {
    if state.begin_shutdown() {
        workspace::shutdown(&app, &state).await;
        app.exit(0);
    }
    Ok(())
}
