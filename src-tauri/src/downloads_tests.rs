//! Tests marked `#[ignore = "BUG: ..."]` describe behaviour that is wrong today. They are listed
//! as ignored in CI; run them with `cargo test -p threadix -- --ignored` and drop the attribute
//! when the bug is fixed.
use super::*;
use crate::store::store_tests::{store_at, TempDir};

fn entry(id: &str, state: &str) -> Download {
    Download {
        id: id.into(),
        name: format!("{id}.zip"),
        path: format!("{id}.zip"),
        url: format!("https://example.com/{id}.zip"),
        host: "example.com".into(),
        state: state.into(),
        bytes: 10,
        total: None,
        speed: 5.0,
        started: 1,
        finished: None,
        error: None,
    }
}

fn load_from(dir: &Path, entries: &[Download]) -> Downloads {
    fs::write(
        dir.join("downloads.json"),
        serde_json::to_string(entries).unwrap(),
    )
    .unwrap();
    Downloads::load(&store_at(dir))
}

#[test]
fn sanitize_replaces_characters_windows_forbids() {
    assert_eq!(sanitize("a/b\\c:d*e?f\"g<h>i|j"), "a_b_c_d_e_f_g_h_i_j");
    assert_eq!(sanitize("a\tb\n\0c"), "a_b__c");
    assert_eq!(
        sanitize("Résumé 2026 (final).pdf"),
        "Résumé 2026 (final).pdf"
    );
}

#[test]
fn sanitize_cannot_produce_a_path_or_a_hidden_dot_name() {
    assert_eq!(sanitize("../../evil.exe"), "_.._evil.exe");
    assert_eq!(sanitize("  ..hidden..  "), "hidden");
    assert_eq!(sanitize("..."), "");
    assert_eq!(sanitize("   "), "");
}

#[test]
fn sanitize_limits_length_in_characters_not_bytes() {
    assert_eq!(sanitize(&"é".repeat(500)).chars().count(), 180);
}

#[test]
#[ignore = "BUG: shortening a long name cuts off its extension"]
fn sanitize_keeps_the_extension_of_a_long_name() {
    assert!(sanitize(&format!("{}.pdf", "a".repeat(200))).ends_with(".pdf"));
}

#[test]
#[ignore = "BUG: reserved Windows device names pass through unchanged"]
fn sanitize_renames_reserved_windows_names() {
    for name in ["CON", "nul", "com1.txt", "LPT9.log"] {
        assert_ne!(sanitize(name), name);
    }
}

#[test]
#[ignore = "BUG: trimming dots can leave a trailing space, which Windows drops silently"]
fn sanitize_leaves_no_trailing_space() {
    assert_eq!(sanitize("report ."), "report");
}

#[test]
fn unique_path_numbers_a_taken_name_before_the_extension() {
    let tmp = TempDir::new();
    let dir = tmp.path();
    assert_eq!(unique_path(dir, "a.txt"), dir.join("a.txt"));
    fs::write(dir.join("a.txt"), "").unwrap();
    assert_eq!(unique_path(dir, "a.txt"), dir.join("a (1).txt"));
    fs::write(dir.join("a (1).txt"), "").unwrap();
    assert_eq!(unique_path(dir, "a.txt"), dir.join("a (2).txt"));
}

#[test]
fn unique_path_handles_a_name_without_extension() {
    let tmp = TempDir::new();
    fs::write(tmp.path().join("LICENSE"), "").unwrap();
    assert_eq!(
        unique_path(tmp.path(), "LICENSE"),
        tmp.path().join("LICENSE (1)")
    );
}

#[test]
fn written_len_sees_the_engine_temp_file() {
    let tmp = TempDir::new();
    let file = tmp.path().join("a.bin");
    assert_eq!(written_len(&file), 0);
    fs::write(tmp.path().join("a.bin.crdownload"), [0u8; 7]).unwrap();
    assert_eq!(written_len(&file), 7);
    fs::write(&file, [0u8; 3]).unwrap();
    assert_eq!(written_len(&file), 7, "the larger of the two wins");
    fs::write(&file, [0u8; 9]).unwrap();
    assert_eq!(written_len(&file), 9);
}

#[test]
fn load_marks_interrupted_downloads_as_failed() {
    let tmp = TempDir::new();
    let state = load_from(tmp.path(), &[entry("a", "progress"), entry("b", "done")]);
    let a = find(&state, "a").unwrap();
    assert_eq!(a.state, "failed");
    assert_eq!(a.error.as_deref(), Some("Interrupted when Threadix closed"));
    let b = find(&state, "b").unwrap();
    assert_eq!((b.state.as_str(), b.error), ("done", None));
    assert_eq!(state.seq.load(Ordering::SeqCst), 2);
}

#[test]
fn load_starts_empty_without_a_readable_list() {
    let tmp = TempDir::new();
    let store = store_at(tmp.path());
    assert!(Downloads::load(&store).list.lock().unwrap().is_empty());
    fs::write(tmp.path().join("downloads.json"), "{not json").unwrap();
    assert!(Downloads::load(&store).list.lock().unwrap().is_empty());
}

#[test]
fn persist_round_trips_with_the_field_names_the_ui_reads() {
    let tmp = TempDir::new();
    let state = load_from(tmp.path(), &[]);
    state.list.lock().unwrap().push(entry("a", "done"));
    state.persist();

    let raw = fs::read_to_string(tmp.path().join("downloads.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let mut keys: Vec<_> = json[0].as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "bytes", "error", "finished", "host", "id", "name", "path", "speed", "started",
            "state", "total", "url"
        ]
    );
    let again = Downloads::load(&store_at(tmp.path()));
    assert_eq!(find(&again, "a").unwrap().name, "a.zip");
}

#[test]
fn find_reports_an_unknown_id() {
    let tmp = TempDir::new();
    let state = load_from(tmp.path(), &[]);
    assert_eq!(find(&state, "nope").unwrap_err(), "download not found");
    assert_eq!(json_id("d1"), serde_json::json!({ "id": "d1" }));
}
