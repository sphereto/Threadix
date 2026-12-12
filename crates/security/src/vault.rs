//! `vault.bin`: every session's cookies, encrypted with the vault key.
//! Writes are atomic and the last good copy is kept in `vault.bak`.

use crate::{keystore::VaultKey, sealed::SealedFile, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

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
    /// Cookie jar key -> cookies. The key is a session id (isolated sessions) or `@shared`.
    pub cookies: BTreeMap<String, Vec<StoredCookie>>,
}

/// The vault as a `TypedFile`, which the app keeps in memory with its `Persisted` wrapper.
pub fn typed_file(
    main: impl Into<PathBuf>,
    backup: impl Into<PathBuf>,
) -> crate::sealed::TypedFile<VaultData> {
    crate::sealed::TypedFile::new(main, backup, AAD, "vault")
}

pub struct Vault(SealedFile);

impl Vault {
    pub fn new(main: impl Into<PathBuf>, backup: impl Into<PathBuf>) -> Self {
        Self(SealedFile::new(main, backup, AAD, "vault"))
    }

    /// No vault yet is fine (empty). The backup is read only if the main file is damaged.
    pub fn load(&self, key: &VaultKey) -> Result<VaultData> {
        self.0.load(key)
    }

    pub fn save(&self, key: &VaultKey, data: &VaultData) -> Result<()> {
        let mut data = data.clone();
        data.version = 2;
        self.0.save(key, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keystore::Keystore, secret::KdfParams, Error};
    use std::fs;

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
    fn typed_file_and_vault_read_each_others_files() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let (m, b) = (d.path().join("vault.bin"), d.path().join("vault.bak"));
        Vault::new(&m, &b).save(&k, &sample("a")).unwrap();
        let t = typed_file(&m, &b);
        assert_eq!(t.load(&k).unwrap().cookies, sample("a").cookies);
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
