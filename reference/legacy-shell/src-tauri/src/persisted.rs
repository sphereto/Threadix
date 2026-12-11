//! Encrypted data that is kept in memory while unlocked and saved when it changes.
//! The workspace, the interface state and the history all follow the same rules, so the
//! "changed, so save later" bookkeeping lives here once.

use serde::{de::DeserializeOwned, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, MutexGuard,
};
use threadix_security::{keystore::VaultKey, sealed::TypedFile, Result};

pub struct Persisted<T> {
    data: Mutex<T>,
    dirty: AtomicBool,
    file: TypedFile<T>,
    what: &'static str,
}

impl<T: Serialize + DeserializeOwned + Default + Clone + PartialEq> Persisted<T> {
    pub fn new(file: TypedFile<T>, what: &'static str) -> Self {
        Self {
            data: Mutex::new(T::default()),
            dirty: AtomicBool::new(false),
            file,
            what,
        }
    }

    fn data(&self) -> MutexGuard<'_, T> {
        // A panic elsewhere must not turn into a permanent lock-out.
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads the file. If it is unreadable we start empty and say so in the log.
    pub fn load(&self, key: &VaultKey) {
        let loaded = self.file.load(key).unwrap_or_else(|e| {
            log::warn!("{} could not be read ({e}); starting empty", self.what);
            T::default()
        });
        *self.data() = loaded;
        self.dirty.store(false, Ordering::SeqCst);
    }

    /// Forgets the in-memory copy (on lock). The file stays.
    pub fn forget(&self) {
        *self.data() = T::default();
        self.dirty.store(false, Ordering::SeqCst);
    }

    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.data())
    }

    /// Runs `f` on the data. It is marked for saving only if `f` really changed something.
    pub fn edit<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let mut guard = self.data();
        let before = guard.clone();
        let out = f(&mut guard);
        if *guard != before {
            self.dirty.store(true, Ordering::SeqCst);
        }
        out
    }

    pub fn dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst)
    }

    /// Saves if there is something new to save.
    pub fn save(&self, key: &VaultKey) -> Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        let snapshot = self.data().clone();
        self.file.save(key, &snapshot)?;
        self.dirty.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Deletes the file and the in-memory copy (for "clear everything").
    pub fn wipe(&self) {
        self.forget();
        self.file.delete();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use threadix_security::{keystore::Keystore, secret::KdfParams};

    #[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
    struct Doc {
        items: Vec<u32>,
    }

    fn setup() -> (tempfile::TempDir, VaultKey, Persisted<Doc>) {
        let d = tempfile::tempdir().unwrap();
        let fast = KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        };
        let key = Keystore::open_with_kdf(d.path().join("c.json"), fast)
            .unwrap()
            .setup("123456")
            .unwrap();
        let file = TypedFile::new(
            d.path().join("d.bin"),
            d.path().join("d.bak"),
            b"test/doc",
            "doc",
        );
        (d, key, Persisted::new(file, "doc"))
    }

    #[test]
    fn only_real_changes_need_saving() {
        let (_d, _k, p) = setup();
        p.edit(|d| d.items.clear());
        assert!(!p.dirty(), "no change, nothing to save");
        p.edit(|d| d.items.push(1));
        assert!(p.dirty());
    }

    #[test]
    fn save_load_and_forget() {
        let (_d, key, p) = setup();
        p.edit(|d| d.items = vec![1, 2, 3]);
        p.save(&key).unwrap();
        assert!(!p.dirty());
        p.forget();
        assert!(p.read(|d| d.items.is_empty()), "locked: nothing in memory");
        p.load(&key);
        assert_eq!(p.read(|d| d.items.clone()), vec![1, 2, 3]);
        assert!(!p.dirty());
    }

    #[test]
    fn a_damaged_file_loads_as_empty_instead_of_failing() {
        let (d, key, p) = setup();
        std::fs::write(
            d.path().join("d.bin"),
            b"garbage garbage garbage garbage garbage garbage",
        )
        .unwrap();
        p.load(&key);
        assert!(p.read(|d| d.items.is_empty()));
    }

    #[test]
    fn wipe_removes_the_file_too() {
        let (d, key, p) = setup();
        p.edit(|d| d.items.push(9));
        p.save(&key).unwrap();
        p.wipe();
        assert!(!d.path().join("d.bin").exists());
        assert!(p.read(|d| d.items.is_empty()));
    }
}
