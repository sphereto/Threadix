use super::*;

#[test]
fn web_pages_and_blank_are_allowed() {
    for raw in [
        "https://example.com/a?b=1#c",
        "http://localhost:1420/",
        "HTTPS://EXAMPLE.COM",
        "about:blank",
    ] {
        assert!(web_url(raw).is_ok(), "{raw} should load");
    }
}

#[test]
fn local_and_script_schemes_are_refused() {
    for raw in [
        "file:///C:/Windows/win.ini",
        "javascript:alert(1)",
        "data:text/html,hi",
        "blob:https://example.com/id",
        "about:config",
        "ms-settings:privacy",
        "threadix://settings",
        "tauri://localhost",
    ] {
        let err = web_url(raw).expect_err(raw);
        assert!(err.starts_with("unsupported scheme"), "{raw}: {err}");
    }
}

#[test]
fn text_that_is_not_a_url_is_refused() {
    for raw in ["", "example.com", "http://"] {
        let err = web_url(raw).expect_err(raw);
        assert!(err.starts_with("bad url"), "{raw:?}: {err}");
    }
}

/// The UI sends camelCase; a renamed field would only fail at run time.
#[test]
fn view_arguments_match_what_the_ui_sends() {
    let json = json!({ "label": "tab-1", "url": "https://example.com", "x": 0, "y": 80.5,
                       "w": 800, "h": 600, "visible": true });
    let create: ViewCreate = serde_json::from_value(json.clone()).unwrap();
    assert_eq!((create.label.as_str(), create.y), ("tab-1", 80.5));
    let rect: ViewRect = serde_json::from_value(json).unwrap();
    assert!(rect.visible && rect.w == 800.0 && rect.h == 600.0 && rect.x == 0.0);
}
