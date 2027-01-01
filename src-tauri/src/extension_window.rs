//! An extension's own page. The engine runs extensions but has no toolbar, so the page behind an
//! extension's button would be out of reach: here it opens in a small window under the toolbar,
//! which goes away when you click elsewhere, as in Chrome. Its settings page gets a normal window.
//!
//! The window stays on the extension's own pages. Its label is in no capability, so it can call
//! none of the app's commands.

use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{
    webview::NewWindowResponse, AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use url::Url;

use crate::{extensions, util, vault};

const PREFIX: &str = "ext-";
const POPUP: &str = "ext-popup-";
const PAGE: &str = "ext-page-";
/// Where scripts/extension.js goes to close its window.
const CLOSE: &str = "https://threadix.invalid/close";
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

/// While a popup is opening or up, the page behind it must not be handed the keyboard: the menu it
/// was chosen from closes at that moment, which normally gives it back.
static OPENING: AtomicBool = AtomicBool::new(false);
/// When the popup came on screen. None while it is still being made.
static SHOWN: Mutex<Option<Instant>> = Mutex::new(None);
/// Long enough for the menu and the main window to finish passing the keyboard around.
const SETTLE: Duration = Duration::from_millis(700);

pub fn needs_keyboard(app: &AppHandle) -> bool {
    OPENING.load(Ordering::SeqCst)
        || (up_for().is_some_and(|t| t < SETTLE)
            && app.webview_windows().keys().any(|l| l.starts_with(POPUP)))
}

#[cfg(windows)]
mod front {
    #![allow(unsafe_code)]
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    pub(super) fn is(hwnd: tauri::Result<windows::Win32::Foundation::HWND>) -> bool {
        // SAFETY: takes nothing and returns a handle that is only compared.
        hwnd.is_ok_and(|h| h == unsafe { GetForegroundWindow() })
    }
}

fn popup_in_front(w: &WebviewWindow) -> bool {
    #[cfg(windows)]
    return front::is(w.hwnd());
    #[cfg(not(windows))]
    w.is_focused().unwrap_or(false)
}

fn main_in_front(app: &AppHandle) -> bool {
    let Some(main) = app.get_window("main") else {
        return false;
    };
    #[cfg(windows)]
    return front::is(main.hwnd());
    #[cfg(not(windows))]
    main.is_focused().unwrap_or(false)
}

#[derive(Debug, PartialEq)]
enum OnBlur {
    Keep,
    TakeBack,
    Close,
}

/// `up_for`: how long the popup has been on screen, or None before that.
fn on_blur(up_for: Option<Duration>, popup_in_front: bool, main_in_front: bool) -> OnBlur {
    match up_for {
        None => OnBlur::Keep,
        Some(_) if popup_in_front => OnBlur::Keep, // the focus only moved inside it
        Some(t) if t < SETTLE && main_in_front => OnBlur::TakeBack,
        Some(_) => OnBlur::Close,
    }
}

fn up_for() -> Option<Duration> {
    SHOWN.lock().unwrap().map(|at| at.elapsed())
}

pub fn on_focus(window: &tauri::Window, event: &WindowEvent) {
    if !window.label().starts_with(POPUP) || !matches!(event, WindowEvent::Focused(false)) {
        return;
    }
    let up = up_for();
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60)); // the next window is not in front yet
        let Some(popup) = app.get_webview_window(&label) else {
            return;
        };
        match on_blur(up, popup_in_front(&popup), main_in_front(&app)) {
            OnBlur::Keep => {}
            OnBlur::TakeBack => drop(popup.set_focus()),
            OnBlur::Close => close_where(&app, &label),
        }
    });
}

/// The main window came to the front. A popup that never got the keyboard sends no blur, so close it here.
pub fn on_main_focus(app: &AppHandle) {
    if up_for().is_some_and(|t| t >= SETTLE) {
        close_where(app, POPUP);
    }
}

fn same_extension(page: &Url, to: &Url) -> bool {
    to.scheme() == page.scheme() && to.host_str() == page.host_str()
}

/// A link that leaves the extension opens as a tab, and the popup makes way for it.
fn to_tab(app: &AppHandle, url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        close_where(app, POPUP);
        util::emit_main(
            app,
            "overlay-action",
            json!({ "view": "extensions", "action": "open-url", "data": url.as_str() }),
        );
    }
}

struct Opening;
impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.store(false, Ordering::SeqCst);
    }
}

/// Settings pages and popped-out windows open at once, so a page can't cover the screen with them.
const MOST_WINDOWS: usize = 5;

/// What an extension's page is told about the page you are on.
fn script(popup: bool, url: Option<&Url>) -> String {
    let at = json!({ "popup": popup, "url": url.map(Url::as_str) });
    format!("({})({at});", INIT_JS.trim_end())
}

const INIT_JS: &str = include_str!("../scripts/extension.js");

/// Only an ordinary tab: an extension runs in the shared profile, and must not learn what is open
/// in a private tab or in an isolated session.
fn may_know(label: &str) -> bool {
    label.starts_with("tab-") && !label.starts_with("tab-p")
}

/// Another of the extension's own pages, in a normal window. Makes way for it, as in Chrome.
fn to_window(app: &AppHandle, page: Url) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let open = app.webview_windows();
        if open.keys().filter(|l| l.starts_with(PAGE)).count() < MOST_WINDOWS
            && show_page(&app, &page).is_ok()
        {
            close_where(&app, POPUP);
        }
    });
}

fn show_page(app: &AppHandle, page: &Url) -> Result<(), String> {
    builder(app, page, PAGE, script(false, None))?
        .inner_size(900.0, 700.0)
        .build()
        .map_err(|e| e.to_string())?;
    unless_locked(app)
}

/// The lock may have come while a window was being made.
fn unless_locked(app: &AppHandle) -> Result<(), String> {
    if app
        .try_state::<crate::security::Security>()
        .is_some_and(|s| s.is_unlocked())
    {
        return Ok(());
    }
    close_all(app);
    Err("locked".into())
}

/// What every window of an extension has in common.
fn builder<'a>(
    app: &'a AppHandle,
    page: &Url,
    prefix: &str,
    script: String,
) -> Result<WebviewWindowBuilder<'a, tauri::Wry, AppHandle>, String> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let label = format!("{prefix}{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(page.clone()))
        .title("Threadix")
        .additional_browser_args(util::BROWSER_ARGS)
        .browser_extensions_enabled(true) // it is running, so every view has this
        .initialization_script(script)
        .on_navigation({
            let (app, page) = (app.clone(), page.clone());
            move |url| {
                if url.as_str() == CLOSE {
                    close_where(&app, &label);
                    return false;
                }
                let stays = same_extension(&page, url) || url.as_str() == "about:blank";
                if !stays {
                    to_tab(&app, url);
                }
                stays
            }
        })
        .on_new_window({
            let (app, page) = (app.clone(), page.clone());
            move |url, _| {
                if same_extension(&page, &url) {
                    to_window(&app, url);
                } else {
                    to_tab(&app, &url);
                }
                NewWindowResponse::Deny
            }
        })
        .on_download({
            let app = app.clone();
            move |_, event| crate::downloads::handle(&app, event)
        });
    if let Some(dir) = vault::work_dir() {
        builder = builder.data_directory(dir.to_path_buf());
    }
    #[cfg(windows)]
    {
        let main = app.get_window("main").ok_or("main window missing")?;
        builder = builder.owner_raw(main.hwnd().map_err(|e| e.to_string())?);
    }
    Ok(builder)
}

/// `right` and `top`: the corner to open under, in the main window, in logical pixels.
/// `tab`: the view of the page on screen, if one is.
#[tauri::command]
pub async fn extension_open(
    app: AppHandle,
    name: String,
    options: bool,
    right: f64,
    top: f64,
    tab: Option<String>,
) -> Result<(), String> {
    let which = if options { "options" } else { "popup" };
    let page = extensions::page(&name, which).ok_or("That extension has no such page")?;
    let main = app.get_window("main").ok_or("main window missing")?;
    close_where(&app, POPUP);
    if options {
        return show_page(&app, &page);
    }
    OPENING.store(true, Ordering::SeqCst);
    *SHOWN.lock().unwrap() = None;
    let _opening = Opening;
    let url = tab
        .filter(|l| may_know(l))
        .and_then(|l| app.get_webview(&l)?.url().ok());
    let window = builder(&app, &page, POPUP, script(true, url.as_ref()))?
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    let origin = main.inner_position().map_err(|e| e.to_string())?;
    let scale = main.scale_factor().map_err(|e| e.to_string())?;
    let left = (right - WIDTH).max(0.0);
    let at = PhysicalPosition::new(
        (f64::from(origin.x) + left * scale).round() as i32,
        (f64::from(origin.y) + top * scale).round() as i32,
    );
    window.set_position(at).map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    *SHOWN.lock().unwrap() = Some(Instant::now());
    let _ = window.set_focus();
    unless_locked(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popup_closes_only_when_you_leave_it() {
        let (early, late) = (Duration::from_millis(100), Duration::from_secs(5));
        assert_eq!(on_blur(None, false, true), OnBlur::Keep);
        assert_eq!(on_blur(Some(late), true, false), OnBlur::Keep);
        assert_eq!(on_blur(Some(early), false, true), OnBlur::TakeBack);
        assert_eq!(on_blur(Some(early), false, false), OnBlur::Close); // another program
        assert_eq!(on_blur(Some(late), false, true), OnBlur::Close);
    }

    #[test]
    fn is_told_of_an_ordinary_tab_only() {
        assert!(may_know("tab-12ab"));
        for other in ["tab-p12ab", "pane-iso-1", "ui", "overlay", "ext-popup-1"] {
            assert!(!may_know(other), "{other}");
        }
        let url = Url::parse("https://a.example/?q='\"</script>").unwrap();
        let told = script(true, Some(&url));
        assert!(told.contains(r#""popup":true"#) && told.ends_with(");"));
        assert!(script(true, None).contains(r#""url":null"#));
        assert!(INIT_JS.contains(CLOSE));
    }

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
