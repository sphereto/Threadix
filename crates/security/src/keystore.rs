//! `config.json`: the random vault key, wrapped by a key derived from the PIN or passphrase.
//! The secret never encrypts the vault directly, so changing it re-wraps 32 bytes and nothing
//! else. A wrong secret fails the authenticated unwrap, so no verifier is stored.

use crate::{
    crypto::{self, KEY_LEN},
    lockout::LockoutState,
    secret::{self, KdfParams, SecretKind},
    Error, Result,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use threadix_storage::fsutil::atomic_write;
use zeroize::Zeroizing;

const WRAP_AAD: &[u8] = b"threadix/keywrap/v2";
const SALT_LEN: usize = 16;

/// The key that encrypts the vault. Held only while unlocked; wiped from memory on drop.
pub struct VaultKey(Zeroizing<[u8; KEY_LEN]>);

impl VaultKey {
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
    fn from_bytes(b: [u8; KEY_LEN]) -> Self {
        Self(Zeroizing::new(b))
    }
}

impl std::fmt::Debug for VaultKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VaultKey(<redacted>)")
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct ConfigFile {
    version: u32,
    kind: SecretKind,
    kdf: KdfParams,
    salt: String,
    wrapped_key: String,
    #[serde(default)]
    lockout: LockoutState,
}

pub struct Keystore {
    path: PathBuf,
    cfg: Option<ConfigFile>,
    /// Cost used when a new secret is set. Existing drives keep the cost stored in their file.
    new_kdf: KdfParams,
}

/// A random secret for running without a password: 256 bits, as text.
pub fn random_secret() -> Result<String> {
    let bytes: [u8; 32] = crypto::random()?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn write_cfg(path: &Path, cfg: &ConfigFile) -> Result<()> {
    Ok(atomic_write(path, &serde_json::to_vec_pretty(cfg)?)?)
}

impl Keystore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        Self::open_with_kdf(path, KdfParams::default())
    }

    pub fn open_with_kdf(path: impl Into<PathBuf>, new_kdf: KdfParams) -> Result<Self> {
        let path = path.into();
        let cfg = match fs::read(&path) {
            Ok(b) => Some(serde_json::from_slice(&b).map_err(|_| Error::Corrupt("config"))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok(Self { path, cfg, new_kdf })
    }

    /// The cost used the next time a secret is set or changed.
    pub fn set_new_kdf(&mut self, kdf: KdfParams) {
        self.new_kdf = kdf;
    }

    /// Call at start: see `LockoutState::follow_clock`.
    pub fn follow_clock(&mut self, now: i64) {
        if let Some(cfg) = self.cfg.as_mut() {
            cfg.lockout.follow_clock(now);
        }
    }

    pub fn is_configured(&self) -> bool {
        self.cfg.is_some()
    }

    /// Lets the lock screen show a PIN pad or a passphrase field.
    pub fn kind(&self) -> Option<SecretKind> {
        self.cfg.as_ref().map(|c| c.kind)
    }

    pub fn failed_attempts(&self) -> u32 {
        self.cfg.as_ref().map_or(0, |c| c.lockout.failed_attempts)
    }

    pub fn retry_after_secs(&self, now: i64) -> Option<u64> {
        self.cfg
            .as_ref()
            .and_then(|c| c.lockout.remaining_secs(now))
    }

    fn wrap(&self, secret: &str, key: &[u8; KEY_LEN]) -> Result<(String, String)> {
        let salt: [u8; SALT_LEN] = crypto::random()?;
        let kek = secret::derive_kek(secret, &salt, self.new_kdf)?;
        let wrapped = crypto::seal(&kek, WRAP_AAD, key)?;
        Ok((B64.encode(salt), B64.encode(wrapped)))
    }

    /// First run: create the vault key and protect it with `secret`.
    pub fn setup(&mut self, secret: &str) -> Result<VaultKey> {
        if self.cfg.is_some() {
            return Err(Error::AlreadyConfigured);
        }
        let kind = secret::classify(secret)?;
        let key: [u8; KEY_LEN] = crypto::random()?;
        let (salt, wrapped_key) = self.wrap(secret, &key)?;
        let cfg = ConfigFile {
            version: 2,
            kind,
            kdf: self.new_kdf,
            salt,
            wrapped_key,
            lockout: LockoutState::default(),
        };
        write_cfg(&self.path, &cfg)?;
        self.cfg = Some(cfg);
        Ok(VaultKey::from_bytes(key))
    }

    fn try_unwrap(cfg: &ConfigFile, secret: &str) -> Result<Option<VaultKey>> {
        let salt = B64
            .decode(&cfg.salt)
            .map_err(|_| Error::Corrupt("config"))?;
        let wrapped = B64
            .decode(&cfg.wrapped_key)
            .map_err(|_| Error::Corrupt("config"))?;
        let kek = secret::derive_kek(secret, &salt, cfg.kdf)?;
        match crypto::open(&kek, WRAP_AAD, &wrapped) {
            Ok(plain) => {
                let b: [u8; KEY_LEN] = plain
                    .as_slice()
                    .try_into()
                    .map_err(|_| Error::Corrupt("config"))?;
                Ok(Some(VaultKey::from_bytes(b)))
            }
            Err(Error::Crypto) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// A wrong guess is counted and saved before it is reported. A right guess with a clean
    /// counter writes nothing, which keeps a slow flash drive quiet.
    pub fn unlock(&mut self, secret: &str, now: i64) -> Result<VaultKey> {
        self.follow_clock(now);
        let cfg = self.cfg.as_mut().ok_or(Error::NotConfigured)?;
        if let Some(s) = cfg.lockout.remaining_secs(now) {
            return Err(Error::LockedOut {
                retry_after_secs: s,
            });
        }
        let had_failures = cfg.lockout.failed_attempts > 0;
        cfg.lockout.register_attempt(now);
        // On disk before the check, so ending the app during the check does not undo the count.
        // A lock file that cannot be written must not shut the owner out, so only a wrong secret
        // (or a count that needs clearing) reports the failure.
        let recorded = write_cfg(&self.path, cfg);
        match Self::try_unwrap(cfg, secret)? {
            Some(key) => {
                cfg.lockout.register_success();
                let cleared = write_cfg(&self.path, cfg);
                if had_failures {
                    cleared?;
                }
                Ok(key)
            }
            None => {
                recorded?;
                Err(Error::WrongSecret {
                    attempts_left: cfg.lockout.attempts_left(),
                })
            }
        }
    }

    /// For the random secret kept beside the data when there is no password. Nobody can guess 256
    /// random bits, so no attempt is counted and no delay applies: a start that was cut short must
    /// not add up to one. `None`: this secret does not open the data.
    pub fn open_with_random(&self, secret: &str) -> Result<Option<VaultKey>> {
        Self::try_unwrap(self.cfg.as_ref().ok_or(Error::NotConfigured)?, secret)
    }

    /// Re-wraps the existing vault key. The vault itself is not touched.
    pub fn change_secret(&mut self, old: &str, new: &str, now: i64) -> Result<()> {
        let kind = secret::classify(new)?; // reject a bad new secret before using up an attempt
        let key = self.unlock(old, now)?;
        let (salt, wrapped_key) = self.wrap(new, key.as_bytes())?;
        let new_kdf = self.new_kdf;
        let mut cfg = self.cfg.clone().ok_or(Error::NotConfigured)?;
        cfg.kind = kind;
        cfg.kdf = new_kdf;
        cfg.salt = salt;
        cfg.wrapped_key = wrapped_key;
        // Kept in memory only once it is on disk, so a failed save leaves the old secret working.
        write_cfg(&self.path, &cfg)?;
        self.cfg = Some(cfg);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast() -> KdfParams {
        KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        }
    }
    fn store(dir: &Path) -> Keystore {
        Keystore::open_with_kdf(dir.join("config.json"), fast()).unwrap()
    }

    #[test]
    fn setup_then_unlock_after_reopen() {
        let d = tempfile::tempdir().unwrap();
        let k1 = store(d.path()).setup("123456").unwrap();
        let mut again = store(d.path());
        assert_eq!(again.kind(), Some(SecretKind::Pin));
        let k2 = again.unlock("123456", 0).unwrap();
        assert_eq!(k1.as_bytes(), k2.as_bytes());
    }

    #[test]
    fn wrong_secret_counts_down_then_locks_out() {
        let d = tempfile::tempdir().unwrap();
        let mut ks = store(d.path());
        ks.setup("123456").unwrap();
        for left in (0..5).rev() {
            match ks.unlock("000000", 1000) {
                Err(Error::WrongSecret { attempts_left }) => assert_eq!(attempts_left, left),
                other => panic!("{other:?}"),
            }
        }
        assert!(matches!(
            ks.unlock("123456", 1000),
            Err(Error::LockedOut {
                retry_after_secs: 30
            })
        ));
        assert!(ks.unlock("123456", 1031).is_ok(), "lockout expires");
        assert_eq!(ks.failed_attempts(), 0);
        // the counter survives a restart
        let mut ks = store(d.path());
        for _ in 0..5 {
            let _ = ks.unlock("000000", 2000);
        }
        assert_eq!(store(d.path()).failed_attempts(), 5);
    }

    #[test]
    fn clean_unlock_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let mut ks = store(d.path());
        ks.setup("123456").unwrap();
        let p = d.path().join("config.json");
        let before = fs::read(&p).unwrap();
        ks.unlock("123456", 0).unwrap();
        assert_eq!(fs::read(&p).unwrap(), before);
    }

    #[test]
    fn change_secret_keeps_vault_key() {
        let d = tempfile::tempdir().unwrap();
        let mut ks = store(d.path());
        let k1 = ks.setup("123456").unwrap();
        assert!(ks.change_secret("123456", "short", 0).is_err());
        ks.change_secret("123456", "a long passphrase here", 0)
            .unwrap();
        let mut ks = store(d.path());
        assert_eq!(ks.kind(), Some(SecretKind::Passphrase));
        assert!(ks.unlock("123456", 0).is_err());
        let k2 = ks.unlock("a long passphrase here", 0).unwrap();
        assert_eq!(k1.as_bytes(), k2.as_bytes());
    }

    #[test]
    fn setup_twice_and_unlock_before_setup() {
        let d = tempfile::tempdir().unwrap();
        let mut ks = store(d.path());
        assert!(matches!(ks.unlock("123456", 0), Err(Error::NotConfigured)));
        ks.setup("123456").unwrap();
        assert!(matches!(ks.setup("654321"), Err(Error::AlreadyConfigured)));
    }

    #[test]
    fn damaged_config_is_reported_not_overwritten() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("config.json"), b"{ nope").unwrap();
        assert!(matches!(
            Keystore::open_with_kdf(d.path().join("config.json"), fast()),
            Err(Error::Corrupt("config"))
        ));
    }

    #[test]
    fn an_attempt_is_on_disk_before_the_secret_is_checked() {
        let d = tempfile::tempdir().unwrap();
        store(d.path()).setup("123456").unwrap();
        // A salt that cannot be decoded stops the check itself, as killing the app mid-check would.
        let path = d.path().join("config.json");
        let mut cfg: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        cfg["salt"] = "!!".into();
        fs::write(&path, serde_json::to_vec(&cfg).unwrap()).unwrap();
        assert!(store(d.path()).unlock("000000", 0).is_err());
        assert_eq!(store(d.path()).failed_attempts(), 1);
    }

    #[test]
    fn a_change_that_cannot_be_saved_keeps_the_old_secret() {
        let d = tempfile::tempdir().unwrap();
        let mut ks = store(d.path());
        ks.setup("123456").unwrap();
        // A folder where the temporary file goes makes every write fail.
        fs::create_dir(d.path().join("config.json.tmp")).unwrap();
        assert!(ks.change_secret("123456", "654321", 0).is_err());
        assert!(ks.unlock("123456", 0).is_ok(), "the old one still works");
        assert!(ks.unlock("654321", 0).is_err(), "the new one never applied");
    }
}
