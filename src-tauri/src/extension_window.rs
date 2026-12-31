//! An extension's own page. The engine runs extensions but has no toolbar, so the page behind an
//! extension's button would be out of reach: here it opens in a small window under the toolbar,
//! which goes away when you click elsewhere, as in Chrome. Its settings page gets a normal window.
//!
//! The window stays on the extension's own pages. Its label is in no capability, so it can call
//! none of the app's commands.

use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{
    webview::NewWindowResponse, AppHandle, Manager, PhysicalPosition, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};
use url::Url;

use crate::{extensions, util, vault};

const PREFIX: &str = "ext-";
const POPUP: &str = "ext-popup-";
const WIDTH: f64 = 400.0;
const HEIGHT: f64 = 600.0; // the tallest Chrome allows

fn close_where(app: &AppHandle, prefix: &str) {
    for (label, w) in app.webview_windows() {
        if label.starts_with(prefix) {
            tauri::async_runtime::spawn(async move { drop(w.destroy()) });
        }
    }
}

/// Part of the lock.
pub fn close_all(app: &AppHandle) {
    close_where(app, PREFIX);
}

pub fn on_focus(window: &tauri::Window, event: &WindowEvent) {
    if window.label().starts_with(POPUP) && matches!(event, WindowEvent::Focused(false)) {
        close_where(window.app_handle(), window.label());
    }
}

fn same_extension(page: &Url, to: &Url) -> bool {
    to.scheme() == page.scheme() && to.host_str() == page.host_str()
}

/// A link that leaves the extension opens as a tab.
fn to_tab(app: &AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        util::emit_main(
            app,
            "overlay-action",
            json!({ "view": "extensions", "action": "open-url", "data": url.as_str() }),
        );
    }
}

/// `right` and `top`: the corner to open under, in the main window, in logical pixels.
#[tauri::command]
pub async fn extension_open(
    app: AppHandle,
    name: String,
    options: bool,
    right: f64,
    top: f64,
) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let which = if options { "options" } else { "popup" };
    let page = extensions::page(&name, which).ok_or("That extension has no such page")?;
    let main = app.get_window("main").ok_or("main window missing")?;
    close_where(&app, POPUP);
    let prefix = if options { "ext-options-" } else { POPUP };
    let label = format!("{prefix}{}", NEXT.fetch_add(1, Ordering::Relaxed));

    let mut builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(page.clone()))
        .title("Threadix")
        .additional_browser_args(util::BROWSER_ARGS)
        .browser_extensions_enabled(true) // it is running, so every view has this
        .on_navigation({
            let (app, page) = (app.clone(), page.clone());
            move |url| {
                let stays = same_extension(&page, url) || url.as_str() == "about:blank";
                if !stays {
                    to_tab(&app, url);
                }
                stays
            }
        })
        .on_new_window({
            let app = app.clone();
            move |url, _| {
                to_tab(&app, &url);
                NewWindowResponse::Deny
            }
        })
        .on_download({
            let app = app.clone();
            move |_, event| crate::downloads::handle(&app, event)
        });
    builder = if options {
        builder.inner_size(900.0, 700.0)
    } else {
        builder
            .inner_size(WIDTH, HEIGHT)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .visible(false)
    };
    if let Some(dir) = vault::work_dir() {
        builder = builder.data_directory(dir.to_path_buf());
    }
    #[cfg(windows)]
    {
        builder = builder.owner_raw(main.hwnd().map_err(|e| e.to_string())?);
    }
    let window = builder.build().map_err(|e| e.to_string())?;
    if !options {
        let origin = main.inner_position().map_err(|e| e.to_string())?;
        let scale = main.scale_factor().map_err(|e| e.to_string())?;
        let left = (right - WIDTH).max(0.0);
        let at = PhysicalPosition::new(
            (f64::from(origin.x) + left * scale).round() as i32,
            (f64::from(origin.y) + top * scale).round() as i32,
        );
        window.set_position(at).map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
        let _ = window.set_focus();
    }
    // The lock may have come while the window was being made.
    if !app
        .try_state::<crate::security::Security>()
        .is_some_and(|s| s.is_unlocked())
    {
        close_all(&app);
        return Err("locked".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_the_extensions_own_pages() {
        let u = |s: &str| Url::parse(s).unwrap();
        let page = u("chrome-extension://aaaa/popup.html");
        assert!(same_extension(
            &page,
            &u("chrome-extension://aaaa/other.html")
        ));
        for other in [
            "chrome-extension://bbbb/popup.html",
            "https://aaaa/",
            "file:///c:/x",
        ] {
            assert!(!same_extension(&page, &u(other)), "{other}");
        }
    }
}
