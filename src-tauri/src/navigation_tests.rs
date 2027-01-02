use super::*;

fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn a_page_may_go_to_web_addresses_and_hand_mail_and_phone_links_to_the_system() {
    for ok in [
        "https://example.com/a",
        "http://example.com",
        "about:blank",
        "blob:https://example.com/x",
    ] {
        assert_eq!(navigation(&u(ok)), Navigation::Allow, "{ok}");
    }
    for external in ["mailto:a@example.com", "tel:+123", "sms:+123"] {
        assert_eq!(navigation(&u(external)), Navigation::External, "{external}");
    }
}

#[test]
fn a_page_cannot_navigate_to_files_the_app_or_scripts() {
    for bad in [
        "file:///C:/Windows/win.ini",
        "javascript:alert(1)",
        "threadix://settings",
        "tauri://localhost/",
        "ms-msdt:/id",
        "ftp://example.com/a",
        "chrome://settings",
    ] {
        assert_eq!(navigation(&u(bad)), Navigation::Block, "{bad}");
    }
}

#[test]
fn a_plain_window_open_becomes_a_tab() {
    assert_eq!(
        new_window(&u("https://example.com/page"), false),
        NewWindow::Tab
    );
    assert_eq!(new_window(&u("http://example.com/"), false), NewWindow::Tab);
}

#[test]
fn a_window_open_with_a_size_stays_a_popup() {
    assert_eq!(
        new_window(&u("https://example.com/share"), true),
        NewWindow::Popup
    );
}

#[test]
fn common_sign_in_pages_stay_popups_even_without_a_size() {
    for sign_in in [
        "https://accounts.google.com/o/oauth2/v2/auth?client_id=1",
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        "https://appleid.apple.com/auth/authorize?x=1",
        "https://github.com/login/oauth/authorize?client_id=1",
        "https://www.facebook.com/dialog/oauth?client_id=1",
        "https://tenant.auth0.com/authorize?x=1",
        "https://dev-1.okta.com/oauth2/default/v1/authorize",
        "https://www.paypal.com/checkoutnow?token=1",
        "https://example.com/oauth/start?client_id=1",
    ] {
        assert!(is_sign_in(&u(sign_in)), "{sign_in}");
        assert_eq!(
            new_window(&u(sign_in), false),
            NewWindow::Popup,
            "{sign_in}"
        );
    }
}

#[test]
fn a_look_alike_host_or_a_provider_name_in_the_query_is_not_a_sign_in_page() {
    for not in [
        "https://evil.example/?next=accounts.google.com",
        "https://accounts.google.com.evil.example/",
        "https://notpaypal.com/",
        "https://example.com/blog/post",
        "https://example.com/news?q=oauth",
        // about signing in, not a sign-in
        "https://docs.example.com/oauth/guide",
        "https://docs.stripe.com/payments",
        "https://auth0.com/docs/get-started",
        "https://www.paypal.com/help",
    ] {
        assert!(!is_sign_in(&u(not)), "{not}");
        assert_eq!(new_window(&u(not), false), NewWindow::Tab, "{not}");
    }
}

#[test]
fn a_document_the_page_made_opens_beside_it() {
    let invoice = u("blob:https://shop.example/1234");
    assert_eq!(new_window(&invoice, false), NewWindow::Popup);
    assert_eq!(new_window(&u("blob:null/1234"), false), NewWindow::Deny);
}

#[test]
fn only_web_addresses_may_open_a_window_at_all() {
    for bad in [
        "javascript:alert(1)",
        "file:///C:/x",
        "data:text/html,hi",
        "mailto:a@b.c",
        "threadix://x",
    ] {
        assert_eq!(new_window(&u(bad), true), NewWindow::Deny, "{bad}");
        assert_eq!(new_window(&u(bad), false), NewWindow::Deny, "{bad}");
    }
}

#[test]
fn app_links_are_offered_to_windows_and_unknown_ones_are_not() {
    for a in [
        "zoommtg://zoom.us/join",
        "msteams:/l/x",
        "slack://open",
        "magnet:?xt=1",
    ] {
        assert_eq!(
            navigation(&Url::parse(a).unwrap()),
            Navigation::External,
            "{a}"
        );
    }
    assert_eq!(
        navigation(&Url::parse("ms-msdt:/id").unwrap()),
        Navigation::Block
    );
}

#[test]
fn a_blank_window_waits_for_its_address() {
    assert_eq!(new_window(&u("about:blank"), false), NewWindow::Blank);
    assert_eq!(new_window(&u("about:blank"), true), NewWindow::Popup);
    assert_eq!(new_window(&u("about:config"), false), NewWindow::Deny);
}

#[test]
fn a_blank_window_sent_to_a_site_becomes_a_tab() {
    for (address, step) in [
        ("about:blank", BlankStep::Wait),
        ("https://example.com/article", BlankStep::Tab),
        ("https://www.google.com/url?q=https://a.com", BlankStep::Tab),
        ("https://accounts.google.com/o/oauth2/auth", BlankStep::Show),
        ("blob:https://example.com/1234", BlankStep::Show),
        ("mailto:a@b.c", BlankStep::External),
        ("file:///C:/x", BlankStep::Refuse),
        ("javascript:alert(1)", BlankStep::Refuse),
    ] {
        assert_eq!(blank_step(&u(address)), step, "{address}");
    }
}
