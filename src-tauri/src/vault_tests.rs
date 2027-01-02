use super::*;
use crate::persist::persist_tests::TestKeys;
use std::fs;

fn cookie(name: &str, value: &str, expires: Option<i64>) -> StoredCookie {
    StoredCookie {
        name: name.into(),
        value: value.into(),
        domain: Some("example.com".into()),
        path: Some("/".into()),
        secure: true,
        http_only: true,
        same_site: Some("Lax".into()),
        expires,
    }
}

fn labels(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| s.to_string()).collect()
}

#[test]
fn every_kind_of_page_maps_to_the_right_jar() {
    assert_eq!(jar_for_label("tab-a1"), Some("@shared".into()));
    assert_eq!(
        jar_for_label("pane-t1-p2"),
        Some("@shared".into()),
        "old panes share"
    );
    assert_eq!(jar_for_label("pane-iso-claude"), Some("claude".into()));
    assert_eq!(jar_for_label("pane-iso-"), None);
    for not_a_page in ["ui", "overlay", "main", "tab-../x", "pane iso"] {
        assert_eq!(jar_for_label(not_a_page), None, "{not_a_page}");
    }
}

#[test]
fn one_page_is_asked_per_jar() {
    let got = pick_sources(&labels(&[
        "tab-b",
        "tab-a",
        "pane-iso-x",
        "pane-iso-y",
        "ui",
        "overlay",
        "pane-t1-p1",
    ]));
    let jars: Vec<&str> = got.iter().map(|(_, j)| j.as_str()).collect();
    assert_eq!(jars.iter().filter(|j| **j == "@shared").count(), 1);
    assert!(jars.contains(&"x") && jars.contains(&"y"));
    assert_eq!(got.len(), 3, "the interface and the popout are never asked");
    assert!(pick_sources(&[]).is_empty());
}

#[test]
fn cookies_survive_the_round_trip() {
    let back = to_stored(&from_stored(&cookie("sid", "abc", Some(2_000_000_000))));
    assert_eq!((back.name.as_str(), back.value.as_str()), ("sid", "abc"));
    assert_eq!(back.domain.as_deref(), Some("example.com"));
    assert!(back.secure && back.http_only);
    assert_eq!(back.same_site.as_deref(), Some("Lax"));
    assert_eq!(back.expires, Some(2_000_000_000));
}

#[test]
fn session_cookies_get_a_long_expiry_on_restore() {
    let expiry = from_stored(&cookie("sid", "abc", None))
        .expires_datetime()
        .expect("expiry set")
        .unix_timestamp();
    assert!(expiry > OffsetDateTime::now_utc().unix_timestamp() + SESSION_COOKIE_TTL_S - 60);
}

#[test]
fn expired_cookies_are_not_restored() {
    assert!(expired(&cookie("a", "b", Some(1)), 100));
    assert!(!expired(&cookie("a", "b", Some(1000)), 100));
    assert!(!expired(&cookie("a", "b", None), 100));
}

#[test]
fn logins_are_encrypted_on_disk_and_come_back_after_a_lock() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let v = Vault::new(d.path(), keys.clone(), None);
    assert_eq!(
        v.set_jar("@shared", vec![cookie("sid", "hunter2-secret", None)]),
        Some(true)
    );
    assert_eq!(
        v.set_jar("@shared", vec![cookie("sid", "hunter2-secret", None)]),
        Some(false),
        "same cookies, nothing to save"
    );
    v.set_jar(
        "claude",
        vec![cookie("tok", "other-secret", Some(2_000_000_000))],
    );
    v.save().unwrap();

    let raw = fs::read(d.path().join("vault.bin")).unwrap();
    let text = String::from_utf8_lossy(&raw);
    assert!(!text.contains("hunter2-secret") && !text.contains("example.com"));

    v.jars.flush_and_forget();
    keys.set_open(false);
    assert!(v.jar("@shared").is_none(), "nothing readable while locked");
    assert_eq!(v.set_jar("@shared", vec![]), None);
    keys.set_open(true);
    assert_eq!(v.jar("@shared").unwrap()[0].value, "hunter2-secret");
    assert_eq!(v.jar("claude").unwrap()[0].name, "tok");
}

#[test]
fn a_damaged_vault_recovers_from_its_backup() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let v = Vault::new(d.path(), keys.clone(), None);
    v.set_jar("@shared", vec![cookie("sid", "one", None)]);
    v.save().unwrap();
    v.set_jar("@shared", vec![cookie("sid", "two", None)]);
    v.save().unwrap();
    v.jars.flush_and_forget();
    fs::write(
        d.path().join("vault.bin"),
        b"garbage garbage garbage garbage garbage",
    )
    .unwrap();
    assert_eq!(v.jar("@shared").unwrap()[0].value, "one");
    assert!(!v.take_notes().is_empty(), "the person can be told");
}

#[test]
fn forgetting_logins_deletes_the_files_without_a_key() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let v = Vault::new(d.path(), keys.clone(), None);
    v.set_jar("@shared", vec![cookie("sid", "x", None)]);
    v.save().unwrap();
    v.set_jar("@shared", vec![cookie("sid", "y", None)]);
    v.save().unwrap(); // creates the backup too
    v.jars.flush_and_forget();
    keys.set_open(false);
    v.delete_files();
    assert!(!d.path().join("vault.bin").exists());
    assert!(!d.path().join("vault.bak").exists());
    keys.set_open(true);
    assert!(v.jar("@shared").is_none(), "no logins left");
}

#[test]
fn removing_a_session_removes_its_logins() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let v = Vault::new(d.path(), keys, None);
    v.set_jar("s1", vec![cookie("a", "b", None)]);
    v.set_jar("@shared", vec![cookie("c", "d", None)]);
    v.drop_jar("s1");
    assert!(v.jar("s1").is_none());
    assert!(v.jar("@shared").is_some());
}

// ---- where the engine keeps its working data ----

#[test]
fn the_working_folder_key_is_stable_distinct_and_case_insensitive() {
    let a = key_for(Path::new(r"E:\Threadix\ThreadixData"));
    assert_eq!(a, key_for(Path::new(r"e:\threadix\threadixdata")));
    assert_ne!(
        a,
        key_for(Path::new(
            r"C:\Users\me\AppData\Roaming\app.threadix.browser"
        ))
    );
    assert_eq!(a.len(), 8);
}

fn env(portable: bool) -> Env {
    Env {
        local_app_data: Some(PathBuf::from("/c/Users/me/AppData/Local")),
        app_data: Some(PathBuf::from("/c/Users/me/AppData/Roaming")),
        portable_root: portable.then(|| PathBuf::from("/e/Threadix/ThreadixData")),
    }
}

#[test]
fn installed_keeps_it_in_local_app_data_and_portable_beside_the_app() {
    assert!(plan(&env(false))
        .unwrap()
        .work
        .starts_with("/c/Users/me/AppData/Local/Threadix/work"));
    assert!(plan(&env(true)).unwrap().work.ends_with("engine"));
}

#[test]
fn editions_do_not_share_a_working_folder() {
    assert_ne!(
        plan(&env(true)).unwrap().work,
        plan(&env(false)).unwrap().work
    );
}

#[test]
fn the_engine_folder_is_never_scrubbed() {
    for portable in [true, false] {
        let p = plan(&env(portable)).unwrap();
        assert!(!p.scrub.iter().any(|d| p.work.starts_with(d)));
    }
}

#[test]
fn no_folder_to_use_means_no_plan() {
    let none = Env {
        local_app_data: None,
        app_data: None,
        portable_root: None,
    };
    assert!(plan(&none).is_none());
    assert!(plan(&Env {
        local_app_data: Some("/l".into()),
        ..none
    })
    .is_none());
}

#[test]
fn the_identifier_matches_the_app_config() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(conf["identifier"], IDENTIFIER);
}

#[test]
fn the_interface_answers_for_shared_pages_only_when_none_is_loaded() {
    let none = with_shared_source(pick_sources(&labels(&["pane-iso-x", "ui"])));
    assert!(none.contains(&("ui".into(), "@shared".into())));
    let some = with_shared_source(pick_sources(&labels(&["tab-a"])));
    assert_eq!(some, pick_sources(&labels(&["tab-a"])));
}

#[test]
fn the_working_folder_is_removed_with_everything_in_it_and_a_missing_one_is_fine() {
    let parent = tempfile::tempdir().unwrap();
    let work = parent.path().join("work");
    std::fs::create_dir_all(work.join("a/b")).unwrap();
    std::fs::write(work.join("a/b/Local State"), b"x").unwrap();
    assert!(remove_quietly(&work));
    assert!(!work.exists());
    assert!(remove_quietly(&work), "already gone is fine");
}

#[test]
fn sign_ins_without_their_lock_file_are_noticed() {
    let d = tempfile::tempdir().unwrap();
    let (data, work) = (d.path().join("data"), d.path().join("work"));
    std::fs::create_dir_all(&data).unwrap();
    assert!(!lost_its_lock(&data, &work), "a first start");
    std::fs::create_dir_all(&work).unwrap();
    assert!(!lost_its_lock(&data, &work), "nothing in it");
    std::fs::write(work.join("Cookies"), b"x").unwrap();
    assert!(lost_its_lock(&data, &work));
    std::fs::write(data.join("config.json"), b"damaged").unwrap();
    assert!(
        !lost_its_lock(&data, &work),
        "a file that is there, readable or not"
    );
}
