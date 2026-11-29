//! The one error shape the UI sees. Mapping lives here so commands stay one-liners.

use serde::Serialize;
use threadix_security as security;
use threadix_storage as storage;

#[derive(Serialize, Debug)]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
    pub retry_after_secs: Option<u64>,
    pub attempts_left: Option<u32>,
}

pub type ApiResult<T> = Result<T, ApiError>;

impl ApiError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retry_after_secs: None,
            attempts_left: None,
        }
    }
    pub fn locked() -> Self {
        Self::new("locked", "Threadix is locked")
    }
    pub fn not_found() -> Self {
        Self::new("not_found", "That session no longer exists")
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        Self::new("internal", e.to_string())
    }
}

impl From<security::Error> for ApiError {
    fn from(e: security::Error) -> Self {
        use security::Error as E;
        let mut out = match &e {
            E::InvalidInput(_) => Self::new("invalid_input", e.to_string()),
            E::WrongSecret { .. } => Self::new("wrong_secret", e.to_string()),
            E::LockedOut { .. } => Self::new("locked_out", e.to_string()),
            E::NotConfigured => Self::new("not_configured", e.to_string()),
            E::AlreadyConfigured => Self::new("already_configured", e.to_string()),
            E::Corrupt(_) => Self::new("corrupt", e.to_string()),
            E::Crypto | E::Io(_) | E::Json(_) => Self::internal(&e),
        };
        match e {
            E::WrongSecret { attempts_left } => out.attempts_left = Some(attempts_left),
            E::LockedOut { retry_after_secs } => out.retry_after_secs = Some(retry_after_secs),
            _ => {}
        }
        out
    }
}

impl From<storage::Error> for ApiError {
    fn from(e: storage::Error) -> Self {
        match e {
            storage::Error::InvalidInput(m) => Self::new("invalid_input", m),
            other => Self::internal(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_secret_carries_attempts_left() {
        let e: ApiError = security::Error::WrongSecret { attempts_left: 3 }.into();
        assert_eq!((e.code, e.attempts_left), ("wrong_secret", Some(3)));
    }

    #[test]
    fn lockout_carries_the_wait() {
        let e: ApiError = security::Error::LockedOut {
            retry_after_secs: 30,
        }
        .into();
        assert_eq!((e.code, e.retry_after_secs), ("locked_out", Some(30)));
    }

    #[test]
    fn io_errors_do_not_leak_as_user_text_codes() {
        let e: ApiError = security::Error::Io(std::io::Error::other("disk")).into();
        assert_eq!(e.code, "internal");
    }
}
