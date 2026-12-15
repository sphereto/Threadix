use super::*;

const PAGE: &str = "https://news.example/story";

#[test]
fn the_list_is_read_without_comments_blanks_or_repeats() {
    let h = hosts();
    assert!(
        h.len() >= 70,
        "the list should not shrink by accident: {}",
        h.len()
    );
    assert!(h
        .iter()
        .all(|x| !x.starts_with('#') && !x.is_empty() && *x == x.trim()));
    let unique: HashSet<_> = h.iter().collect();
    assert_eq!(unique.len(), h.len());
    for known in [
        "doubleclick.net",
        "google-analytics.com",
        "googletagmanager.com",
        "hotjar.com",
        "criteo.com",
    ] {
        assert!(h.contains(&known), "{known}");
    }
}

#[test]
fn a_host_and_its_subdomains_match_but_look_alikes_do_not() {
    assert!(host_blocked("doubleclick.net"));
    assert!(host_blocked("stats.g.doubleclick.net"));
    assert!(host_blocked("STATS.DoubleClick.NET"));
    assert!(host_blocked("doubleclick.net."));
    assert!(!host_blocked("notdoubleclick.net"));
    assert!(!host_blocked("doubleclick.net.evil.example"));
    assert!(!host_blocked("example.com"));
    assert!(!host_blocked("net"));
    assert!(!host_blocked(""));
}

#[test]
fn the_site_of_a_host_is_what_one_party_owns() {
    assert_eq!(site_of("www.example.com"), "example.com");
    assert_eq!(site_of("a.b.example.com"), "example.com");
    assert_eq!(site_of("example.com"), "example.com");
    assert_eq!(site_of("localhost"), "localhost");
    assert_eq!(site_of("www.bbc.co.uk"), "bbc.co.uk");
    assert_eq!(site_of("shop.example.com.au"), "example.com.au");
    assert_eq!(site_of("WWW.Example.COM."), "example.com");
    // A real second-level name under a longer ending is not special.
    assert_eq!(site_of("a.co.example.com"), "example.com");
}

#[test]
fn third_party_requests_to_listed_hosts_are_blocked() {
    assert!(should_block(
        "https://www.google-analytics.com/collect?v=1",
        PAGE,
        true,
        false
    ));
    assert!(should_block(
        "https://stats.g.doubleclick.net/x",
        PAGE,
        true,
        false
    ));
    assert!(should_block(
        "http://static.hotjar.com/c/hotjar.js",
        PAGE,
        true,
        false
    ));
}

#[test]
fn nothing_else_is_blocked() {
    for ok in [
        "https://cdn.example.com/app.js",
        "https://fonts.gstatic.com/s/x.woff2",
        "https://api.news.example/v1/story",
        "https://notdoubleclick.net/x",
        "https://example.com/?u=doubleclick.net",
    ] {
        assert!(!should_block(ok, PAGE, true, false), "{ok}");
    }
}

#[test]
fn a_sites_own_requests_are_never_blocked_even_on_a_listed_host() {
    // Visiting a tracker's own site, or a site that shares its name with one.
    assert!(!should_block(
        "https://static.hotjar.com/a.js",
        "https://www.hotjar.com/",
        true,
        false
    ));
    assert!(!should_block(
        "https://www.google-analytics.com/a.js",
        "https://www.google-analytics.com/",
        true,
        false
    ));
    assert!(!should_block(
        "https://x.doubleclick.net/a",
        "https://doubleclick.net/",
        true,
        false
    ));
}

#[test]
fn the_switch_and_the_ai_panes_are_respected() {
    let tracker = "https://www.google-analytics.com/collect";
    assert!(
        !should_block(tracker, PAGE, false, false),
        "blocking switched off"
    );
    assert!(!should_block(tracker, PAGE, true, true), "an AI pane");
}

#[test]
fn sign_in_and_challenge_pages_are_left_alone() {
    let tracker = "https://www.google-analytics.com/collect";
    for page in [
        "https://accounts.google.com/signin",
        "https://challenges.cloudflare.com/cdn-cgi/x",
        "https://login.microsoftonline.com/common/oauth2",
        "https://appleid.apple.com/auth",
        "https://login.live.com/",
        "https://sub.accounts.google.com/x",
    ] {
        assert!(!should_block(tracker, page, true, false), "{page}");
    }
    // A look-alike is not a sign-in page.
    assert!(should_block(
        tracker,
        "https://accounts.google.com.evil.example/",
        true,
        false
    ));
}

#[test]
fn only_web_requests_are_considered() {
    for bad in [
        "data:text/plain,hi",
        "blob:https://news.example/x",
        "file:///C:/x",
        "wss://www.google-analytics.com/x",
        "garbage",
    ] {
        assert!(!should_block(bad, PAGE, true, false), "{bad}");
    }
    assert!(!should_block(
        "https://www.google-analytics.com/c",
        "about:blank",
        true,
        false
    ));
    assert!(!should_block(
        "https://www.google-analytics.com/c",
        "",
        true,
        false
    ));
}

#[test]
fn the_engines_filters_cover_each_host_and_its_subdomains_and_nothing_wider() {
    let f = filters();
    assert_eq!(f.len(), hosts().len() * 2);
    assert!(f.contains(&"*://doubleclick.net/*".to_string()));
    assert!(f.contains(&"*://*.doubleclick.net/*".to_string()));
    assert!(f
        .iter()
        .all(|x| x.starts_with("*://") && x.ends_with("/*") && x != "*://*/*"));
}

#[test]
fn blocked_requests_are_counted_and_passed_on_at_most_once_a_second() {
    let c = Counts::default();
    let t0 = Instant::now();
    assert_eq!(
        c.add("tab-1", t0),
        Some(1),
        "the first is passed on at once"
    );
    assert_eq!(c.add("tab-1", t0 + Duration::from_millis(100)), None);
    assert_eq!(c.add("tab-1", t0 + Duration::from_millis(900)), None);
    assert_eq!(
        c.add("tab-1", t0 + Duration::from_millis(1000)),
        Some(3),
        "the waiting ones go together"
    );
    assert_eq!(c.take("tab-1"), 0);
}

#[test]
fn what_is_waiting_can_be_taken_when_the_page_finishes_and_pages_count_apart() {
    let c = Counts::default();
    let t0 = Instant::now();
    c.add("tab-1", t0);
    c.add("tab-1", t0);
    c.add("tab-1", t0);
    assert_eq!(c.add("tab-2", t0), Some(1));
    assert_eq!(c.take("tab-1"), 2);
    assert_eq!(c.take("tab-1"), 0, "taken once");
    assert_eq!(c.take("tab-9"), 0);
}
