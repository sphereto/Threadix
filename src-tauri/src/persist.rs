//! An encrypted document that lives in memory only while the app is unlocked.
//!
//! * It loads itself the first time it is used after an unlock (nobody has to remember to call it).
//! * `edit` marks it changed and `save` writes it, encrypted, with an atomic write and a backup copy.
//! * `flush_and_forget` runs when the app locks: it saves what is unsaved and empties memory.
//! * A file that cannot be read is never overwritten: a damaged pair is moved aside as
//!   `<name>.damaged`, and a file that fails for another reason (say, access denied) blocks saving.
//!
//! `loaded` is held across every `read` and `edit`, so a lock cannot empty the document halfway
//! through one. `saving` lets one write happen at a time, so an older copy never replaces a newer
//! one. The order is always: `loaded`, `saving`, then the vault key (inside `KeySource::with_key`),
//! then `data`/`notes`; nothing waits for `loaded` or `saving` while holding the key. Closures
//! passed to `read` and `edit` must not call back into the same document.

use serde::{de::DeserializeOwned, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, MutexGuard,
};
use tauri::Manager;
use threadix_security::{
    keystore::VaultKey,
    sealed::{Source, TypedFile},
    Error,
};

use crate::security::Security;

/// Where the vault key comes from. The app uses the `Security` state; tests use a fake.
pub trait KeySource: Send + Sync {
    /// Runs `f` with the key. Returns false (and does not run `f`) while locked.
    fn with_key(&self, f: &mut dyn FnMut(&VaultKey)) -> bool;
    /// True from a successful unlock until the lock starts. Cheap, never waits.
    fn unlocked(&self) -> bool;
}

impl KeySource for tauri::AppHandle {
    fn with_key(&self, f: &mut dyn FnMut(&VaultKey)) -> bool {
        self.try_state::<Security>()
            .is_some_and(|s| s.with_key(|k| f(k)).is_some())
    }
    fn unlocked(&self) -> bool {
        self.try_state::<Security>()
            .is_some_and(|s| s.is_unlocked())
    }
}

pub fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not turn into a permanent lock-out.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What an import of old plain files found. `cleanup` runs only after the encrypted copy is saved.
#[derive(Default)]
pub struct Imported {
    pub changed: bool,
    pub cleanup: Option<Box<dyn FnOnce() + Send>>,
    pub notes: Vec<String>,
}

/// Runs once per load, after the encrypted file was read. Gets the file's `Source` so it can tell
/// a first run (where old plain files are imported) from a normal one.
pub type AfterLoad<T> = Box<dyn Fn(&mut T, Source, &VaultKey) -> Imported + Send + Sync>;

/// Told `false` when a save fails and `true` when saving works again (only on a change).
pub type Status = Arc<dyn Fn(bool) + Send + Sync>;

pub struct Persisted<T> {
    data: Mutex<T>,
    loaded: Mutex<bool>,
    saving: Mutex<()>,
    dirty: AtomicBool,
    /// The file exists but could not be read for a reason other than damage: do not overwrite it.
    blocked: AtomicBool,
    file: TypedFile<T>,
    keys: Arc<dyn KeySource>,
    after_load: Option<AfterLoad<T>>,
    notes: Mutex<Vec<String>>,
    status: Option<Status>,
    last_ok: AtomicBool,
    what: &'static str,
}

impl<T: Serialize + DeserializeOwned + Default + Clone + PartialEq> Persisted<T> {
    pub fn new(file: TypedFile<T>, what: &'static str, keys: Arc<dyn KeySource>) -> Self {
        Self {
            data: Mutex::new(T::default()),
            loaded: Mutex::new(false),
            saving: Mutex::new(()),
            dirty: AtomicBool::new(false),
            blocked: AtomicBool::new(false),
            file,
            keys,
            after_load: None,
            notes: Mutex::new(Vec::new()),
            status: None,
            last_ok: AtomicBool::new(true),
            what,
        }
    }

    pub fn with_status(mut self, status: Option<Status>) -> Self {
        self.status = status;
        self
    }

    fn report(&self, ok: bool) {
        if self.last_ok.swap(ok, Ordering::SeqCst) != ok {
            if let Some(f) = &self.status {
                f(ok);
            }
        }
    }

    pub fn after_load(mut self, f: AfterLoad<T>) -> Self {
        self.after_load = Some(f);
        self
    }

    fn note(&self, text: String) {
        guard(&self.notes).push(text);
    }

    /// Things the person should be told (a recovery, a file set aside, a failed save).
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut *guard(&self.notes))
    }

    /// Loads on first use after an unlock. `None` while locked; otherwise the document stays
    /// loaded for as long as the returned guard is held.
    fn ensure(&self) -> Option<MutexGuard<'_, bool>> {
        let mut loaded = guard(&self.loaded);
        if !*loaded {
            if !self.keys.unlocked() {
                return None;
            }
            *loaded = self.keys.with_key(&mut |key| self.load_with(key));
        }
        (*loaded).then_some(loaded)
    }

    fn load_with(&self, key: &VaultKey) {
        let (mut value, source) = match self.file.load_with_source(key) {
            Ok(v) => v,
            Err(Error::Corrupt(_)) => {
                if self.file.set_aside() {
                    self.note(format!(
                        "Your saved {} could not be read, so a new one was started. The old file was kept as .damaged.",
                        self.what
                    ));
                } else {
                    // still in its place: saving would write over the only copy
                    self.blocked.store(true, Ordering::SeqCst);
                    self.note(format!(
                        "Your saved {} could not be read or moved out of the way, so nothing is saved over it.",
                        self.what
                    ));
                }
                (T::default(), Source::Fresh)
            }
            Err(e) => {
                self.blocked.store(true, Ordering::SeqCst);
                self.note(format!(
                    "Your saved {} could not be opened ({e}).",
                    self.what
                ));
                (T::default(), Source::Main)
            }
        };
        if source == Source::Backup {
            self.note(format!(
                "Your saved {} was damaged; the last good copy was used.",
                self.what
            ));
        }
        let mut imported = self
            .after_load
            .as_ref()
            .map(|f| f(&mut value, source, key))
            .unwrap_or_default();
        for n in std::mem::take(&mut imported.notes) {
            self.note(n);
        }
        let mut dirty = imported.changed;
        if dirty && !self.blocked.load(Ordering::SeqCst) {
            match self.file.save(key, &value) {
                Ok(()) => {
                    dirty = false;
                    if let Some(cleanup) = imported.cleanup.take() {
                        cleanup();
                    }
                }
                Err(e) => self.note(format!(
                    "Your {} could not be saved ({e}); the old plain file was kept.",
                    self.what
                )),
            }
        } else if !imported.changed {
            // Nothing was imported, but the old plain file may still need to go (already imported).
            if let Some(cleanup) = imported.cleanup.take() {
                cleanup();
            }
        }
        *guard(&self.data) = value;
        self.dirty.store(dirty, Ordering::SeqCst);
    }

    /// `None` while locked.
    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        let _loaded = self.ensure()?;
        let data = guard(&self.data);
        Some(f(&data))
    }

    /// Runs `f` on the data; it is marked for saving only if `f` really changed something.
    /// `None` while locked.
    pub fn edit<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let _loaded = self.ensure()?;
        let mut data = guard(&self.data);
        let before = data.clone();
        let out = f(&mut data);
        if *data != before {
            self.dirty.store(true, Ordering::SeqCst);
        }
        Some(out)
    }

    pub fn dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst)
    }

    /// The last save failed and what it was saving is still waiting.
    pub fn failing(&self) -> bool {
        self.dirty() && !self.last_ok.load(Ordering::SeqCst)
    }

    /// Writes the data if there is something new to write.
    pub fn save(&self) -> Result<(), String> {
        let writing = guard(&self.saving);
        if !self.dirty() {
            return Ok(());
        }
        if self.blocked.load(Ordering::SeqCst) {
            return Err(format!(
                "{} could not be read, so it is not overwritten",
                self.what
            ));
        }
        // Cleared while the data is locked: a change made from here on marks it dirty again.
        let snapshot = {
            let data = guard(&self.data);
            self.dirty.store(false, Ordering::SeqCst);
            data.clone()
        };
        let mut result = Err("locked".to_string());
        let had_key = self.keys.with_key(&mut |key| {
            result = self.file.save(key, &snapshot).map_err(|e| e.to_string());
        });
        if !had_key || result.is_err() {
            self.dirty.store(true, Ordering::SeqCst);
        }
        drop(writing);
        match (had_key, result) {
            (true, Ok(())) => {
                self.report(true);
                Ok(())
            }
            (true, Err(e)) => {
                self.note(format!("Your {} could not be saved ({e}).", self.what));
                self.report(false);
                Err(e)
            }
            (false, Err(e)) => Err(e),
            (false, Ok(())) => Err("locked".into()),
        }
    }

    /// For the lock: saves what is unsaved, then empties memory. Runs while the key is still held.
    /// Memory is emptied even if the save failed (a locked app holds no data), so this says whether
    /// changes were lost that way, and leaves a note.
    pub fn flush_and_forget(&self) -> bool {
        let mut loaded = guard(&self.loaded);
        if !*loaded {
            return false;
        }
        let lost = self.save().is_err() && self.dirty();
        if lost {
            self.note(format!(
                "Changes to your {} could not be saved before locking, so they were lost.",
                self.what
            ));
        }
        *guard(&self.data) = T::default();
        self.dirty.store(false, Ordering::SeqCst);
        self.blocked.store(false, Ordering::SeqCst);
        *loaded = false;
        lost
    }

    /// "Forget everything": deletes the files and empties memory.
    pub fn delete_files(&self) {
        let _loaded = guard(&self.loaded);
        let _writing = guard(&self.saving);
        self.file.delete();
        *guard(&self.data) = T::default();
        self.dirty.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
#[path = "persist_tests.rs"]
pub(crate) mod persist_tests;
