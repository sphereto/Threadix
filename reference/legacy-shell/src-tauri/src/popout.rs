//! Popouts (menu, downloads, settings) are small child webviews that load the interface at
//! `#/popout/<kind>`. A real webview is the only thing that can draw *above* the native page
//! webviews, which would hide an ordinary HTML overlay. At most one is open at a time.

use std::time::{Duration, Instant};
use tauri::{
    webview::WebviewBuilder, AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl,
};

pub const LABEL: &str = "popout";
pub const KINDS: [&str; 3] = ["menu", "downloads", "settings"];
const WIDTH: f64 = 380.0;
const MAX_HEIGHT: f64 = 440.0;
const MIN_HEIGHT: f64 = 160.0;
const MARGIN: f64 = 12.0;
/// Title bar (44) + toolbar (52): popouts hang just below it unless the interface says otherwise.
pub const DEFAULT_CHROME_HEIGHT: f64 = 96.0;
/// Clicking a toolbar button blurs the popout first, which closes it. A reopen within this window
/// is that same click, not a new request.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Guard {
    last_closed: Option<(String, Instant)>,
}

impl Guard {
    pub fn closed(&mut self, kind: &str, now: Instant) {
        self.last_closed = Some((kind.to_string(), now));
    }

    /// True if `kind` was closed so recently that opening it now would be the same click.
    pub fn just_closed(&self, kind: &str, now: Instant) -> bool {
        self.last_closed
            .as_ref()
            .is_some_and(|(k, at)| k == kind && now.duration_since(*at) < REOPEN_GUARD)
    }
}

#[derive(Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Top-right corner, under the toolbar, never bigger than the window.
pub fn place(window_w: f64, window_h: f64, chrome_height: f64) -> Rect {
    let y = (chrome_height - 4.0).max(0.0);
    let h = MAX_HEIGHT.min(window_h - y - MARGIN).max(MIN_HEIGHT);
    Rect {
        x: (window_w - WIDTH - MARGIN).max(0.0),
        y,
        w: WIDTH,
        h,
    }
}

pub fn close(app: &AppHandle) {
    if let Some(webview) = app.get_webview(LABEL) {
        let _ = webview.close();
    }
}

fn err<E: ToString>(e: E) -> String {
    e.to_string()
}

/// Toggles a popout: opens it, or closes it if it is already showing.
pub fn toggle(
    app: &AppHandle,
    guard: &std::sync::Mutex<Guard>,
    kind: &str,
    chrome_height: f64,
) -> Result<(), String> {
    if !KINDS.contains(&kind) {
        return Err(format!("unknown popout: {kind}"));
    }
    let blocked = guard
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .just_closed(kind, Instant::now());
    let was_open = app.get_webview(LABEL).is_some();
    close(app);
    if was_open || blocked {
        return Ok(());
    }
    let window = app.get_window("main").ok_or("main window is missing")?;
    let size = window
        .inner_size()
        .map_err(err)?
        .to_logical::<f64>(window.scale_factor().map_err(err)?);
    let r = place(size.width, size.height, chrome_height);
    // Added last, so it is on top of every page webview.
    let webview = window
        .add_child(
            WebviewBuilder::new(
                LABEL,
                WebviewUrl::App(format!("index.html#/popout/{kind}").into()),
            ),
            LogicalPosition::new(r.x, r.y),
            LogicalSize::new(r.w, r.h),
        )
        .map_err(err)?;
    // It closes itself when it loses focus, so it has to start with it.
    webview.set_focus().map_err(err)
}

pub fn dismiss(app: &AppHandle, guard: &std::sync::Mutex<Guard>, kind: &str) {
    guard
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .closed(kind, Instant::now());
    close(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_in_the_top_right_under_the_toolbar() {
        assert_eq!(
            place(1280.0, 800.0, 96.0),
            Rect {
                x: 1280.0 - 380.0 - 12.0,
                y: 92.0,
                w: 380.0,
                h: 440.0
            }
        );
    }

    #[test]
    fn shrinks_in_a_short_window_and_never_goes_off_the_left() {
        let r = place(300.0, 400.0, 96.0);
        assert_eq!((r.x, r.h), (0.0, 296.0));
        assert_eq!(
            place(300.0, 150.0, 96.0).h,
            160.0,
            "never smaller than the minimum"
        );
    }

    #[test]
    fn the_blur_then_click_does_not_reopen() {
        let mut g = Guard::default();
        let t = Instant::now();
        assert!(!g.just_closed("menu", t));
        g.closed("menu", t);
        assert!(g.just_closed("menu", t + Duration::from_millis(100)));
        assert!(
            !g.just_closed("downloads", t + Duration::from_millis(100)),
            "a different popout is fine"
        );
        assert!(
            !g.just_closed("menu", t + Duration::from_millis(400)),
            "a real second click later is allowed"
        );
    }

    #[test]
    fn only_known_kinds_exist() {
        assert!(KINDS.contains(&"menu") && !KINDS.contains(&"admin"));
    }
}
