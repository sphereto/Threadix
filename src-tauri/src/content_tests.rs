use super::*;

fn report(title: Option<&str>, favicon: Option<&str>, blocked: Option<u32>) -> Report {
    Report {
        title: title.map(str::to_string),
        favicon: favicon.map(str::to_string),
        can_back: Some(true),
        can_fwd: None,
        blocked,
    }
}

#[test]
fn a_call_without_the_right_token_is_refused() {
    let t = Tokens::default();
    let mine = t.issue("tab-1");
    assert!(t.check("tab-1", Some(&mine)));
    assert!(!t.check("tab-1", None), "no token");
    assert!(!t.check("tab-1", Some("")), "empty token");
    assert!(!t.check("tab-1", Some("0000")), "wrong token");
    assert!(!t.check("tab-1", Some(&format!("{mine}0"))), "too long");
    assert!(
        !t.check("tab-1", Some(&mine[..mine.len() - 1])),
        "too short"
    );
}

#[test]
fn a_view_never_accepts_another_views_token() {
    let t = Tokens::default();
    let a = t.issue("tab-1");
    let b = t.issue("pane-2");
    assert_ne!(a, b);
    assert!(t.check("pane-2", Some(&b)));
    assert!(!t.check("pane-2", Some(&a)));
    assert!(!t.check("tab-1", Some(&b)));
}

#[test]
fn a_view_nobody_issued_a_token_to_accepts_nothing() {
    let t = Tokens::default();
    assert!(!t.check("tab-9", Some("anything")));
    assert!(!t.check("tab-9", Some("")));
}

#[test]
fn a_view_made_again_gets_a_new_token_and_the_old_one_stops_working() {
    let t = Tokens::default();
    let first = t.issue("tab-1");
    let second = t.issue("tab-1");
    assert_ne!(first, second);
    assert!(!t.check("tab-1", Some(&first)));
    assert!(t.check("tab-1", Some(&second)));
}

#[test]
fn tokens_are_long_random_and_never_repeat() {
    let t = Tokens::default();
    let all: std::collections::HashSet<String> =
        (0..50).map(|i| t.issue(&format!("tab-{i}"))).collect();
    assert_eq!(all.len(), 50);
    assert!(all
        .iter()
        .all(|x| x.len() == 64 && x.bytes().all(|b| b.is_ascii_hexdigit())));
}

#[test]
fn comparison_checks_every_byte() {
    assert!(same("abc", "abc"));
    assert!(!same("abc", "abd"));
    assert!(!same("abc", "ab"));
    assert!(same("", ""));
}

#[test]
fn a_report_is_shortened_and_filtered() {
    let long = "x".repeat(1000);
    let c = clean_report(report(
        Some(&long),
        Some("https://example.com/f.ico"),
        Some(9999),
    ));
    assert_eq!(c.title.chars().count(), 300);
    assert_eq!(c.favicon.as_deref(), Some("https://example.com/f.ico"));
    assert_eq!(c.blocked, 500);
    assert!(c.can_back && !c.can_fwd);
}

#[test]
fn a_favicon_must_be_a_short_web_address() {
    for bad in [
        "javascript:alert(1)",
        "data:image/png;base64,AAAA",
        "file:///C:/x.ico",
        "not a url",
    ] {
        assert_eq!(
            clean_report(report(None, Some(bad), None)).favicon,
            None,
            "{bad}"
        );
    }
    let huge = format!("https://example.com/{}", "a".repeat(3000));
    assert_eq!(clean_report(report(None, Some(&huge), None)).favicon, None);
    assert_eq!(clean_report(report(None, None, None)).title, "");
}

#[test]
fn only_plain_web_links_may_be_opened_as_tabs() {
    assert!(link_url(Some("https://example.com/a".into())).is_some());
    assert!(link_url(Some("http://example.com".into())).is_some());
    for bad in [
        "javascript:alert(1)",
        "file:///C:/x",
        "mailto:a@b.c",
        "threadix://settings",
        "no url",
    ] {
        assert!(link_url(Some(bad.into())).is_none(), "{bad}");
    }
    assert!(link_url(None).is_none());
    assert!(link_url(Some(format!("https://example.com/{}", "a".repeat(5000)))).is_none());
}

#[test]
fn only_known_shortcuts_pass() {
    for ok in [
        "tab.new",
        "tab.close",
        "tab.move.next",
        "nav.reload",
        "nav.stop",
        "find.next",
        "devtools",
        "print",
        "page.settings",
        "tab.select.1",
        "tab.select.9",
        "ws.open",
    ] {
        assert!(shortcut_allowed(ok), "{ok}");
    }
    for bad in [
        "",
        "tab.select.",
        "tab.select.12",
        "tab.select.x",
        "tab.new.held",
        "app.quit",
        "quit",
        "link.open",
        "settings.write",
        "TAB.NEW",
    ] {
        assert!(!shortcut_allowed(bad), "{bad}");
    }
}

#[test]
fn the_shortcut_table_is_whole_and_consistent() {
    let table = shortcut_table();
    let keys = table["keys"].as_object().expect("the table has keys");
    assert!(keys.len() > 40, "the table did not load");
    let commands: std::collections::HashSet<&str> =
        keys.values().filter_map(|c| c.as_str()).collect();
    // every key is written the one way the app and pages build it: modifiers in order, then one lower-case key
    for combo in keys.keys() {
        let mut rest = combo.as_str();
        for m in ["ctrl+", "alt+", "shift+"] {
            rest = rest.strip_prefix(m).unwrap_or(rest);
        }
        assert!(
            !rest.is_empty() && rest == rest.to_lowercase() && !rest.contains(' '),
            "{combo}"
        );
    }
    // the lists name commands that exist
    for list in ["reserved", "repeat", "observe"] {
        for cmd in table[list].as_array().expect(list) {
            assert!(commands.contains(cmd.as_str().unwrap()), "{list}: {cmd}");
        }
    }
    // Chrome never repeats these when held, and never lets a page take them
    for cmd in [
        "tab.new",
        "tab.close",
        "tab.reopen",
        "nav.reload",
        "zoom.in",
    ] {
        assert!(
            !table["repeat"].as_array().unwrap().iter().any(|c| c == cmd),
            "{cmd} must not repeat"
        );
    }
    for cmd in ["tab.new", "tab.close", "tab.reopen", "tab.next", "tab.prev"] {
        assert!(
            table["reserved"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c == cmd),
            "{cmd} is reserved"
        );
    }
    // pages may send only what the table maps
    for cmd in &commands {
        assert!(shortcut_allowed(cmd), "{cmd}");
    }
}

#[test]
fn a_scroll_position_is_kept_between_zero_and_one() {
    assert_eq!(clamp_ratio(0.5), 0.5);
    assert_eq!(clamp_ratio(-3.0), 0.0);
    assert_eq!(clamp_ratio(7.0), 1.0);
    assert_eq!(clamp_ratio(f64::NAN), 0.0);
    assert_eq!(clamp_ratio(f64::INFINITY), 0.0);
}
