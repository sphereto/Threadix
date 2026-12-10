//! The only functions the UI can call. Each one checks, delegates to a service, and returns.

pub mod app;
pub mod downloads;
pub mod history;
pub mod security;
pub mod sessions;
pub mod system;
pub mod workspace;

use crate::{
    error::{ApiError, ApiResult},
    state::AppState,
};

pub fn require_unlocked(state: &AppState) -> ApiResult<()> {
    if state.is_unlocked() {
        Ok(())
    } else {
        Err(ApiError::locked())
    }
}
