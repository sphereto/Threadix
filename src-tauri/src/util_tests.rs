use super::*;

#[test]
fn tab_and_pane_labels_are_content() {
    for label in [
        "tab-ab12cd",              // M1 tab
        "pane-ab12cd-x9k2",        // M1 workstation pane
        "tab-t-3fa91c0b77d2",      // CONTRACT: tab-<tabId>, id as crates/storage makes it
        "pane-iso-s-3fa91c0b77d2", // CONTRACT: pane-iso-<id>
    ] {
        assert!(is_content_label(label), "{label} should be content");
    }
}

#[test]
fn trusted_and_malformed_labels_are_not_content() {
    for label in [
        "", "ui", "overlay", "main", "tab", "Tab-1", "xtab-1", "tab-a_b", "tab-a.b", "tab-a/b",
        "tab-a b", "tab-é", "pane-*",
    ] {
        assert!(!is_content_label(label), "{label:?} should be refused");
    }
}

#[test]
fn content_labels_are_at_most_64_bytes() {
    assert!(is_content_label(&format!("tab-{}", "a".repeat(60))));
    assert!(!is_content_label(&format!("tab-{}", "a".repeat(61))));
}

/// The web-page capability is granted by label glob; the Rust check must cover the same views.
#[test]
fn content_capability_globs_match_the_label_check() {
    let cap: serde_json::Value =
        serde_json::from_str(include_str!("../capabilities/content.json")).unwrap();
    assert_eq!(cap["webviews"], serde_json::json!(["tab-*", "pane-*"]));
}

const HOUR: Duration = Duration::from_secs(3600);

#[test]
fn rate_limit_blocks_repeats_per_key() {
    let limit = RateLimit::default();
    assert!(limit.allow("r:tab-1", HOUR));
    assert!(!limit.allow("r:tab-1", HOUR));
    assert!(limit.allow("s:tab-1", HOUR));
    assert!(limit.allow("r:tab-2", HOUR));
}

#[test]
fn rate_limit_allows_again_once_the_interval_has_passed() {
    let limit = RateLimit::default();
    assert!(limit.allow("k", Duration::ZERO));
    assert!(limit.allow("k", Duration::ZERO));
}

#[test]
fn rate_limit_forgets_stale_keys_when_it_grows() {
    let limit = RateLimit::default();
    // `Instant` cannot go back before boot; skip on a machine that has only just started.
    let Some(old) = Instant::now().checked_sub(Duration::from_secs(61)) else {
        return;
    };
    {
        let mut map = limit.0.lock().unwrap();
        for i in 0..512 {
            map.insert(format!("old-{i}"), old);
        }
    }
    assert!(limit.allow("new", HOUR));
    assert_eq!(limit.0.lock().unwrap().len(), 1);
}

#[test]
fn now_ms_is_milliseconds_since_1970() {
    // Later than 2020-01-01 and earlier than the year 2100.
    let now = now_ms();
    assert!(now > 1_577_836_800_000 && now < 4_102_444_800_000);
}
