//! Everything about where Threadix keeps its files and the non-secret preferences in them.
//! No encryption here (see `threadix-security`) and no UI types.

pub mod address;
pub mod downloads;
pub mod error;
pub mod focus;
pub mod fsutil;
pub mod ids;
pub mod kv;
pub mod paths;
pub mod settings;
pub mod workspace;

pub use error::{Error, Result};
