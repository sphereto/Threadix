//! The only surface web pages can touch: three narrow, validated, rate-limited
//! commands. Everything the UI shows about a page (URL, title, history state)
//! is re-derived or sanitised here — a page can never spoof the address bar.
//!
//! Each page also gets a private token (T08). Our script inside the page keeps it in a closure no
//! page script can read, and sends it with every call; a call without the right token for that page
//! is refused. So a page cannot forge a title, a history state or a shortcut by calling the
//! commands itself.
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};
use tauri::{AppHandle, Manager, Webview};

use crate::{
    persist::guard,
    store::Store,
    util::{self, is_content_label, RateLimit},
};

/// One secret per page view, made when the view is created and written into its script.
#[derive(Default)]
pub struct Tokens(Mutex<HashMap<String, String>>);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Compares without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

impl Tokens {
    /// A new secret for this view, replacing any earlier one (a view made again gets a new one).
    /// If no randomness is available the secret is empty, which nothing ever matches.
    pub fn issue(&self, label: &str) -> String {
        let token = threadix_security::crypto::random::<32>()
            .map(|b| hex(&b))
            .unwrap_or_default();
        guard(&self.0).insert(label.to_string(), token.clone());
        token
    }

    /// Whether `given` is the secret of this view. Nothing matches a view without one.
    pub fn check(&self, label: &str, given: Option<&str>) -> bool {
        let (Some(given), Some(want)) = (given, guard(&self.0).get(label).cloned()) else {
            return false;
        };
        !want.is_empty() && same(&want, given)
    }
}

const INIT_JS: &str = include_str!("../scripts/init.js");

/// The shortcut table: the one file the app (src/lib/keys.ts), pages (init.js) and this allow-list all read.
const SHORTCUTS_JSON: &str = include_str!("../../src/shortcuts.json");

pub(crate) fn shortcut_table() -> &'static serde_json::Value {
    static TABLE: OnceLock<serde_json::Value> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(SHORTCUTS_JSON).unwrap_or(serde_json::Value::Null))
}

/// Script injected into every web page at document-start.
pub fn init_script(app: &AppHandle, label: &str) -> String {
    let store = app.state::<Store>();
    let token = app.state::<Tokens>().issue(label);
    let cfg = json!({
        "token": token,
        "trackers": crate::trackers::hosts(),
        "block": store.flag("blockTrackers", true),
        "gpc":   store.flag("sendDnt", true),
        "sync":  store.flag("syncScroll", false),
        "pane":  label.starts_with("pane-"),
        // what a page needs to tell shortcuts apart; the names it may send back are checked in shortcut_allowed
        "keys": shortcut_table()["keys"].clone(),
        "reserved": shortcut_table()["reserved"].clone(),
        "repeat": shortcut_table()["repeat"].clone(),
        "observe": shortcut_table()["observe"].clone(),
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
    tokens: tauri::State<'_, Tokens>,
    webview: Webview,
    token: Option<String>,
    report: Report,
) -> Result<(), String> {
    let label = webview.label().to_string();
    if tokens.check(&label, token.as_deref()) {
        crate::page_keys::set_loading(&label, false); // its script is there to take shortcuts
    }
    if !is_content_label(&label)
        || !tokens.check(&label, token.as_deref())
        || !limits.allow(&format!("r:{label}"), Duration::from_millis(80))
    {
        return Ok(());
    }
    // Never trust a page-supplied URL: ask the webview itself.
    let url = webview.url().map(|u| u.to_string()).unwrap_or_default();
    let clean = clean_report(report);
    util::emit_main(
        &app,
        "view://report",
        json!({
            "label": label, "url": url, "title": clean.title, "favicon": clean.favicon,
            "canBack": clean.can_back,
            "canFwd": clean.can_fwd,
            "blocked": clean.blocked,
        }),
    );
    Ok(())
}

/// A report as the interface may see it.
#[derive(Debug, PartialEq)]
pub(crate) struct Clean {
    pub title: String,
    pub favicon: Option<String>,
    pub can_back: bool,
    pub can_fwd: bool,
    pub blocked: u32,
}

/// Shortens and filters what a page said about itself.
pub(crate) fn clean_report(report: Report) -> Clean {
    Clean {
        title: report.title.unwrap_or_default().chars().take(300).collect(),
        favicon: report
            .favicon
            .filter(|f| f.len() < 2048)
            .and_then(|f| url::Url::parse(&f).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .map(|u| u.to_string()),
        can_back: report.can_back.unwrap_or(false),
        can_fwd: report.can_fwd.unwrap_or(false),
        blocked: report.blocked.unwrap_or(0).min(500),
    }
}

/// A link a page asks to have opened in a new tab: only plain web addresses pass.
pub(crate) fn link_url(url: Option<String>) -> Option<url::Url> {
    url.filter(|u| u.len() < 4096)
        .and_then(|u| url::Url::parse(&u).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
}

pub(crate) fn clamp_ratio(ratio: f64) -> f64 {
    if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn shortcut_allowed(name: &str) -> bool {
    shortcut_table()["keys"]
        .as_object()
        .is_some_and(|keys| keys.values().any(|cmd| cmd.as_str() == Some(name)))
}

#[allow(clippy::too_many_arguments)] // the arguments are the command's contract with the page script
#[tauri::command]
pub async fn content_shortcut(
    app: AppHandle,
    limits: tauri::State<'_, RateLimit>,
    tokens: tauri::State<'_, Tokens>,
    webview: Webview,
    token: Option<String>,
    name: String,
    url: Option<String>,
    background: Option<bool>,
) -> Result<(), String> {
    let label = webview.label().to_string();
    if !is_content_label(&label)
        || !tokens.check(&label, token.as_deref())
        || !limits.allow(&format!("s:{label}"), Duration::from_millis(60))
    {
        return Ok(());
    }
    if name == "link.open" {
        // A page asking for a link to open in a new tab. Only plain http(s) URLs are ever forwarded.
        let Some(url) = link_url(url) else {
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
    // Escape (stop loading) is not reported by the engine, and harmless. Other systems have no proof
    // to ask for; only Windows is released.
    let pressed = !cfg!(windows)
        || name == "nav.stop"
        || crate::page_keys::take_press(&label, &name, std::time::Instant::now());
    if !pressed {
        return Ok(());
    }
    util::emit_main(
        &app,
        "view://shortcut",
        json!({ "label": label, "name": name }),
    );
    Ok(())
}

/// Mirror a scroll position onto the other open panes, if the person turned that on.
#[tauri::command]
pub async fn content_scroll(
    app: AppHandle,
    limits: tauri::State<'_, RateLimit>,
    tokens: tauri::State<'_, Tokens>,
    webview: Webview,
    token: Option<String>,
    ratio: f64,
) -> Result<(), String> {
    let label = webview.label().to_string();
    if !label.starts_with("pane-")
        || !is_content_label(&label)
        || !tokens.check(&label, token.as_deref())
        || !limits.allow(&format!("c:{label}"), Duration::from_millis(12))
    {
        return Ok(());
    }
    // The person's setting decides, not the page: see `workspace::scroll_peers`.
    if !app.state::<Store>().flag("syncScroll", false) {
        return Ok(());
    }
    let open = app
        .try_state::<crate::workspace::WorkspaceState>()
        .map(|s| s.open_panes())
        .unwrap_or_default();
    let peers = crate::workspace::scroll_peers(&label, &open);
    if peers.is_empty() {
        return Ok(());
    }
    let ratio = clamp_ratio(ratio);
    let js = format!("window.__tx&&window.__tx.scrollTo({ratio})");
    for other in peers {
        if let Some(wv) = app.get_webview(&other) {
            let _ = wv.eval(&js);
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "content_tests.rs"]
mod content_tests;
