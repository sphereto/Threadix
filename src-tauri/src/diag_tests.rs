use super::*;
use serde_json::json;

fn settings(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn the_default_log_size_is_written_in_the_shared_file() {
    assert!(
        default_kilobytes() > 0,
        "an unreadable default would switch the log off"
    );
    assert_eq!(cap_kilobytes(&Map::new()), default_kilobytes());
}

#[test]
fn the_log_limit_follows_the_setting_at_once() {
    assert_eq!(
        cap_kilobytes(&settings(json!({ "diagLogKilobytes": 8 }))),
        8
    );
    assert_eq!(
        cap_kilobytes(&settings(json!({ "diagLogKilobytes": 0 }))),
        0
    );
    assert_eq!(
        cap_kilobytes(&settings(json!({ "diagLogKilobytes": 99999 }))),
        MAX_KILOBYTES
    );
    assert_eq!(
        cap_kilobytes(&settings(json!({ "diagLogKilobytes": -4 }))),
        0
    );
    assert_eq!(
        cap_kilobytes(&settings(json!({ "diagLogKilobytes": "lots" }))),
        default_kilobytes()
    );
    apply_settings(&settings(json!({ "diagLogKilobytes": 3 })));
    assert_eq!(CAP_KB.load(Ordering::SeqCst), 3);
    apply_settings(&settings(json!({ "diagLogKilobytes": 7 })));
    assert_eq!(CAP_KB.load(Ordering::SeqCst), 7);
}

#[test]
fn a_full_log_becomes_the_old_copy_and_never_grows_past_its_limit() {
    let dir = tempfile::tempdir().unwrap();
    let log = Log::new(dir.path());
    for i in 0..200 {
        log.append(&format!("{i} lock"), 100).unwrap();
    }
    let size = |f: &str| fs::metadata(dir.path().join(f)).map_or(0, |m| m.len());
    assert!(size("diag.log") <= 100);
    assert!(size("diag.old") <= 100);
    let tail = log.tail(3);
    assert_eq!(
        tail,
        ["197 lock", "198 lock", "199 lock"],
        "newest last, across both files"
    );
}

#[test]
fn a_limit_of_zero_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let log = Log::new(dir.path());
    log.append("1 start", 0).unwrap();
    assert!(!dir.path().join("diag.log").exists());
    assert!(log.tail(10).is_empty());
}

#[test]
fn notes_lose_paths_addresses_accounts_and_secrets() {
    let note = "Your saved settings could not be opened (Access is denied. (os error 5) at \
                C:\\Users\\Ada\\AppData\\x.bin, see https://example.com/a?b=1, mail ada@example.com, \
                /home/ada/data, key aGVsbG8gd29ybGQgdGhpcyBpcyBhIHNlY3JldA).";
    let clean = scrub(note);
    for leak in ["Ada", "C:", "https", "example", "ada@", "/home", "aGVsbG8"] {
        assert!(!clean.contains(leak), "{leak} survived in: {clean}");
    }
    assert!(clean.contains("could not be opened"));
    assert!(clean.contains("[removed]"));
    assert_eq!(
        scrub("Your saved state was damaged."),
        "Your saved state was damaged."
    );
}

#[test]
fn kept_notes_are_deduplicated_and_limited() {
    NOTES.lock().unwrap().clear();
    keep("same");
    keep("same");
    assert_eq!(*guard(&NOTES), ["same"]);
    for i in 0..(KEEP_NOTES + 10) {
        keep(&format!("note {i}"));
    }
    let notes = guard(&NOTES);
    assert_eq!(notes.len(), KEEP_NOTES);
    assert_eq!(notes.last().unwrap(), &format!("note {}", KEEP_NOTES + 9));
    drop(notes);
    NOTES.lock().unwrap().clear();
}

#[test]
fn the_report_says_what_it_knows_and_contains_no_addresses() {
    let facts = Facts {
        version: "0.1.0".into(),
        tauri: "2.13.0".into(),
        engine: None,
        os: "windows 10".into(),
        arch: "x86_64".into(),
        memory_mb: Some(8192),
        portable: true,
        unlocked: true,
        lock: Some(30),
        lock_wait: Some(5),
        suspend: None,
        unload: Some(60),
        log_kb: 64,
        pages: 3,
        notes: vec![scrub(
            "Your saved settings could not be saved (see https://x.example/y).",
        )],
        log: vec!["1700000000 start".into(), "1700000060 lock-idle".into()],
    };
    let text = render(&facts);
    for want in [
        "Version: 0.1.0",
        "Web engine: unknown",
        "Edition: portable",
        "State: unlocked",
        "Auto-lock: 30 min",
        "Wait for saving before locking: 5 min",
        "Pause hidden pages: never",
        "Open pages: 3",
        "1700000060 lock-idle",
    ] {
        assert!(text.contains(want), "missing {want} in:\n{text}");
    }
    assert!(
        !text.contains("://"),
        "a web address got into the report:\n{text}"
    );
    assert!(!text.contains("example"));

    let empty = render(&Facts::default());
    assert!(empty.contains("Notes\n  none"));
    assert!(empty.contains("no log"));
}
