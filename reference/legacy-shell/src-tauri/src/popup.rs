//! Pages asking for a new window (`window.open`, `target="_blank"`, sign-in pop-ups).
//! A small portrait window, centred over Threadix. It shares the opener's browser data, so a
//! "Continue with Google" sign-in can finish and hand its result back to the page that opened it.

use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{
    webview::{NewWindowFeatures, NewWindowResponse},
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, Wry,
};

const PORTRAIT: (f64, f64) = (430.0, 780.0);
static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn route(app: &AppHandle, url: Url, features: NewWindowFeatures) -> NewWindowResponse<Wry> {
    match url.scheme() {
        // `window.open()` starts on about:blank and navigates afterwards, so it always needs a window.
        "about" | "http" | "https" => open(app, features),
        "mailto" | "tel" => {
            let _ = webbrowser::open(url.as_str());
            NewWindowResponse::Deny
        }
        _ => NewWindowResponse::Deny,
    }
}

fn open(app: &AppHandle, features: NewWindowFeatures) -> NewWindowResponse<Wry> {
    let label = format!("popup-{}", COUNTER.fetch_add(1, Ordering::SeqCst));
    let (w, h) = PORTRAIT;
    let mut builder = WebviewWindowBuilder::new(
        app,
        &label,
        WebviewUrl::External("about:blank".parse().expect("valid url")),
    )
    .window_features(features)
    .inner_size(w, h)
    .min_inner_size(320.0, 420.0)
    .title("Threadix")
    .always_on_top(true)
    .focused(true)
    .on_document_title_changed(|win, title| {
        let _ = win.set_title(&title);
    });
    builder = match app.get_window("main") {
        Some(main) => match (
            main.outer_position(),
            main.outer_size(),
            main.scale_factor(),
        ) {
            (Ok(p), Ok(s), Ok(f)) => {
                let cx = (f64::from(p.x) + f64::from(s.width) / 2.0) / f;
                let cy = (f64::from(p.y) + f64::from(s.height) / 2.0) / f;
                builder.position((cx - w / 2.0).max(0.0), (cy - h / 2.0).max(0.0))
            }
            _ => builder.center(),
        },
        None => builder.center(),
    };
    match builder.build() {
        Ok(window) => NewWindowResponse::Create { window },
        Err(_) => NewWindowResponse::Deny,
    }
}

/// Lock and exit must not leave a signed-in window behind.
pub fn close_all(app: &AppHandle) {
    for (label, w) in app.webview_windows() {
        if label.starts_with("popup-") {
            let _ = w.close();
        }
    }
}
