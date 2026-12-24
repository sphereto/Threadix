use serde::Serialize;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, EventTarget};

/// The engine's switches. Every view must be given the same ones, or it fails to start. The
/// wrapper's own default also turns off SmartScreen (phishing and malware protection).
pub const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required";

/// Send an event to the UI webview and the popout overlay only. Web pages
/// loaded from the internet never receive app events.
pub fn emit_ui<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    // `EventTarget::webview` (not a bare label): the overlay is both a window and a webview named
    // "overlay", and a bare label would deliver every event twice.
    let _ = app.emit_to(EventTarget::webview("ui"), event, payload.clone());
    let _ = app.emit_to(EventTarget::webview("overlay"), event, payload);
}

/// Send an event to the main UI webview only.
pub fn emit_main<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    let _ = app.emit_to(EventTarget::webview("ui"), event, payload);
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Labels of native views that host untrusted web content.
pub fn is_content_label(label: &str) -> bool {
    (label.starts_with("tab-") || label.starts_with("pane-"))
        && label.len() <= 64
        && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Tiny per-key rate limiter, used for the commands web pages may call.
#[derive(Default)]
pub struct RateLimit(Mutex<HashMap<String, Instant>>);

impl RateLimit {
    pub fn allow(&self, key: &str, every: Duration) -> bool {
        let mut map = self.0.lock().unwrap();
        let now = Instant::now();
        match map.get(key) {
            Some(t) if now.duration_since(*t) < every => false,
            _ => {
                map.insert(key.to_string(), now);
                if map.len() > 512 {
                    map.retain(|_, t| now.duration_since(*t) < Duration::from_secs(60));
                }
                true
            }
        }
    }
}

#[cfg(test)]
#[path = "util_tests.rs"]
mod util_tests;
