use super::*;
use crate::persist::persist_tests::TestKeys;
use serde_json::json;
use std::{
    collections::HashSet,
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

fn state(dir: &Path, keys: &Arc<TestKeys>) -> WorkspaceState {
    WorkspaceState::new(dir, keys.clone(), None)
}

/// A state with nothing to import.
fn nothing() -> Option<Workspace> {
    None
}

fn first_profile(st: &WorkspaceState) -> String {
    st.mutate(&nothing, |w| Ok(w.active_profile.clone()))
        .unwrap()
        .0
}

// ---- which profile does a page get? ----

#[test]
fn a_tab_is_shared_and_a_session_is_isolated() {
    assert_eq!(target_for("tab-abc1", None), Ok(Target::Shared));
    assert_eq!(target_for("tab-abc1", Some("shared")), Ok(Target::Shared));
    assert_eq!(
        target_for("pane-iso-s1", Some("isolated:s1")),
        Ok(Target::Isolated("s1".into()))
    );
    assert_eq!(
        target_for("pane-iso-s1", None),
        Ok(Target::Isolated("s1".into())),
        "the label alone decides"
    );
}

#[test]
fn a_session_page_can_never_be_put_in_the_shared_profile() {
    // leaving the profile out, or naming the wrong one, must not downgrade a session
    assert!(target_for("pane-iso-s1", Some("shared")).is_err());
    assert!(target_for("pane-iso-s1", Some("isolated:s2")).is_err());
    assert!(target_for("pane-iso-s1", Some("isolated:")).is_err());
    assert!(target_for("pane-iso-s1", Some("")).is_err());
    // and a shared tab cannot claim a session's profile (its logins)
    assert!(target_for("tab-a", Some("isolated:s1")).is_err());
    assert!(target_for("tab-a", Some("isolated:a")).is_err());
}

#[test]
fn only_the_two_page_kinds_can_be_created() {
    for bad in [
        "ui",
        "overlay",
        "main",
        "pane-t1-p2", // the first interface's per-tab panes are gone
        "pane-iso-",
        "pane-iso-../x",
        "pane-iso-a/b",
        "pane-iso-abcdefghijklmnop", // 16 characters: too long to name a profile
        "tab-",
        "tab-a b",
        "tab-..\\x",
    ] {
        assert!(target_for(bad, None).is_err(), "{bad}");
    }
}

#[test]
fn every_session_has_its_own_profile_name() {
    let ids = [
        "a",
        "b",
        "A",
        "ab",
        "ba",
        "a0",
        "s1",
        "s2",
        "abc123",
        "k3j9x0ab",
        "q1w2e3r4",
        "sabcdef012345",
        "sabcdef012346",
        "012345678901234",
    ];
    let seen: HashSet<_> = ids.iter().map(|i| profile_bytes(i).unwrap()).collect();
    assert_eq!(seen.len(), ids.len(), "no two ids may share a profile");
    // a length byte, then the id: "a" and "a\0" style collisions are impossible
    assert_eq!(profile_bytes("ab").unwrap()[..4], [2, b'a', b'b', 0]);
    assert_eq!(profile_bytes("0123456789abcde").unwrap().len(), 16);
    assert!(profile_bytes("0123456789abcdef").is_none());
    assert!(profile_bytes("").is_none() && profile_bytes("a-b").is_none());
}

#[test]
fn the_same_session_always_gets_the_same_profile() {
    assert_eq!(profile_bytes("abc123"), profile_bytes("abc123"));
}

#[test]
fn old_web_engines_are_refused_rather_than_trusted() {
    assert!(runtime_supports_profiles("120.0.2210.91"));
    assert!(runtime_supports_profiles("101.0.1210.32"));
    assert!(!runtime_supports_profiles("100.0.1185.50"));
    assert!(!runtime_supports_profiles("89.0.774.57"));
    assert!(!runtime_supports_profiles(""));
    assert!(!runtime_supports_profiles("not a version"));
}

#[cfg(not(windows))]
#[test]
fn isolation_is_refused_where_it_cannot_be_provided() {
    assert!(isolation_available().is_err());
}

#[test]
fn scrolling_never_crosses_between_sessions() {
    let all = ["tab-a", "pane-iso-s1", "pane-iso-s2", "pane-iso-s3", "ui"];
    assert!(scroll_peers("pane-iso-s1", all).is_empty());
    assert!(scroll_peers("pane-iso-iso", all).is_empty());
    assert!(scroll_peers("tab-a", all).is_empty());
    assert!(scroll_peers("ui", all).is_empty());
}

#[test]
fn the_first_interfaces_panes_still_mirror_each_other_but_not_sessions() {
    let all = [
        "pane-t1-p1",
        "pane-t1-p2",
        "pane-t2-p1",
        "pane-iso-s1",
        "tab-a",
    ];
    assert_eq!(
        scroll_peers("pane-t1-p1", all),
        vec!["pane-t1-p2".to_string()]
    );
    // a tab that happens to be called "iso" must not pull sessions in
    let tricky = ["pane-iso-p1", "pane-iso-p2"];
    assert!(scroll_peers("pane-iso-p1", tricky).is_empty());
    assert_eq!(scroll_peers("pane-t1-p1", tricky), Vec::<String>::new());
}

// ---- what the interface receives ----

#[test]
fn the_workspace_has_exactly_the_shape_of_the_contract() {
    let st_dir = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(st_dir.path());
    let st = state(st_dir.path(), &keys);
    let (_, w) = st
        .mutate(&nothing, |w| {
            w.add_isolated("Claude", "https://claude.ai", Some("#d4a27f"))
                .map(|_| ())
                .map_err(text)
        })
        .unwrap();
    let v = serde_json::to_value(WsView::from(w)).unwrap();
    let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "activeProfile",
            "activeTab",
            "isolated",
            "panes",
            "profiles",
            "tabs",
            "weights"
        ],
        "nothing added to the contract's Workspace"
    );
    let mut s: Vec<_> = v["isolated"][0]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    s.sort();
    assert_eq!(s, ["color", "id", "name", "profileId", "url"]);
    assert_eq!(v["isolated"][0]["profileId"], v["activeProfile"]);
    let mut t: Vec<_> = v["tabs"][0].as_object().unwrap().keys().cloned().collect();
    t.sort();
    assert_eq!(t, ["id", "title", "url"]);
    assert!(v["isolated"][0]["color"].is_string());
}

#[test]
fn a_session_without_a_colour_is_sent_as_null() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let (_, w) = st
        .mutate(&nothing, |w| {
            w.add_isolated("x", "https://x.com", None)
                .map(|_| ())
                .map_err(text)
        })
        .unwrap();
    assert!(serde_json::to_value(WsView::from(w)).unwrap()["isolated"][0]["color"].is_null());
}

// ---- the state ----

#[test]
fn the_workspace_survives_a_lock_and_a_restart() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let (id, _) = st
        .mutate(&nothing, |w| {
            let s = w
                .add_isolated("Work", "https://claude.ai", None)
                .map_err(text)?;
            w.toggle_pane(&s.id).map_err(text)?;
            w.open_tab("https://example.com", true, None)
                .map_err(text)?;
            Ok(s.id)
        })
        .unwrap();
    st.flush_and_forget();
    keys.set_open(false);
    assert_eq!(st.mutate(&nothing, |_| Ok(())).unwrap_err(), "locked");
    assert_eq!(st.has_session(&id), Err("locked".to_string()));
    keys.set_open(true);
    let (_, w) = st.mutate(&nothing, |_| Ok(())).unwrap();
    assert_eq!(w.session(&id).unwrap().name, "Work");
    assert!(w.panes.is_empty(), "opening a tab closed the panes");

    // a new process: same folder, same key
    let again = state(d.path(), &keys);
    let (_, w) = again.mutate(&nothing, |_| Ok(())).unwrap();
    assert_eq!((w.isolated.len(), w.tabs.len()), (1, 2));
    assert_eq!(w.active_tab, Some(w.tabs[1].id.clone()));
    assert_eq!(again.has_session(&id), Ok(true));
    assert_eq!(again.has_session("nope"), Ok(false));
}

#[test]
fn what_is_saved_is_encrypted() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    st.mutate(&nothing, |w| {
        w.open_tab("https://very-private.example/inbox", true, None)
            .map(|_| ())
            .map_err(text)?;
        w.add_isolated("Secret client", "https://client-portal.example", None)
            .map(|_| ())
            .map_err(text)
    })
    .unwrap();
    st.flush_and_forget();
    let bytes = fs::read(d.path().join("workspace.bin")).expect("the file was written");
    let text = String::from_utf8_lossy(&bytes);
    for private in ["private", "inbox", "Secret", "client-portal", "claude"] {
        assert!(!text.contains(private), "{private} is in plain text");
    }
}

#[test]
fn a_rule_failure_changes_and_saves_nothing() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let before = st.mutate(&nothing, |w| Ok(w.clone())).unwrap().0;
    let err = st
        .mutate(&nothing, |w| {
            w.toggle_pane("ghost").map(|_| ()).map_err(text)
        })
        .unwrap_err();
    assert!(err.contains("no longer exists"), "{err}");
    let after = st.mutate(&nothing, |w| Ok(w.clone())).unwrap().0;
    assert!(before == after);
}

#[test]
fn twelve_sessions_in_a_profile_and_the_thirteenth_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    for i in 0..12 {
        st.mutate(&nothing, |w| {
            w.add_isolated(&format!("s{i}"), "https://a.com", None)
                .map(|_| ())
                .map_err(text)
        })
        .unwrap();
    }
    let err = st
        .mutate(&nothing, |w| {
            w.add_isolated("one more", "https://a.com", None)
                .map(|_| ())
                .map_err(text)
        })
        .unwrap_err();
    assert!(err.contains("full"), "{err}");
    // a second profile has room; six panes at most; eight profiles at most
    let (_, w) = st
        .mutate(&nothing, |w| w.add_profile("Two").map(|_| ()).map_err(text))
        .unwrap();
    assert_eq!(w.profiles.len(), 2);
    for _ in 0..6 {
        st.mutate(&nothing, |w| w.add_profile("").map(|_| ()).map_err(text))
            .unwrap();
    }
    let err = st
        .mutate(&nothing, |w| {
            w.add_profile("too many").map(|_| ()).map_err(text)
        })
        .unwrap_err();
    assert!(err.contains("8"), "{err}");
}

#[test]
fn removing_a_profile_names_the_sessions_whose_data_must_go() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let first = first_profile(&st);
    let ((profile, ids), _) = st
        .mutate(&nothing, |w| {
            let p = w.add_profile("Work").map_err(text)?;
            let a = w.add_isolated("a", "https://a.com", None).map_err(text)?;
            let b = w.add_isolated("b", "https://b.com", None).map_err(text)?;
            Ok((p.id, vec![a.id, b.id]))
        })
        .unwrap();
    let (mut gone, w) = st
        .mutate(&nothing, |w| w.remove_profile(&profile).map_err(text))
        .unwrap();
    gone.sort();
    let mut want = ids.clone();
    want.sort();
    assert_eq!(gone, want);
    assert_eq!(w.active_profile, first);
    assert!(w.isolated.is_empty());
    // the first interface's saved logins are keyed by these ids: a removed session is not found again
    assert_eq!(st.has_session(&ids[0]), Ok(false));
    let err = st
        .mutate(&nothing, |w| w.remove_profile(&first).map_err(text))
        .unwrap_err();
    assert!(err.contains("last profile"), "{err}");
}

#[test]
fn a_removed_session_is_not_found_so_its_page_cannot_be_recreated() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let (id, _) = st
        .mutate(&nothing, |w| {
            w.add_isolated("a", "https://a.com", None)
                .map(|s| s.id)
                .map_err(text)
        })
        .unwrap();
    assert_eq!(st.has_session(&id), Ok(true));
    let (removed, _) = st.mutate(&nothing, |w| Ok(w.remove_isolated(&id))).unwrap();
    assert!(removed);
    assert_eq!(st.has_session(&id), Ok(false));
    let (again, _) = st.mutate(&nothing, |w| Ok(w.remove_isolated(&id))).unwrap();
    assert!(!again, "removing twice wipes nothing twice");
}

// ---- bringing over what older interfaces kept ----

#[test]
fn the_older_interfaces_data_is_imported_once() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let asked = AtomicUsize::new(0);
    let legacy = || {
        asked.fetch_add(1, Ordering::SeqCst);
        Workspace::from_m1_json(
            &json!({ "tabs": [{ "id": "p1", "kind": "web", "url": "https://board.example.com", "title": "Board" }] })
                .to_string(),
        )
    };
    let (_, w) = st.mutate(&legacy, |_| Ok(())).unwrap();
    assert_eq!(w.tabs[0].url, "https://board.example.com");
    st.mutate(&legacy, |w| {
        w.open_tab("https://b.com", false, None)
            .map(|_| ())
            .map_err(text)
    })
    .unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked once while running");

    // ... and not again after a lock or a restart
    st.flush_and_forget();
    let again = state(d.path(), &keys);
    let (_, w) = again.mutate(&legacy, |_| Ok(())).unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked once ever");
    assert_eq!(w.tabs.len(), 2);
}

#[test]
fn with_nothing_to_import_the_question_is_still_asked_only_once() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let asked = AtomicUsize::new(0);
    let legacy = || {
        asked.fetch_add(1, Ordering::SeqCst);
        None
    };
    st.mutate(&legacy, |_| Ok(())).unwrap();
    st.mutate(&legacy, |_| Ok(())).unwrap();
    st.flush_and_forget();
    state(d.path(), &keys).mutate(&legacy, |_| Ok(())).unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn nothing_is_imported_while_locked() {
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    keys.set_open(false);
    let st = state(d.path(), &keys);
    let asked = AtomicUsize::new(0);
    let legacy = || {
        asked.fetch_add(1, Ordering::SeqCst);
        None
    };
    assert_eq!(st.mutate(&legacy, |_| Ok(())).unwrap_err(), "locked");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn the_interfaces_workspace_with_its_sessions_keeps_the_same_ids() {
    // The stand-in saved ids like these. A session's id names its profile and its saved logins, so
    // importing must not change it or the session would lose its logins.
    let d = tempfile::tempdir().unwrap();
    let keys = TestKeys::new(d.path());
    let st = state(d.path(), &keys);
    let raw = r##"{"tabs":[{"id":"k3j9x0ab","url":"https://a.com","title":"A"}],"activeTab":"k3j9x0ab",
        "isolated":[{"id":"q1w2e3r4","name":"Claude","url":"https://claude.ai/new","color":"#d4a27f","profileId":"zz11"}],
        "profiles":[{"id":"zz11","name":"Profile 1"}],"activeProfile":"zz11","panes":["q1w2e3r4"],"weights":{}}"##;
    let legacy = || Workspace::from_interface_json(raw);
    let (_, w) = st.mutate(&legacy, |_| Ok(())).unwrap();
    assert_eq!(w.isolated[0].id, "q1w2e3r4");
    assert_eq!(w.panes, vec!["q1w2e3r4".to_string()]);
    assert_eq!(st.has_session("q1w2e3r4"), Ok(true));
    assert!(
        profile_bytes("q1w2e3r4").is_some(),
        "its id can name a profile"
    );
}

#[test]
fn input_that_is_too_long_is_refused() {
    assert!(check_len(&"a".repeat(MAX_INPUT)).is_ok());
    assert!(check_len(&"a".repeat(MAX_INPUT + 1)).is_err());
}
