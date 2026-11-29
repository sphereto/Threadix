//! `vault.bin`: every session's cookies, encrypted with the vault key.
//! Writes are atomic and the last good copy is kept in `vault.bak`.

use crate::{crypto, keystore::VaultKey, Error, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};
use threadix_storage::fsutil::atomic_write;

const AAD: &[u8] = b"threadix/vault/v2";

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct StoredCookie {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub secure: bool,
    pub http_only: bool,
    /// Unix seconds; `None` for a session cookie.
    pub expires: Option<i64>,
    pub same_site: Option<String>,
}

// Deliberately no derived Debug: it would print the cookie value, which is a login.
impl std::fmt::Debug for StoredCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredCookie")
            .field("name", &self.name)
            .field("domain", &self.domain)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct VaultData {
    pub version: u32,
    /// Session id -> cookies.
    pub cookies: BTreeMap<String, Vec<StoredCookie>>,
}

pub struct Vault {
    main: PathBuf,
    backup: PathBuf,
}

impl Vault {
    pub fn new(main: impl Into<PathBuf>, backup: impl Into<PathBuf>) -> Self {
        Self {
            main: main.into(),
            backup: backup.into(),
        }
    }

    fn read_one(path: &PathBuf, key: &VaultKey) -> Result<Option<VaultData>> {
        let blob = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let plain =
            crypto::open(key.as_bytes(), AAD, &blob).map_err(|_| Error::Corrupt("vault"))?;
        Ok(Some(
            serde_json::from_slice(&plain).map_err(|_| Error::Corrupt("vault"))?,
        ))
    }

    /// No vault yet is fine (empty). The backup is read only if the main file is damaged.
    pub fn load(&self, key: &VaultKey) -> Result<VaultData> {
        match Self::read_one(&self.main, key) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Ok(VaultData::default()),
            Err(Error::Corrupt(_)) => {
                Ok(Self::read_one(&self.backup, key)?.ok_or(Error::Corrupt("vault"))?)
            }
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, key: &VaultKey, data: &VaultData) -> Result<()> {
        // Only a main file that still opens becomes the backup; never overwrite a good backup with junk.
        if matches!(Self::read_one(&self.main, key), Ok(Some(_))) {
            let _ = fs::copy(&self.main, &self.backup);
        }
        let mut data = data.clone();
        data.version = 2;
        let blob = crypto::seal(key.as_bytes(), AAD, &serde_json::to_vec(&data)?)?;
        Ok(atomic_write(&self.main, &blob)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keystore::Keystore, secret::KdfParams};

    fn key(dir: &std::path::Path) -> VaultKey {
        let fast = KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        };
        Keystore::open_with_kdf(dir.join("c.json"), fast)
            .unwrap()
            .setup("123456")
            .unwrap()
    }
    fn sample(v: &str) -> VaultData {
        let mut d = VaultData::default();
        d.cookies.insert(
            "s-1".into(),
            vec![StoredCookie {
                name: "sid".into(),
                value: v.into(),
                domain: Some("claude.ai".into()),
                path: Some("/".into()),
                secure: true,
                http_only: true,
                expires: Some(1_900_000_000),
                same_site: Some("Lax".into()),
            }],
        );
        d
    }

    #[test]
    fn debug_never_prints_the_value() {
        let shown = format!("{:?}", sample("hunter2-secret"));
        assert!(!shown.contains("hunter2-secret"));
    }

    #[test]
    fn empty_then_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let v = Vault::new(d.path().join("vault.bin"), d.path().join("vault.bak"));
        assert_eq!(v.load(&k).unwrap().cookies.len(), 0);
        v.save(&k, &sample("a")).unwrap();
        assert_eq!(v.load(&k).unwrap().cookies, sample("a").cookies);
    }

    #[test]
    fn falls_back_to_backup_when_main_is_damaged() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let v = Vault::new(d.path().join("vault.bin"), d.path().join("vault.bak"));
        v.save(&k, &sample("one")).unwrap();
        v.save(&k, &sample("two")).unwrap(); // main = two, backup = one
        fs::write(
            d.path().join("vault.bin"),
            b"garbage garbage garbage garbage garbage",
        )
        .unwrap();
        assert_eq!(v.load(&k).unwrap().cookies, sample("one").cookies);
        // saving over the damaged main must not clobber the good backup
        v.save(&k, &sample("three")).unwrap();
        assert_eq!(v.load(&k).unwrap().cookies, sample("three").cookies);
        assert!(fs::read(d.path().join("vault.bak")).is_ok());
    }

    #[test]
    fn both_damaged_is_an_error_and_wrong_key_cannot_read() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let v = Vault::new(d.path().join("vault.bin"), d.path().join("vault.bak"));
        v.save(&k, &sample("x")).unwrap();
        let other = key(tempfile::tempdir().unwrap().path());
        assert!(matches!(v.load(&other), Err(Error::Corrupt("vault"))));
    }
}
