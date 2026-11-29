use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("wrong PIN or passphrase ({attempts_left} free attempts left)")]
    WrongSecret { attempts_left: u32 },
    #[error("too many attempts, try again in {retry_after_secs}s")]
    LockedOut { retry_after_secs: u64 },
    #[error("no PIN or passphrase has been set up yet")]
    NotConfigured,
    #[error("a PIN or passphrase is already set up")]
    AlreadyConfigured,
    #[error("{0} is damaged")]
    Corrupt(&'static str),
    #[error("encryption failed")]
    Crypto,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}
