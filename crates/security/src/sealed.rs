//! An encrypted JSON file with a backup copy. The vault (cookies) and the history both use it, so
//! atomic writes and damaged-file recovery are written, and tested, once.

use crate::{crypto, keystore::VaultKey, Error, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{fs, path::PathBuf};
use threadix_storage::fsutil::atomic_write;

/// Where a loaded value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// No file yet: this is the default value.
    Fresh,
    Main,
    /// The main file was damaged or missing; the last good copy was used.
    Backup,
}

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

    /// No file yet is fine (the default value). The backup is read if the main file is damaged or
    /// has gone missing while a backup exists.
    pub fn load<T: DeserializeOwned + Default>(&self, key: &VaultKey) -> Result<T> {
        self.load_with_source(key).map(|(value, _)| value)
    }

    /// Like `load`, and says where the value came from, so the caller can tell a recovery from a
    /// normal read (and from a first run).
    pub fn load_with_source<T: DeserializeOwned + Default>(
        &self,
        key: &VaultKey,
    ) -> Result<(T, Source)> {
        let from_backup = |this: &Self| match this.read_one::<T>(&this.backup, key)? {
            Some(v) => Ok((v, Source::Backup)),
            None => Err(Error::Corrupt(this.what)),
        };
        match self.read_one::<T>(&self.main, key) {
            Ok(Some(v)) => Ok((v, Source::Main)),
            Ok(None) => match self.read_one::<T>(&self.backup, key) {
                Ok(Some(v)) => Ok((v, Source::Backup)),
                Ok(None) => Ok((T::default(), Source::Fresh)),
                Err(e) => Err(e),
            },
            Err(Error::Corrupt(_)) => from_backup(self),
            Err(e) => Err(e),
        }
    }

    /// For a file that cannot be read at all (main and backup both damaged): moves both to
    /// `<name>.damaged` so a later save does not overwrite them. They stay encrypted. Returns
    /// true if anything was moved.
    pub fn set_aside(&self) -> bool {
        let mut moved = false;
        for path in [&self.main, &self.backup] {
            if !path.exists() {
                continue;
            }
            // The first free name, so an earlier damaged copy is never replaced.
            let free = (0..100)
                .map(|n| {
                    let mut to = path.as_os_str().to_owned();
                    to.push(".damaged");
                    if n > 0 {
                        to.push(format!(".{n}"));
                    }
                    PathBuf::from(to)
                })
                .find(|to| !to.exists());
            if let Some(to) = free {
                moved |= fs::rename(path, &to).is_ok();
            }
        }
        moved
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
    pub fn load_with_source(&self, key: &VaultKey) -> Result<(T, Source)> {
        self.file.load_with_source(key)
    }
    pub fn set_aside(&self) -> bool {
        self.file.set_aside()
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

    #[test]
    fn a_missing_main_file_is_recovered_from_the_backup() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let f = TypedFile::<Thing>::new(
            d.path().join("a.bin"),
            d.path().join("a.bak"),
            b"p",
            "thing",
        );
        f.save(&k, &Thing { n: 1 }).unwrap();
        f.save(&k, &Thing { n: 2 }).unwrap(); // main = 2, backup = 1
        fs::remove_file(d.path().join("a.bin")).unwrap();
        let (v, src) = f.load_with_source(&k).unwrap();
        assert_eq!((v.n, src), (1, Source::Backup));
    }

    #[test]
    fn source_tells_fresh_main_and_backup_apart() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let f = TypedFile::<Thing>::new(
            d.path().join("a.bin"),
            d.path().join("a.bak"),
            b"p",
            "thing",
        );
        assert_eq!(f.load_with_source(&k).unwrap().1, Source::Fresh);
        f.save(&k, &Thing { n: 5 }).unwrap();
        assert_eq!(f.load_with_source(&k).unwrap().1, Source::Main);
        f.save(&k, &Thing { n: 6 }).unwrap();
        fs::write(
            d.path().join("a.bin"),
            b"garbage garbage garbage garbage garbage",
        )
        .unwrap();
        let (v, src) = f.load_with_source(&k).unwrap();
        assert_eq!((v.n, src), (5, Source::Backup));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_set_aside_not_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let k = key(d.path());
        let f = TypedFile::<Thing>::new(
            d.path().join("a.bin"),
            d.path().join("a.bak"),
            b"p",
            "thing",
        );
        let junk = b"garbage garbage garbage garbage garbage";
        fs::write(d.path().join("a.bin"), junk).unwrap();
        fs::write(d.path().join("a.bak"), junk).unwrap();
        assert!(matches!(f.load(&k), Err(Error::Corrupt("thing"))));
        assert!(f.set_aside());
        assert_eq!(fs::read(d.path().join("a.bin.damaged")).unwrap(), junk);
        assert!(!d.path().join("a.bin").exists());
        assert_eq!(f.load_with_source(&k).unwrap().1, Source::Fresh);
        f.save(&k, &Thing { n: 9 }).unwrap();
        assert_eq!(
            fs::read(d.path().join("a.bin.damaged")).unwrap(),
            junk,
            "still there"
        );
        assert!(!f.set_aside() || d.path().join("a.bin.damaged").exists());
    }

    #[test]
    fn a_second_damaged_file_does_not_replace_the_first() {
        let d = tempfile::tempdir().unwrap();
        let file = SealedFile::new(d.path().join("a.bin"), d.path().join("a.bak"), b"p/a", "a");
        for text in ["first", "second"] {
            fs::write(d.path().join("a.bin"), text).unwrap();
            assert!(file.set_aside());
        }
        let kept = |name: &str| fs::read_to_string(d.path().join(name)).unwrap();
        assert_eq!(kept("a.bin.damaged"), "first");
        assert_eq!(kept("a.bin.damaged.1"), "second");
    }
}
