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
