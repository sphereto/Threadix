use super::*;
use crate::persist::persist_tests::TestKeys;
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};

/// A throw-away directory, removed on drop.
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "threadix-test-{}-{}-{}",
            std::process::id(),
            util::now_ms(),
            N.fetch_add(1, AtomicOrdering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An unlocked store in `dir` and the switch that locks it. The key file lives in a separate
/// folder so it never shows up when a test scans the data folder.
pub(crate) fn store_at(dir: &Path) -> (Store, Arc<TestKeys>) {
    let keydir = TempDir::new();
    let keys = TestKeys::new(keydir.path());
    (Store::open(dir.to_path_buf(), keys.clone()).unwrap(), keys)
}

fn patch(store: &Store, json: Value) -> Value {
    store.merge(json.as_object().unwrap()).unwrap()
}

fn all_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// Every file under `dir` whose bytes contain `needle`.
fn files_containing(dir: &Path, needle: &str) -> Vec<PathBuf> {
    all_files(dir)
        .into_iter()
        .filter(|p| {
            fs::read(p)
                .map(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes()))
                .unwrap_or(false)
        })
        .collect()
}

const SECRET: &str = "private-marker-4f9c2a";

#[test]
fn merge_is_shallow_and_null_deletes() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    patch(
        &store,
        json!({ "theme": "dim", "nested": { "a": 1 }, "keep": true }),
    );
    let snap = patch(&store, json!({ "theme": null, "nested": { "b": 2 } }));
    let expected = json!({ "nested": { "b": 2 }, "keep": true });
    assert_eq!(snap, expected);
    assert_eq!(store.snapshot(), expected);
}

#[test]
fn flag_falls_back_to_the_default_unless_a_real_boolean_is_stored() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    assert!(store.flag("blockTrackers", true));
    assert!(!store.flag("clearOnExit", false));
    patch(
        &store,
        json!({ "blockTrackers": false, "clearOnExit": "true" }),
    );
    assert!(!store.flag("blockTrackers", true));
    assert!(!store.flag("clearOnExit", false));
}

#[test]
fn string_ignores_empty_and_non_text_values() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    patch(
        &store,
        json!({ "theme": "light", "downloadDir": "", "n": 3 }),
    );
    assert_eq!(store.string("theme").as_deref(), Some("light"));
    assert_eq!(store.string("downloadDir"), None);
    assert_eq!(store.string("n"), None);
    assert_eq!(store.string("missing"), None);
}

#[test]
fn kv_keys_are_restricted_as_before() {
    for ok in ["app", "a", "A-b_9", &"k".repeat(40)] {
        assert!(valid_key(ok), "{ok:?} should be accepted");
    }
    for bad in [
        "",
        "..",
        "a.json",
        "a/b",
        r"a\b",
        "C:",
        "a b",
        "é",
        &"k".repeat(41),
    ] {
        assert!(!valid_key(bad), "{bad:?} should be refused");
    }
}

#[test]
fn everything_is_refused_while_locked() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    keys.set_open(false);
    assert_eq!(store.snapshot_checked().unwrap_err(), "locked");
    assert_eq!(store.snapshot(), json!({}));
    assert!(store.merge(json!({"a": 1}).as_object().unwrap()).is_err());
    assert_eq!(store.kv_get("app").unwrap_err(), "locked");
    assert_eq!(store.kv_set("app", "x".into()).unwrap_err(), "locked");
    assert!(store.flag("x", true), "the default, not a crash");
    assert!(all_files(tmp.path()).is_empty(), "locked: nothing written");
}

#[test]
fn kv_round_trips_and_keeps_the_limits() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    assert_eq!(store.kv_get("app").unwrap(), None);
    store.kv_set("app", r#"{"tabs":[]}"#.into()).unwrap();
    assert_eq!(
        store.kv_get("app").unwrap().as_deref(),
        Some(r#"{"tabs":[]}"#)
    );
    assert_eq!(store.kv_get("../x").unwrap_err(), "invalid key");
    assert_eq!(store.kv_set("a b", "x".into()).unwrap_err(), "invalid key");
    assert_eq!(
        store
            .kv_set("big", "x".repeat(MAX_VALUE_BYTES + 1))
            .unwrap_err(),
        "value too large"
    );
    for i in 1..MAX_KEYS {
        store.kv_set(&format!("k{i}"), "1".into()).unwrap();
    }
    assert!(store.kv_set("one-too-many", "1".into()).is_err());
    store.kv_set("k1", "replace is fine".into()).unwrap();
}

#[test]
fn a_big_value_like_a_long_history_fits() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    let big = "h".repeat(2 * 1024 * 1024); // far above the old 256 KB cap of the crate's Kv
    store.kv_set("app", big.clone()).unwrap();
    assert_eq!(store.kv_get("app").unwrap(), Some(big));
}

#[test]
fn settings_and_state_are_encrypted_on_disk() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    patch(&store, json!({ "userName": SECRET }));
    store
        .kv_set("app", format!(r#"{{"history":["{SECRET}"]}}"#))
        .unwrap();
    assert!(tmp.path().join("settings.bin").exists());
    assert!(tmp.path().join("kv.bin").exists());
    assert!(!tmp.path().join("settings.json").exists());
    assert!(files_containing(tmp.path(), SECRET).is_empty());
}

#[test]
fn changes_survive_a_lock_and_an_unlock() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    patch(&store, json!({ "theme": "dim" }));
    store.kv_set("app", "state".into()).unwrap();
    store.flush_and_forget();
    keys.set_open(false);
    assert!(store.snapshot_checked().is_err());
    keys.set_open(true);
    assert_eq!(store.string("theme").as_deref(), Some("dim"));
    assert_eq!(store.kv_get("app").unwrap().as_deref(), Some("state"));
}

#[test]
fn a_restart_reads_the_same_files() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    patch(&store, json!({ "theme": "dim" }));
    store.flush_and_forget();
    let again = Store::open(tmp.path().to_path_buf(), keys).unwrap();
    assert_eq!(again.string("theme").as_deref(), Some("dim"));
}

#[test]
fn forget_logins_is_remembered_across_a_lock() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    assert!(!store.forget_logins_on_exit());
    patch(&store, json!({ "forgetLoginsOnExit": true }));
    assert!(store.forget_logins_on_exit());
    store.flush_and_forget();
    keys.set_open(false);
    assert!(store.forget_logins_on_exit(), "still answers while locked");
}

// ---- migration from the plain files of older builds ----

fn write_old_files(dir: &Path) {
    fs::create_dir_all(dir.join("data")).unwrap();
    fs::write(
        dir.join("settings.json"),
        json!({ "theme": "light", "userName": SECRET }).to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("data").join("app.json"),
        format!(r#"{{"history":[{{"url":"https://{SECRET}.example"}}]}}"#),
    )
    .unwrap();
    fs::write(dir.join("data").join("workspace.json"), r#"{"tabs":[]}"#).unwrap();
    fs::write(dir.join("settings.tmp"), SECRET).unwrap();
    fs::write(dir.join("data").join("app.tmp"), SECRET).unwrap();
}

#[test]
fn old_plain_files_are_imported_once_and_deleted() {
    let tmp = TempDir::new();
    write_old_files(tmp.path());
    let (store, _k) = store_at(tmp.path());
    assert_eq!(store.string("theme").as_deref(), Some("light"));
    assert_eq!(store.string("userName").as_deref(), Some(SECRET));
    assert!(store.kv_get("app").unwrap().unwrap().contains(SECRET));
    assert_eq!(
        store.kv_get("workspace").unwrap().as_deref(),
        Some(r#"{"tabs":[]}"#)
    );
    assert!(!tmp.path().join("settings.json").exists());
    assert!(!tmp.path().join("settings.tmp").exists());
    assert!(
        !tmp.path().join("data").exists(),
        "the old folder is gone too"
    );
    assert!(
        files_containing(tmp.path(), SECRET).is_empty(),
        "no plain copy left anywhere"
    );
}

#[test]
fn a_second_start_does_not_import_again() {
    let tmp = TempDir::new();
    write_old_files(tmp.path());
    let (store, keys) = store_at(tmp.path());
    patch(&store, json!({ "theme": "dim" }));
    store.flush_and_forget();
    // An old build is run once more and writes a plain file again.
    fs::write(tmp.path().join("settings.json"), r#"{"theme":"oled"}"#).unwrap();
    let again = Store::open(tmp.path().to_path_buf(), keys).unwrap();
    assert_eq!(
        again.string("theme").as_deref(),
        Some("dim"),
        "encrypted wins"
    );
    assert!(
        !tmp.path().join("settings.json").exists(),
        "and the plain file goes"
    );
}

#[test]
fn a_damaged_old_settings_file_is_kept_encrypted_not_lost_and_not_plain() {
    let tmp = TempDir::new();
    fs::write(
        tmp.path().join("settings.json"),
        format!("{{ \"userName\": \"{SECRET}\" ,, broken"),
    )
    .unwrap();
    let (store, _k) = store_at(tmp.path());
    assert_eq!(store.snapshot(), json!({}), "defaults");
    assert!(!tmp.path().join("settings.json").exists());
    assert!(tmp.path().join("settings.json.damaged.bin").exists());
    assert!(files_containing(tmp.path(), SECRET).is_empty());
    assert!(store.take_notes().iter().any(|n| n.contains("damaged")));
}

#[test]
fn a_damaged_encrypted_settings_file_recovers_from_its_backup() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    patch(&store, json!({ "theme": "dim" }));
    patch(&store, json!({ "theme": "light" })); // main = light, backup = dim
    store.flush_and_forget();
    fs::write(
        tmp.path().join("settings.bin"),
        b"garbage garbage garbage garbage garbage",
    )
    .unwrap();
    let again = Store::open(tmp.path().to_path_buf(), keys).unwrap();
    assert_eq!(again.string("theme").as_deref(), Some("dim"));
    assert!(!again.take_notes().is_empty());
}

#[test]
fn a_settings_file_that_cannot_be_recovered_is_never_silently_overwritten() {
    let tmp = TempDir::new();
    let junk = b"garbage garbage garbage garbage garbage";
    fs::write(tmp.path().join("settings.bin"), junk).unwrap();
    fs::write(tmp.path().join("settings.bak"), junk).unwrap();
    let (store, _k) = store_at(tmp.path());
    patch(&store, json!({ "theme": "dim" }));
    assert_eq!(
        fs::read(tmp.path().join("settings.bin.damaged")).unwrap(),
        junk
    );
    assert!(!store.take_notes().is_empty(), "the person can be told");
}

#[test]
fn after_a_lock_no_private_plain_text_file_remains() {
    let tmp = TempDir::new();
    write_old_files(tmp.path());
    fs::write(
        tmp.path().join("downloads.json"),
        format!(r#"[{{"url":"https://{SECRET}.example/a.zip"}}]"#),
    )
    .unwrap();
    let (store, keys) = store_at(tmp.path());
    let downloads = crate::downloads::Downloads::load(&store);
    downloads.open_now(); // what the first unlock does
    patch(&store, json!({ "city": SECRET }));
    store.kv_set("app", format!("history {SECRET}")).unwrap();
    store.flush_and_forget();
    downloads.flush_and_forget();
    keys.set_open(false);

    assert!(files_containing(tmp.path(), SECRET).is_empty());
    for p in all_files(tmp.path()) {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !name.ends_with(".json") && !name.ends_with(".tmp"),
            "plain file left behind: {name}"
        );
    }
}
