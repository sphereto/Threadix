//! The lock itself: first-run setup, unlock, change secret. No Tauri in here, so every rule is
//! unit-tested directly. The wiring to windows and commands lives in `../security.rs`.

use serde::Serialize;
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use threadix_security::{
    keystore::{Keystore, VaultKey},
    secret::{KdfParams, SecretKind},
    Error as KeyError,
};

/// What the interface needs to draw the lock screen. Shape is fixed by `docs/plan/CONTRACT.md`.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub configured: bool,
    pub unlocked: bool,
    /// `"pin"` shows a PIN pad, `"passphrase"` a text field, `null` means first run.
    pub kind: Option<SecretKind>,
    pub failed_attempts: u32,
    /// Seconds until another try is allowed; `null` when a try is allowed now.
    pub retry_after_secs: Option<u64>,
    /// A PIN or passphrase chosen by the person guards the app. False when it opens by itself.
    pub protected: bool,
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Readable text for the lock screen. Never contains the secret.
pub fn describe(e: &KeyError) -> String {
    match e {
        KeyError::WrongSecret { attempts_left } if *attempts_left > 0 => format!(
            "Wrong PIN or passphrase. {attempts_left} {} before a delay.",
            if *attempts_left == 1 { "try" } else { "tries" }
        ),
        KeyError::WrongSecret { .. } => "Wrong PIN or passphrase.".into(),
        KeyError::LockedOut { retry_after_secs } => {
            format!("Too many attempts. Try again in {retry_after_secs}s.")
        }
        KeyError::Corrupt(_) => {
            "The lock file (config.json) is damaged. Threadix will not overwrite it: \
             restore it from a backup."
                .into()
        }
        KeyError::NotConfigured => "No PIN or passphrase has been set up yet.".into(),
        KeyError::AlreadyConfigured => "A PIN or passphrase is already set up.".into(),
        other => {
            let s = other.to_string();
            let mut c = s.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or(s)
        }
    }
}

pub struct Lock {
    keys: Keystore,
    /// Present only while unlocked; wiped from memory when dropped.
    key: Option<VaultKey>,
}

impl Lock {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, String> {
        Self::open_with(path, KdfParams::default())
    }

    /// `kdf` is the cost used when a secret is set (tests use a cheap one).
    pub fn open_with(path: impl Into<PathBuf>, kdf: KdfParams) -> Result<Self, String> {
        let mut keys = Keystore::open_with_kdf(path, kdf).map_err(|e| describe(&e))?;
        keys.follow_clock(now_secs());
        Ok(Self { keys, key: None })
    }

    pub fn status(&self, now: i64) -> Status {
        Status {
            configured: self.keys.is_configured(),
            unlocked: self.key.is_some(),
            kind: self.keys.kind(),
            failed_attempts: self.keys.failed_attempts(),
            retry_after_secs: self.keys.retry_after_secs(now),
            protected: self.keys.is_configured(),
        }
    }

    pub fn set_kdf(&mut self, kdf: KdfParams) {
        self.keys.set_new_kdf(kdf);
    }

    pub fn is_unlocked(&self) -> bool {
        self.key.is_some()
    }

    pub fn key(&self) -> Option<&VaultKey> {
        self.key.as_ref()
    }

    /// First run. Leaves the app unlocked, because the person just chose the secret.
    pub fn setup(&mut self, secret: &str, now: i64) -> Result<Status, String> {
        self.key = Some(self.keys.setup(secret).map_err(|e| describe(&e))?);
        Ok(self.status(now))
    }

    /// A wrong guess is counted and saved before it is reported (see `Keystore::unlock`), so the
    /// delay survives a restart. Unlocking while already unlocked changes nothing.
    pub fn unlock(&mut self, secret: &str, now: i64) -> Result<Status, String> {
        if self.key.is_none() {
            self.key = Some(self.keys.unlock(secret, now).map_err(|e| describe(&e))?);
        }
        Ok(self.status(now))
    }

    /// Opens with the random secret of an app without a password. False: it opens nothing.
    pub fn open_with_random(&mut self, secret: &str) -> Result<bool, String> {
        if self.key.is_none() {
            self.key = self
                .keys
                .open_with_random(secret)
                .map_err(|e| describe(&e))?;
        }
        Ok(self.key.is_some())
    }

    /// Drops the key. Returns whether anything was unlocked.
    pub fn lock(&mut self) -> bool {
        self.key.take().is_some()
    }

    /// Needs the app to be unlocked *and* the old secret, which counts toward the lockout.
    pub fn change_secret(&mut self, old: &str, new: &str, now: i64) -> Result<(), String> {
        if self.key.is_none() {
            return Err("locked".into());
        }
        self.keys
            .change_secret(old, new, now)
            .map_err(|e| describe(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fast() -> KdfParams {
        KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        }
    }
    pub(crate) fn open(dir: &Path) -> Lock {
        Lock::open_with(dir.join("config.json"), fast()).unwrap()
    }

    #[test]
    fn first_run_is_locked_and_unconfigured() {
        let d = tempfile::tempdir().unwrap();
        let s = open(d.path()).status(0);
        assert_eq!(
            s,
            Status {
                configured: false,
                unlocked: false,
                kind: None,
                failed_attempts: 0,
                retry_after_secs: None,
                protected: false
            }
        );
    }

    #[test]
    fn setup_lock_unlock_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        let s = l.setup("123456", 0).unwrap();
        assert!(s.configured && s.unlocked);
        assert_eq!(s.kind, Some(SecretKind::Pin));
        assert!(l.lock());
        assert!(!l.is_unlocked() && l.key().is_none());
        assert!(!l.lock(), "locking twice reports nothing was open");
        assert!(l.unlock("123456", 0).unwrap().unlocked);
        // a fresh start is locked again, and the same secret opens it
        let mut again = open(d.path());
        assert!(!again.status(0).unlocked);
        assert!(again.unlock("123456", 0).unwrap().unlocked);
    }

    #[test]
    fn passphrase_is_reported_as_such() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        let s = l.setup("correct horse battery", 0).unwrap();
        assert_eq!(s.kind, Some(SecretKind::Passphrase));
    }

    #[test]
    fn bad_secrets_are_refused_with_a_reason() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        for bad in ["", "12345", "1234567", "abcdef", "short pass"] {
            let e = l.setup(bad, 0).unwrap_err();
            assert!(e.contains("6-digit PIN"), "{bad}: {e}");
        }
        assert!(!l.status(0).configured, "nothing was written");
    }

    #[test]
    fn second_setup_is_refused_and_keeps_the_first_secret() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.setup("123456", 0).unwrap();
        l.lock();
        assert!(l.setup("654321", 0).unwrap_err().contains("already"));
        assert!(l.unlock("123456", 0).is_ok());
    }

    #[test]
    fn unlock_before_setup_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        assert!(open(d.path())
            .unlock("123456", 0)
            .unwrap_err()
            .contains("No PIN"));
    }

    #[test]
    fn wrong_secret_counts_down_then_shows_the_delay() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.setup("123456", 1000).unwrap();
        l.lock();
        let first = l.unlock("000000", 1000).unwrap_err();
        assert_eq!(first, "Wrong PIN or passphrase. 4 tries before a delay.");
        for _ in 0..3 {
            l.unlock("000000", 1000).unwrap_err();
        }
        assert_eq!(
            l.unlock("000000", 1000).unwrap_err(),
            "Wrong PIN or passphrase."
        );
        let s = l.status(1000);
        assert_eq!((s.failed_attempts, s.retry_after_secs), (5, Some(30)));
        // even the right secret is refused until the delay is over
        assert!(l.unlock("123456", 1010).unwrap_err().contains("20s"));
        assert!(!l.status(1010).unlocked);
        assert!(l.unlock("123456", 1031).unwrap().unlocked);
        assert_eq!(l.status(1031).failed_attempts, 0);
    }

    #[test]
    fn the_delay_survives_a_restart() {
        let d = tempfile::tempdir().unwrap();
        {
            let mut l = open(d.path());
            l.setup("123456", 1000).unwrap();
            l.lock();
            for _ in 0..5 {
                let _ = l.unlock("000000", 1000);
            }
        }
        let mut restarted = open(d.path());
        let s = restarted.status(1005);
        assert_eq!((s.failed_attempts, s.retry_after_secs), (5, Some(25)));
        assert!(restarted.unlock("123456", 1005).is_err());
        assert!(restarted.unlock("123456", 1031).unwrap().unlocked);
    }

    #[test]
    fn change_secret_needs_unlocked_and_the_old_secret() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.setup("123456", 0).unwrap();
        assert!(l
            .change_secret("123456", "a long passphrase here", 0)
            .is_ok());
        assert_eq!(l.status(0).kind, Some(SecretKind::Passphrase));
        assert!(l
            .change_secret("wrong one here!", "654321", 0)
            .unwrap_err()
            .starts_with("Wrong"));
        assert!(l.change_secret("a long passphrase here", "bad", 0).is_err());
        l.lock();
        assert_eq!(
            l.change_secret("a long passphrase here", "654321", 0),
            Err("locked".into())
        );
        let mut again = open(d.path());
        assert!(again.unlock("123456", 0).is_err(), "old secret is gone");
        assert!(again.unlock("a long passphrase here", 0).is_ok());
    }

    #[test]
    fn a_damaged_config_is_reported_and_not_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        std::fs::write(&p, b"{ nope").unwrap();
        let e = Lock::open_with(&p, fast()).err().unwrap();
        assert!(e.contains("damaged"), "{e}");
        assert_eq!(std::fs::read(&p).unwrap(), b"{ nope");
    }

    #[test]
    fn nothing_secret_ends_up_in_messages_or_the_config_file() {
        let d = tempfile::tempdir().unwrap();
        let mut l = open(d.path());
        l.setup("a very private phrase", 0).unwrap();
        l.lock();
        let e = l.unlock("another private phrase", 0).unwrap_err();
        assert!(!e.contains("private"));
        let file = std::fs::read_to_string(d.path().join("config.json")).unwrap();
        assert!(!file.contains("private"));
    }
}
