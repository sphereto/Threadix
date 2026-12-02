//! Secret handling and the encrypted vault. Nothing here knows about Tauri or webviews.

pub mod crypto;
pub mod error;
pub mod history;
pub mod keystore;
pub mod lockout;
pub mod sealed;
pub mod secret;
pub mod vault;

pub use error::{Error, Result};
