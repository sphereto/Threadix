//! An encrypted JSON file with a backup copy. The vault (cookies) and the history both use it, so
//! atomic writes and damaged-file recovery are written, and tested, once.

use crate::{crypto, keystore::VaultKey, Error, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{fs, path::PathBuf};
use threadix_storage::fsutil::atomic_write;

pub struct SealedFile {
    main: PathBuf,
    backup: PathBuf,
    /// Binds the ciphertext to its purpose, so one file can't be swapped in as another.
    aad: &'static [u8],
    /// Used in the "damaged" error, e.g. "vault".
    what: &'static str,
}

impl SealedFile {
    pub fn new(
        main: impl Into<PathBuf>,
        backup: impl Into<PathBuf>,
        aad: &'static [u8],
        what: &'static str,
    ) -> Self {
        Self {
            main: main.into(),
            backup: backup.into(),
            aad,
            what,
        }
    }

    fn read_one<T: DeserializeOwned>(&self, path: &PathBuf, key: &VaultKey) -> Result<Option<T>> {
        let blob = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let plain =
            crypto::open(key.as_bytes(), self.aad, &blob).map_err(|_| Error::Corrupt(self.what))?;
        Ok(Some(
            serde_json::from_slice(&plain).map_err(|_| Error::Corrupt(self.what))?,
        ))
    }

    /// No file yet is fine (the default value). The backup is read only if the main file is damaged.
    pub fn load<T: DeserializeOwned + Default>(&self, key: &VaultKey) -> Result<T> {
        match self.read_one::<T>(&self.main, key) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Ok(T::default()),
            Err(Error::Corrupt(_)) => self
                .read_one::<T>(&self.backup, key)?
                .ok_or(Error::Corrupt(self.what)),
            Err(e) => Err(e),
        }
    }

    pub fn save<T: Serialize + DeserializeOwned>(&self, key: &VaultKey, data: &T) -> Result<()> {
        // Only a main file that still opens becomes the backup; never overwrite a good backup with junk.
        if matches!(
            self.read_one::<serde_json::Value>(&self.main, key),
            Ok(Some(_))
        ) {
            let _ = fs::copy(&self.main, &self.backup);
        }
        let blob = crypto::seal(key.as_bytes(), self.aad, &serde_json::to_vec(data)?)?;
        Ok(atomic_write(&self.main, &blob)?)
    }

    /// Removes the file and its backup (for "clear history").
    pub fn delete(&self) {
        let _ = fs::remove_file(&self.main);
        let _ = fs::remove_file(&self.backup);
    }
}

/// A `SealedFile` for one specific kind of data, so callers deal in values, not bytes.
pub struct TypedFile<T> {
    file: SealedFile,
    _kind: std::marker::PhantomData<fn() -> T>,
}

impl<T: Serialize + DeserializeOwned + Default> TypedFile<T> {
    pub fn new(
        main: impl Into<PathBuf>,
        backup: impl Into<PathBuf>,
        aad: &'static [u8],
        what: &'static str,
    ) -> Self {
        Self {
            file: SealedFile::new(main, backup, aad, what),
            _kind: std::marker::PhantomData,
        }
    }
    pub fn load(&self, key: &VaultKey) -> Result<T> {
        self.file.load(key)
    }
    pub fn save(&self, key: &VaultKey, data: &T) -> Result<()> {
        self.file.save(key, data)
    }
    pub fn delete(&self) {
        self.file.delete();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keystore::Keystore, secret::KdfParams};
    use serde::Deserialize;

    #[derive(Serialize, Deserialize, Default, PartialEq, Debug)]
    struct Thing {
        n: u32,
    }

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

    #[test]
    fn typed_files_round_trip_and_keep_purposes_apart() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let a = TypedFile::<Thing>::new(
            d.path().join("a.bin"),
            d.path().join("a.bak"),
            b"purpose/a",
            "thing",
        );
        assert_eq!(a.load(&k).unwrap(), Thing::default());
        a.save(&k, &Thing { n: 7 }).unwrap();
        assert_eq!(a.load(&k).unwrap().n, 7);
        // the same bytes opened as a different purpose must not decrypt
        let b = TypedFile::<Thing>::new(
            d.path().join("a.bin"),
            d.path().join("none.bak"),
            b"purpose/b",
            "other",
        );
        assert!(matches!(b.load(&k), Err(Error::Corrupt("other"))));
    }
}
