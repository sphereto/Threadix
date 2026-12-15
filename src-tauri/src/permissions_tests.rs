use super::*;

#[test]
fn an_origin_is_scheme_host_and_port_in_lower_case() {
    assert_eq!(
        origin_of("https://Example.COM/a/b?c=1#d").as_deref(),
        Some("https://example.com")
    );
    assert_eq!(
        origin_of("http://example.com:8080/x").as_deref(),
        Some("http://example.com:8080")
    );
    assert_eq!(
        origin_of("https://example.com:443/").as_deref(),
        Some("https://example.com")
    );
    assert_ne!(
        origin_of("http://example.com"),
        origin_of("https://example.com")
    );
    for bad in [
        "file:///C:/x",
        "data:text/html,hi",
        "javascript:1",
        "threadix://x",
        "about:blank",
        "nonsense",
    ] {
        assert_eq!(origin_of(bad), None, "{bad}");
    }
}

#[test]
fn only_https_and_this_computer_count_as_secure() {
    assert!(secure("https://example.com"));
    assert!(secure("http://localhost:3000"));
    assert!(secure("http://127.0.0.1:8080"));
    assert!(!secure("http://example.com"));
    assert!(!secure("http://localhost.evil.example"));
    assert!(!secure("garbage"));
}

#[test]
fn the_sensitive_kinds_are_asked_about_on_secure_sites() {
    for kind in [
        Kind::Camera,
        Kind::Microphone,
        Kind::Geolocation,
        Kind::Notifications,
        Kind::Clipboard,
    ] {
        assert_eq!(verdict(kind, true, None), Verdict::Ask, "{kind:?}");
    }
}

#[test]
fn a_remembered_choice_is_followed_without_asking() {
    for kind in [Kind::Camera, Kind::Notifications, Kind::Clipboard] {
        assert_eq!(verdict(kind, true, Some(Decision::Allow)), Verdict::Allow);
        assert_eq!(verdict(kind, true, Some(Decision::Deny)), Verdict::Deny);
    }
}

#[test]
fn the_sensitive_kinds_are_denied_on_sites_that_are_not_secure_even_if_remembered() {
    for kind in [
        Kind::Camera,
        Kind::Microphone,
        Kind::Geolocation,
        Kind::Clipboard,
    ] {
        assert_eq!(verdict(kind, false, None), Verdict::Deny);
        assert_eq!(verdict(kind, false, Some(Decision::Allow)), Verdict::Deny);
    }
}

#[test]
fn autoplay_is_allowed_unless_the_site_was_blocked() {
    assert_eq!(verdict(Kind::Autoplay, true, None), Verdict::Allow);
    assert_eq!(verdict(Kind::Autoplay, false, None), Verdict::Allow);
    assert_eq!(
        verdict(Kind::Autoplay, true, Some(Decision::Deny)),
        Verdict::Deny
    );
}

#[test]
fn anything_else_the_engine_asks_for_is_denied() {
    assert_eq!(verdict(Kind::Other, true, None), Verdict::Deny);
    assert_eq!(
        verdict(Kind::Other, true, Some(Decision::Allow)),
        Verdict::Deny
    );
}

#[test]
fn kinds_round_trip_by_name_and_other_cannot_be_chosen() {
    for name in [
        "camera",
        "microphone",
        "geolocation",
        "notifications",
        "clipboard",
        "autoplay",
    ] {
        assert_eq!(Kind::from_name(name).unwrap().name(), name);
    }
    assert_eq!(Kind::from_name("other"), None);
    assert_eq!(Kind::from_name("sensors"), None);
}

#[test]
fn choices_are_remembered_per_site_and_per_kind() {
    let mut book = Book::default();
    book.set("https://a.example", Kind::Camera, Some(Decision::Allow))
        .unwrap();
    book.set("https://a.example", Kind::Microphone, Some(Decision::Deny))
        .unwrap();
    book.set("https://b.example", Kind::Camera, Some(Decision::Deny))
        .unwrap();
    assert_eq!(
        book.get("https://a.example", Kind::Camera),
        Some(Decision::Allow)
    );
    assert_eq!(
        book.get("https://a.example", Kind::Microphone),
        Some(Decision::Deny)
    );
    assert_eq!(
        book.get("https://b.example", Kind::Camera),
        Some(Decision::Deny)
    );
    assert_eq!(book.get("https://b.example", Kind::Microphone), None);
    assert_eq!(book.get("https://c.example", Kind::Camera), None);
    // The same host on another scheme or port is another site.
    assert_eq!(book.get("http://a.example", Kind::Camera), None);
    assert_eq!(book.list().len(), 3);
}

#[test]
fn a_choice_can_be_forgotten_one_site_or_all() {
    let mut book = Book::default();
    book.set("https://a.example", Kind::Camera, Some(Decision::Allow))
        .unwrap();
    book.set("https://a.example", Kind::Microphone, Some(Decision::Allow))
        .unwrap();
    book.set("https://b.example", Kind::Camera, Some(Decision::Allow))
        .unwrap();
    book.set("https://a.example", Kind::Camera, None).unwrap();
    assert_eq!(book.get("https://a.example", Kind::Camera), None);
    assert_eq!(
        book.get("https://a.example", Kind::Microphone),
        Some(Decision::Allow)
    );
    book.reset(Some("https://a.example"));
    assert_eq!(book.list().len(), 1);
    book.reset(None);
    assert!(book.list().is_empty());
    // Forgetting what was never there is fine.
    book.set("https://zz.example", Kind::Camera, None).unwrap();
    book.reset(Some("https://zz.example"));
}

#[test]
fn only_real_sites_and_real_kinds_are_remembered() {
    let mut book = Book::default();
    assert!(
        book.set("example.com", Kind::Camera, Some(Decision::Allow))
            .is_err(),
        "no scheme"
    );
    assert!(
        book.set(
            "https://example.com/path",
            Kind::Camera,
            Some(Decision::Allow)
        )
        .is_err(),
        "not an origin"
    );
    assert!(
        book.set("https://EXAMPLE.com", Kind::Camera, Some(Decision::Allow))
            .is_err(),
        "not normalised"
    );
    assert!(book
        .set("file:///C:/x", Kind::Camera, Some(Decision::Allow))
        .is_err());
    assert!(book
        .set("https://example.com", Kind::Other, Some(Decision::Allow))
        .is_err());
    assert!(book.list().is_empty());
}

#[test]
fn the_book_is_limited_and_never_drops_older_choices_to_make_room() {
    let mut book = Book::default();
    for i in 0..MAX_SITES {
        book.set(
            &format!("https://site{i}.example"),
            Kind::Camera,
            Some(Decision::Allow),
        )
        .unwrap();
    }
    assert!(book
        .set(
            "https://onemore.example",
            Kind::Camera,
            Some(Decision::Allow)
        )
        .is_err());
    // A site that is already there can still change.
    book.set("https://site0.example", Kind::Camera, Some(Decision::Deny))
        .unwrap();
    book.set(
        "https://site0.example",
        Kind::Microphone,
        Some(Decision::Allow),
    )
    .unwrap();
    assert_eq!(book.list().len(), MAX_SITES + 1);
}

#[test]
fn the_book_survives_storing_and_reading_back() {
    let mut book = Book::default();
    book.set("https://a.example", Kind::Geolocation, Some(Decision::Deny))
        .unwrap();
    book.set("http://localhost:3000", Kind::Camera, Some(Decision::Allow))
        .unwrap();
    let again = Book::parse(&book.to_json());
    assert_eq!(again.list(), book.list());
}

#[test]
fn a_damaged_or_tampered_book_is_cleaned_not_trusted() {
    assert!(Book::parse("not json").list().is_empty());
    assert!(Book::parse("").list().is_empty());
    assert!(Book::parse("[1,2,3]").list().is_empty());
    let text = r#"{
        "https://ok.example": {"camera": "allow", "sensors": "allow", "microphone": "maybe", "other": "allow"},
        "not a site": {"camera": "allow"},
        "file:///C:/x": {"camera": "allow"},
        "https://empty.example": {}
    }"#;
    let book = Book::parse(text);
    assert_eq!(
        book.list(),
        [Entry {
            origin: "https://ok.example".into(),
            kind: "camera".into(),
            decision: "allow".into()
        }]
    );
}

#[test]
fn waiting_requests_get_numbers_and_can_be_taken_once() {
    let p = Pending::default();
    let a = p.add("tab-1", "https://a.example", Kind::Camera).unwrap();
    let b = p
        .add("tab-2", "https://b.example", Kind::Microphone)
        .unwrap();
    assert_ne!(a.id, b.id);
    assert_eq!(p.take(a.id), Some(a.clone()));
    assert_eq!(p.take(a.id), None, "answered once");
    assert_eq!(p.take(9999), None);
    assert_eq!(p.take(b.id).unwrap().kind, Kind::Microphone);
}

#[test]
fn a_page_cannot_pile_up_requests() {
    let p = Pending::default();
    for _ in 0..MAX_WAITING {
        assert!(p.add("tab-1", "https://a.example", Kind::Camera).is_some());
    }
    assert!(p.add("tab-1", "https://a.example", Kind::Camera).is_none());
    // Room again once one is answered.
    let first = p.take_all();
    assert_eq!(first.len(), MAX_WAITING);
    assert!(p.add("tab-1", "https://a.example", Kind::Camera).is_some());
}

#[test]
fn leaving_a_page_ends_only_its_own_requests() {
    let p = Pending::default();
    p.add("tab-1", "https://a.example", Kind::Camera).unwrap();
    p.add("tab-1", "https://a.example", Kind::Microphone)
        .unwrap();
    let other = p.add("tab-2", "https://b.example", Kind::Camera).unwrap();
    let gone = p.take_label("tab-1");
    assert_eq!(gone.len(), 2);
    assert!(gone.iter().all(|w| w.label == "tab-1"));
    assert_eq!(p.take_label("tab-1").len(), 0);
    assert_eq!(p.take(other.id).unwrap().label, "tab-2");
}

#[test]
fn locking_ends_every_waiting_request() {
    let p = Pending::default();
    p.add("tab-1", "https://a.example", Kind::Camera).unwrap();
    p.add("tab-2", "https://b.example", Kind::Geolocation)
        .unwrap();
    assert_eq!(p.take_all().len(), 2);
    assert!(p.take_all().is_empty());
}
