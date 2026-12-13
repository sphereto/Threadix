//! The only surface web pages can touch: three narrow, validated, rate-limited
//! commands. Everything the UI shows about a page (URL, title, history state)
//! is re-derived or sanitised here — a page can never spoof the address bar.
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
use tauri::{AppHandle, Manager, Webview};

use crate::{
    store::Store,
    util::{self, is_content_label, RateLimit},
};

const INIT_JS: &str = include_str!("../scripts/init.js");

/// Script injected into every web page at document-start.
pub fn init_script(app: &AppHandle, label: &str) -> String {
    let store = app.state::<Store>();
    let cfg = json!({
        "block": store.flag("blockTrackers", true),
        "gpc":   store.flag("sendDnt", true),
        "sync":  store.flag("syncScroll", false),
        "pane":  label.starts_with("pane-"),
    });
    format!("window.__TX_CFG = {cfg};\n{INIT_JS}")
}

/// Push changed privacy / sync flags into every open web view.
pub fn apply_config(app: &AppHandle) {
    let store = app.state::<Store>();
    let cfg = json!({
        "block": store.flag("blockTrackers", true),
        "gpc":   store.flag("sendDnt", true),
        "sync":  store.flag("syncScroll", false),
    });
    let js = format!("window.__tx&&window.__tx.config({cfg})");
    for (label, wv) in app.webviews() {
        if is_content_label(&label) {
            let _ = wv.eval(&js);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    title: Option<String>,
    favicon: Option<String>,
    can_back: Option<bool>,
    can_fwd: Option<bool>,
    blocked: Option<u32>,
}

#[tauri::command]
pub async fn content_report(
    app: AppHandle,
    limits: tauri::State<'_, RateLimit>,
    webview: Webview,
    report: Report,
) -> Result<(), String> {
    let label = webview.label().to_string();
    if !is_content_label(&label) || !limits.allow(&format!("r:{label}"), Duration::from_millis(80))
    {
        return Ok(());
    }
    // Never trust a page-supplied URL: ask the webview itself.
    let url = webview.url().map(|u| u.to_string()).unwrap_or_default();
    let title: String = report.title.unwrap_or_default().chars().take(300).collect();
    let favicon = report
        .favicon
        .filter(|f| f.len() < 2048)
        .and_then(|f| url::Url::parse(&f).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| u.to_string());
    util::emit_main(
        &app,
        "view://report",
        json!({
            "label": label, "url": url, "title": title, "favicon": favicon,
            "canBack": report.can_back.unwrap_or(false),
            "canFwd": report.can_fwd.unwrap_or(false),
            "blocked": report.blocked.unwrap_or(0).min(500),
        }),
    );
    Ok(())
}

fn shortcut_allowed(name: &str) -> bool {
    matches!(
        name,
        "tab.new"
            | "tab.close"
            | "tab.next"
            | "tab.prev"
            | "tab.reopen"
            | "omnibox.focus"
            | "nav.reload"
            | "nav.back"
            | "nav.forward"
            | "bookmark.toggle"
            | "page.settings"
            | "page.downloads"
            | "ws.open"
    ) || (name.len() == 12
        && name.starts_with("tab.select.")
        && name.as_bytes()[11].is_ascii_digit())
}

#[tauri::command]
pub async fn content_shortcut(
    app: AppHandle,
    limits: tauri::State<'_, RateLimit>,
    webview: Webview,
    name: String,
    url: Option<String>,
    background: Option<bool>,
) -> Result<(), String> {
    let label = webview.label().to_string();
    if !is_content_label(&label) || !limits.allow(&format!("s:{label}"), Duration::from_millis(60))
    {
        return Ok(());
    }
    if name == "link.open" {
        // A page asking for a link to open in a new tab. Only plain http(s) URLs are ever forwarded.
        let Some(url) = url
            .filter(|u| u.len() < 4096)
            .and_then(|u| url::Url::parse(&u).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
        else {
            return Ok(());
        };
        util::emit_main(
            &app,
            "view://shortcut",
            json!({ "label": label, "name": name, "url": url.as_str(), "background": background.unwrap_or(false) }),
        );
        return Ok(());
    }
    if !shortcut_allowed(&name) {
        return Ok(());
    }
    util::emit_main(
        &app,
        "view://shortcut",
        json!({ "label": label, "name": name }),
    );
    Ok(())
}

/// Mirror a scroll position onto sibling panes of the same AI workstation.
#[tauri::command]
pub async fn content_scroll(
    app: AppHandle,
    limits: tauri::State<'_, RateLimit>,
    webview: Webview,
    ratio: f64,
) -> Result<(), String> {
    let label = webview.label().to_string();
    if !label.starts_with("pane-")
        || !is_content_label(&label)
        || !limits.allow(&format!("c:{label}"), Duration::from_millis(12))
    {
        return Ok(());
    }
    // Isolated sessions (`pane-iso-<id>`) never follow each other: see `workspace::scroll_peers`.
    let peers = crate::workspace::scroll_peers(&label, app.webviews().keys().map(String::as_str));
    if peers.is_empty() {
        return Ok(());
    }
    let ratio = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let js = format!("window.__tx&&window.__tx.scrollTo({ratio})");
    for other in peers {
        if let Some(wv) = app.get_webview(&other) {
            let _ = wv.eval(&js);
        }
    }
    Ok(())
}
