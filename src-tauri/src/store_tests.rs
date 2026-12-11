use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// A throw-away directory, removed on drop. (`tempfile` would need a change to a Cargo.toml
/// that this thread does not own.)
pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "threadix-test-{}-{}-{}",
            std::process::id(),
            util::now_ms(),
            N.fetch_add(1, Ordering::SeqCst)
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

/// A store with empty settings, without the `AppHandle` that `Store::init` needs.
pub(crate) fn store_at(dir: &Path) -> Store {
    Store {
        dir: dir.to_path_buf(),
        settings: Mutex::new(Map::new()),
    }
}

fn patch(store: &Store, json: Value) -> Value {
    store.merge(json.as_object().unwrap())
}

fn on_disk(dir: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap()
}

#[test]
fn write_atomic_creates_then_replaces_and_leaves_no_temp_file() {
    let tmp = TempDir::new();
    let file = tmp.path().join("a.json");
    write_atomic(&file, "one").unwrap();
    write_atomic(&file, "two").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "two");
    assert!(!tmp.path().join("a.tmp").exists());
}

#[test]
fn write_atomic_reports_a_missing_folder() {
    let tmp = TempDir::new();
    assert!(write_atomic(&tmp.path().join("gone").join("a.json"), "x").is_err());
}

#[test]
fn merge_is_shallow_and_null_deletes() {
    let tmp = TempDir::new();
    let store = store_at(tmp.path());
    patch(
        &store,
        serde_json::json!({ "theme": "dim", "nested": { "a": 1 }, "keep": true }),
    );
    let snap = patch(
        &store,
        serde_json::json!({ "theme": null, "nested": { "b": 2 } }),
    );
    let expected = serde_json::json!({ "nested": { "b": 2 }, "keep": true });
    assert_eq!(snap, expected);
    assert_eq!(store.snapshot(), expected);
    assert_eq!(on_disk(tmp.path()), expected);
}

#[test]
fn flag_falls_back_to_the_default_unless_a_real_boolean_is_stored() {
    let tmp = TempDir::new();
    let store = store_at(tmp.path());
    assert!(store.flag("blockTrackers", true));
    assert!(!store.flag("clearOnExit", false));
    patch(
        &store,
        serde_json::json!({ "blockTrackers": false, "clearOnExit": "true" }),
    );
    assert!(!store.flag("blockTrackers", true));
    assert!(!store.flag("clearOnExit", false));
}

#[test]
fn string_ignores_empty_and_non_text_values() {
    let tmp = TempDir::new();
    let store = store_at(tmp.path());
    patch(
        &store,
        serde_json::json!({ "theme": "light", "downloadDir": "", "n": 3 }),
    );
    assert_eq!(store.string("theme").as_deref(), Some("light"));
    assert_eq!(store.string("downloadDir"), None);
    assert_eq!(store.string("n"), None);
    assert_eq!(store.string("missing"), None);
}

#[test]
fn kv_keys_cannot_leave_the_data_folder() {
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
