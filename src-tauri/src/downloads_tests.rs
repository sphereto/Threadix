//! Tests marked `#[ignore = "BUG: ..."]` describe behaviour that is wrong today. (None are left:
//! T05 fixed the three `sanitize` bugs T04 found.)
use super::*;
use crate::{
    persist::persist_tests::TestKeys,
    store::store_tests::{store_at, TempDir},
};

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
        paused: false,
        missing: false,
    }
}

/// Starts an app with an old plain `downloads.json` holding `entries`, unlocked.
fn load_from(dir: &Path, entries: &[Download]) -> (Downloads, Arc<TestKeys>) {
    fs::write(
        dir.join("downloads.json"),
        serde_json::to_string(entries).unwrap(),
    )
    .unwrap();
    let (store, keys) = store_at(dir);
    (Downloads::load(&store), keys)
}

fn items(state: &Downloads) -> Vec<Download> {
    state.list.read(|d| d.items.clone()).unwrap()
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
fn sanitize_keeps_the_extension_of_a_long_name() {
    assert!(sanitize(&format!("{}.pdf", "a".repeat(200))).ends_with(".pdf"));
}

#[test]
fn sanitize_renames_reserved_windows_names() {
    for name in ["CON", "nul", "com1.txt", "LPT9.log"] {
        assert_ne!(sanitize(name), name);
    }
}

#[test]
fn sanitize_leaves_no_trailing_space() {
    assert_eq!(sanitize("report ."), "report");
}

#[test]
fn unique_path_numbers_a_taken_name_before_the_extension() {
    let tmp = TempDir::new();
    let dir = tmp.path();
    assert_eq!(unique_path(dir, "a.txt", &[]), dir.join("a.txt"));
    fs::write(dir.join("a.txt"), "").unwrap();
    assert_eq!(unique_path(dir, "a.txt", &[]), dir.join("a (1).txt"));
    fs::write(dir.join("a (1).txt"), "").unwrap();
    assert_eq!(unique_path(dir, "a.txt", &[]), dir.join("a (2).txt"));
}

#[test]
fn unique_path_handles_a_name_without_extension() {
    let tmp = TempDir::new();
    fs::write(tmp.path().join("LICENSE"), "").unwrap();
    assert_eq!(
        unique_path(tmp.path(), "LICENSE", &[]),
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
fn sanitize_names_that_are_too_long_keep_their_extension_and_never_end_in_a_space() {
    let long = format!("{} .pdf", "a".repeat(300));
    let got = sanitize(&long);
    assert!(got.ends_with(".pdf") && got.chars().count() <= 180);
    assert!(!got.trim_end_matches(".pdf").ends_with(' '));
    // an absurd "extension" is just cut like any other text
    assert_eq!(
        sanitize(&format!("a.{}", "b".repeat(300))).chars().count(),
        180
    );
}

#[test]
fn sanitize_only_renames_real_device_names() {
    assert_eq!(sanitize("CON"), "_CON");
    assert_eq!(sanitize("com9.txt"), "_com9.txt");
    for fine in [
        "COM0",
        "COM10",
        "console.txt",
        "lpt",
        "nullable.zip",
        "AUXILIARY",
    ] {
        assert_eq!(sanitize(fine), fine, "{fine}");
    }
}

#[test]
fn load_marks_interrupted_downloads_as_failed() {
    let tmp = TempDir::new();
    let (state, _k) = load_from(tmp.path(), &[entry("a", "progress"), entry("b", "done")]);
    let a = find(&state, "a").unwrap();
    assert_eq!(a.state, "failed");
    assert_eq!(a.error.as_deref(), Some(INTERRUPTED));
    let b = find(&state, "b").unwrap();
    assert_eq!((b.state.as_str(), b.error), ("done", None));
}

#[test]
fn a_download_still_being_watched_is_not_called_interrupted() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    let state = Downloads::load(&store);
    state.list.edit(|d| d.items.push(entry("a", "progress")));
    state.persist();
    guard(&state.active).insert("a".into());
    state.flush_and_forget(); // a lock...
    keys.set_open(true); // ...and an unlock, while the transfer runs on
    assert_eq!(find(&state, "a").unwrap().state, "progress");
}

#[test]
fn a_transfer_that_ended_while_locked_is_recorded_at_the_next_unlock() {
    let tmp = TempDir::new();
    let (store, keys) = store_at(tmp.path());
    let state = Downloads::load(&store);
    fs::write(tmp.path().join("a.zip"), [0u8; 42]).unwrap();
    let mut e = entry("a", "progress");
    e.path = tmp.path().join("a.zip").to_string_lossy().into_owned();
    state.list.edit(|d| d.items.push(e.clone()));
    state.persist();
    guard(&state.active).insert("a".into());
    state.flush_and_forget();
    keys.set_open(false);
    guard(&state.ended_while_locked).push(Ended {
        url: e.url.clone(),
        path: Some(PathBuf::from(&e.path)),
        success: true,
    });
    keys.set_open(true);
    let a = find(&state, "a").unwrap();
    assert_eq!((a.state.as_str(), a.bytes, a.total), ("done", 42, Some(42)));
}

#[test]
fn finish_in_matches_by_path_then_by_url_and_ignores_finished_entries() {
    let mut list = vec![entry("a", "progress"), entry("b", "done")];
    assert!(finish_in(
        &mut list,
        "https://example.com/zzz",
        Some(Path::new("zzz")),
        true
    )
    .is_none());
    let d = finish_in(&mut list, "https://example.com/a.zip", None, false).unwrap();
    assert_eq!(
        (d.state.as_str(), d.error.as_deref()),
        ("failed", Some("The download didn't complete"))
    );
    assert!(
        finish_in(&mut list, "https://example.com/b.zip", None, true).is_none(),
        "already done"
    );
}

#[test]
fn load_starts_empty_without_a_list() {
    let tmp = TempDir::new();
    let (store, _k) = store_at(tmp.path());
    assert!(items(&Downloads::load(&store)).is_empty());
}

#[test]
fn a_damaged_old_list_is_kept_encrypted_and_not_overwritten() {
    let tmp = TempDir::new();
    fs::write(
        tmp.path().join("downloads.json"),
        "{not json https://private-marker-4f9c2a.example",
    )
    .unwrap();
    let (store, _k) = store_at(tmp.path());
    let state = Downloads::load(&store);
    assert!(items(&state).is_empty());
    assert!(!tmp.path().join("downloads.json").exists());
    assert!(tmp.path().join("downloads.json.damaged.bin").exists());
    let bytes = fs::read(tmp.path().join("downloads.json.damaged.bin")).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("private-marker"));
    assert!(state.take_notes().iter().any(|n| n.contains("damaged")));
}

#[test]
fn the_old_list_is_imported_and_the_plain_file_deleted() {
    let tmp = TempDir::new();
    let (state, _k) = load_from(tmp.path(), &[entry("a", "done")]);
    assert_eq!(find(&state, "a").unwrap().name, "a.zip");
    assert!(!tmp.path().join("downloads.json").exists());
    assert!(tmp.path().join("downloads.bin").exists());
}

#[test]
fn the_saved_list_is_ciphertext_and_round_trips_with_the_field_names_the_ui_reads() {
    let tmp = TempDir::new();
    let (state, keys) = load_from(tmp.path(), &[]);
    state.list.edit(|d| d.items.push(entry("a", "done")));
    state.persist();

    let raw = fs::read(tmp.path().join("downloads.bin")).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("example.com"));

    let keys_of = |d: &Download| {
        let mut k: Vec<_> = serde_json::to_value(d)
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        k.sort();
        k
    };
    assert_eq!(
        keys_of(&entry("a", "done")),
        [
            "bytes", "error", "finished", "host", "id", "name", "path", "paused", "speed",
            "started", "state", "total", "url"
        ]
    );
    state.flush_and_forget();
    let again = Downloads::load(&Store::open(tmp.path().to_path_buf(), keys).unwrap());
    assert_eq!(find(&again, "a").unwrap().name, "a.zip");
}

#[test]
fn nothing_can_be_listed_or_found_while_locked() {
    let tmp = TempDir::new();
    let (state, keys) = load_from(tmp.path(), &[entry("a", "done")]);
    state.flush_and_forget();
    keys.set_open(false);
    assert_eq!(find(&state, "a").unwrap_err(), "locked");
    assert!(state.list.read(|d| d.items.len()).is_none());
}

#[test]
fn find_reports_an_unknown_id() {
    let tmp = TempDir::new();
    let (state, _k) = load_from(tmp.path(), &[]);
    assert_eq!(find(&state, "nope").unwrap_err(), "download not found");
    assert_eq!(json_id("d1"), serde_json::json!({ "id": "d1" }));
}

#[test]
fn unique_path_avoids_a_download_that_has_no_file_yet() {
    let tmp = TempDir::new();
    let dir = tmp.path();
    let running = [dir.join("A.zip").to_string_lossy().into_owned()];
    assert_eq!(unique_path(dir, "a.zip", &running), dir.join("a (1).zip"));
}

#[test]
fn programs_cannot_be_opened() {
    for name in [
        "setup.exe",
        "run.BAT",
        "page.url",
        "update.msp",
        "a.pdf.lnk",
    ] {
        assert!(openable(name).is_err(), "{name}");
    }
    assert!(openable("report.pdf").is_ok());
}

#[test]
fn pausing_is_not_failing() {
    let mut items = vec![entry("a", "progress")];
    items[0].paused = true;
    let url = items[0].url.clone();
    assert!(finish_in(&mut items, &url, None, false).is_none());
    assert_eq!(items[0].state, "progress");
}

#[test]
fn deleting_a_file_reports_failure_and_accepts_one_already_gone() {
    let tmp = TempDir::new();
    let mut d = entry("a", "done");
    d.path = tmp.path().join("a.zip").to_string_lossy().into_owned();
    fs::write(&d.path, b"x").unwrap();
    assert!(delete_download(&d).is_ok());
    assert!(!Path::new(&d.path).exists());
    assert!(delete_download(&d).is_ok()); // already gone
    d.path = tmp.path().to_string_lossy().into_owned(); // a folder cannot be removed as a file
    assert!(delete_download(&d).is_err());
    d.state = "progress".into();
    assert!(delete_download(&d).is_err());
}

#[test]
fn a_name_cannot_hide_its_ending_or_be_too_long_for_windows() {
    // shown as "invoiceexe.pdf" when the reading direction is turned around
    assert_eq!(sanitize("invoice\u{202e}fdp.exe"), "invoicefdp.exe");
    assert_eq!(sanitize("CONIN$"), "_CONIN$");
    let long = sanitize(&format!("{}.pdf", "😀".repeat(200)));
    assert!(long.ends_with(".pdf"));
    assert!(long.encode_utf16().count() <= 180);
}
