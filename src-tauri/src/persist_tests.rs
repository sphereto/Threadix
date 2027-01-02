use super::*;
use serde::Deserialize;
use std::{fs, path::Path};
use threadix_security::{keystore::Keystore, secret::KdfParams};

/// A key that can be locked and unlocked like the real one, without Tauri.
pub(crate) struct TestKeys {
    key: VaultKey,
    open: AtomicBool,
}

impl TestKeys {
    /// Starts unlocked. `dir` only holds the throw-away key file.
    pub(crate) fn new(dir: &Path) -> Arc<Self> {
        let fast = KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        };
        let key = Keystore::open_with_kdf(dir.join("test-config.json"), fast)
            .unwrap()
            .setup("123456")
            .unwrap();
        Arc::new(Self {
            key,
            open: AtomicBool::new(true),
        })
    }
    pub(crate) fn set_open(&self, open: bool) {
        self.open.store(open, Ordering::SeqCst);
    }
}

impl KeySource for TestKeys {
    fn with_key(&self, f: &mut dyn FnMut(&VaultKey)) -> bool {
        let open = self.open.load(Ordering::SeqCst);
        if open {
            f(&self.key);
        }
        open
    }
    fn unlocked(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
struct Doc {
    items: Vec<u32>,
}

fn doc(dir: &Path, keys: &Arc<TestKeys>) -> Persisted<Doc> {
    Persisted::new(
        TypedFile::new(dir.join("d.bin"), dir.join("d.bak"), b"test/doc", "doc"),
        "doc",
        keys.clone(),
    )
}

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn nothing_is_readable_or_writable_while_locked() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    keys.set_open(false);
    assert!(p.read(|d| d.items.len()).is_none());
    assert!(p.edit(|d| d.items.push(1)).is_none());
    assert!(!d.path().join("d.bin").exists());
}

#[test]
fn only_real_changes_are_saved() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items.clear());
    assert!(!p.dirty(), "no change, nothing to save");
    p.edit(|d| d.items.push(1));
    assert!(p.dirty());
    p.save().unwrap();
    assert!(!p.dirty());
    assert!(d.path().join("d.bin").exists());
}

#[test]
fn lock_saves_then_forgets_and_unlock_loads_again() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items = vec![1, 2, 3]); // not saved yet
    p.flush_and_forget();
    keys.set_open(false);
    assert!(
        p.read(|d| d.items.clone()).is_none(),
        "locked: nothing in memory"
    );
    keys.set_open(true);
    assert_eq!(p.read(|d| d.items.clone()), Some(vec![1, 2, 3]));
}

/// A document in a folder of its own, which can then be pulled out from under it like a drive.
fn doc_on_a_drive(d: &Path, keys: &Arc<TestKeys>) -> Persisted<Doc> {
    let drive = d.join("drive");
    fs::create_dir(&drive).unwrap();
    Persisted::new(
        TypedFile::<Doc>::new(drive.join("d.bin"), drive.join("d.bak"), b"t", "doc"),
        "doc",
        keys.clone(),
    )
}

fn pull_out(d: &Path) {
    fs::remove_dir_all(d.join("drive")).unwrap();
    fs::write(d.join("drive"), "in the way").unwrap(); // nothing can be written there now
}

fn plug_in(d: &Path) {
    fs::remove_file(d.join("drive")).unwrap();
    fs::create_dir(d.join("drive")).unwrap();
}

#[test]
fn locking_with_a_failed_save_says_the_changes_were_lost_and_leaves_a_note() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc_on_a_drive(d.path(), &keys);
    p.edit(|d| d.items.push(1));
    assert!(p.save().is_ok());
    pull_out(d.path());
    p.edit(|d| d.items.push(7));
    assert!(p.save().is_err());
    assert!(p.failing(), "the failed save is waiting");
    assert!(p.flush_and_forget(), "the change is lost");
    assert!(!p.failing() && !p.dirty(), "nothing is held after the lock");
    assert!(p
        .take_notes()
        .iter()
        .any(|n| n.contains("could not be saved before locking")));
}

#[test]
fn locking_with_everything_saved_loses_nothing() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items.push(1));
    assert!(!p.failing());
    assert!(!p.flush_and_forget());
    assert!(p.take_notes().is_empty());
}

#[test]
fn a_disk_that_comes_back_saves_the_waiting_changes_and_stops_failing() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc_on_a_drive(d.path(), &keys);
    p.edit(|d| d.items.push(1));
    assert!(p.save().is_ok());
    pull_out(d.path());
    p.edit(|d| d.items.push(2));
    assert!(p.save().is_err());
    assert!(p.failing());
    plug_in(d.path());
    assert!(p.save().is_ok());
    assert!(!p.failing());
    assert!(!p.flush_and_forget(), "saved in time: nothing lost");
}

#[test]
fn the_file_is_ciphertext() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items = vec![424_242_424]);
    p.save().unwrap();
    let raw = fs::read(d.path().join("d.bin")).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("424242424"));
}

#[test]
fn a_damaged_main_file_recovers_from_the_backup_and_says_so() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items = vec![1]);
    p.save().unwrap();
    p.edit(|d| d.items = vec![2]);
    p.save().unwrap(); // main = 2, backup = 1
    p.flush_and_forget();
    fs::write(
        d.path().join("d.bin"),
        b"garbage garbage garbage garbage garbage",
    )
    .unwrap();
    assert_eq!(p.read(|d| d.items.clone()), Some(vec![1]));
    let notes = p.take_notes();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("last good copy"));
    assert!(p.take_notes().is_empty(), "told once");
}

#[test]
fn when_both_copies_are_damaged_they_are_kept_aside_not_overwritten() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let junk = b"garbage garbage garbage garbage garbage";
    fs::write(d.path().join("d.bin"), junk).unwrap();
    fs::write(d.path().join("d.bak"), junk).unwrap();
    let p = doc(d.path(), &keys);
    assert_eq!(p.read(|d| d.items.len()), Some(0), "starts empty");
    assert!(p.take_notes()[0].contains(".damaged"));
    p.edit(|d| d.items.push(7));
    p.save().unwrap();
    assert_eq!(fs::read(d.path().join("d.bin.damaged")).unwrap(), junk);
    assert_eq!(fs::read(d.path().join("d.bak.damaged")).unwrap(), junk);
}

#[test]
fn an_unreadable_file_blocks_saving_instead_of_being_overwritten() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    // A folder where the file should be: reading it fails, and it is not "damage".
    fs::create_dir(d.path().join("d.bin")).unwrap();
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items.push(1));
    assert!(p.save().is_err());
    assert!(d.path().join("d.bin").is_dir(), "untouched");
    assert!(!p.take_notes().is_empty());
}

#[test]
fn import_runs_once_then_cleans_up_only_after_the_save() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let plain = d.path().join("old.json");
    fs::write(&plain, "[5,6]").unwrap();
    let plain2 = plain.clone();
    let p = doc(d.path(), &keys).after_load(Box::new(move |data, source, _key| {
        let Ok(text) = fs::read_to_string(&plain2) else {
            return Imported::default();
        };
        if source == Source::Fresh {
            data.items = serde_json::from_str(&text).unwrap();
        }
        let gone = plain2.clone();
        Imported {
            changed: source == Source::Fresh,
            cleanup: Some(Box::new(move || {
                let _ = fs::remove_file(gone);
            })),
            notes: vec![],
        }
    }));
    assert_eq!(p.read(|d| d.items.clone()), Some(vec![5, 6]));
    assert!(!plain.exists(), "the plain file is gone");
    assert!(
        d.path().join("d.bin").exists(),
        "and the encrypted one exists"
    );
    assert!(!p.dirty());
}

#[test]
fn a_failed_import_save_keeps_the_plain_file() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let plain = d.path().join("old.json");
    fs::write(&plain, "[1]").unwrap();
    // The encrypted file cannot be written: its folder does not exist.
    let p = Persisted::new(
        TypedFile::<Doc>::new(
            d.path().join("missing").join("x").join("d.bin"),
            d.path().join("missing").join("x").join("d.bak"),
            b"t",
            "doc",
        ),
        "doc",
        keys.clone(),
    )
    .after_load({
        let plain = plain.clone();
        Box::new(move |data, _s, _k| {
            data.items = vec![1];
            let gone = plain.clone();
            Imported {
                changed: true,
                cleanup: Some(Box::new(move || {
                    let _ = fs::remove_file(gone);
                })),
                notes: vec![],
            }
        })
    });
    // atomic_write creates parent folders, so make that impossible with a file in the way
    fs::write(d.path().join("missing"), "a file, not a folder").unwrap();
    assert_eq!(
        p.read(|d| d.items.clone()),
        Some(vec![1]),
        "still usable in memory"
    );
    assert!(
        plain.exists(),
        "the plain file stays until the copy is safe"
    );
    assert!(p.dirty());
}

#[test]
fn delete_files_removes_the_file_and_memory() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items.push(9));
    p.save().unwrap();
    p.delete_files();
    assert!(!d.path().join("d.bin").exists());
    assert_eq!(p.read(|d| d.items.len()), Some(0));
}

#[test]
fn a_save_while_locked_is_refused_and_keeps_the_change() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let p = doc(d.path(), &keys);
    p.edit(|d| d.items.push(3));
    keys.set_open(false);
    assert_eq!(p.save().unwrap_err(), "locked");
    assert!(p.dirty());
    keys.set_open(true);
    p.save().unwrap();
}

/// Lends the key like `TestKeys`, then runs one queued action, standing in for a change that
/// arrives while a save is still writing.
struct Interrupting {
    keys: Arc<TestKeys>,
    after: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl KeySource for Interrupting {
    fn with_key(&self, f: &mut dyn FnMut(&VaultKey)) -> bool {
        let lent = self.keys.with_key(f);
        let queued = guard(&self.after).take();
        if let Some(action) = queued {
            action();
        }
        lent
    }
    fn unlocked(&self) -> bool {
        self.keys.unlocked()
    }
}

#[test]
fn a_change_made_while_saving_is_saved_next_time() {
    let d = temp();
    let keys = Arc::new(Interrupting {
        keys: TestKeys::new(d.path()),
        after: Mutex::new(None),
    });
    let file = TypedFile::new(
        d.path().join("d.bin"),
        d.path().join("d.bak"),
        b"test/doc",
        "doc",
    );
    let p: Arc<Persisted<Doc>> = Arc::new(Persisted::new(file, "doc", keys.clone()));
    p.edit(|d| d.items.push(1)).unwrap();
    let writer = p.clone();
    *guard(&keys.after) = Some(Box::new(move || {
        writer.edit(|d| d.items.push(2)).unwrap();
    }));
    p.save().unwrap();
    assert!(p.dirty(), "the second change has not been written yet");
    p.flush_and_forget();
    assert_eq!(p.read(|d| d.items.clone()).unwrap(), [1, 2]);
}

#[test]
fn a_damaged_file_that_cannot_be_moved_is_never_written_over() {
    let d = temp();
    let keys = TestKeys::new(d.path());
    let junk = b"garbage garbage garbage garbage garbage";
    fs::write(d.path().join("d.bin"), junk).unwrap();
    // every name it could be moved to is taken
    fs::write(d.path().join("d.bin.damaged"), b"").unwrap();
    for n in 1..100 {
        fs::write(d.path().join(format!("d.bin.damaged.{n}")), b"").unwrap();
    }
    let p = doc(d.path(), &keys);
    p.read(|d| d.items.len());
    p.edit(|d| d.items.push(7));
    let _ = p.save();
    assert_eq!(fs::read(d.path().join("d.bin")).unwrap(), junk);
}
