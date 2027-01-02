//! The windows pages open that do not become a tab.
//!
//! A **popup** (a sign-in, a payment) is a small window of its own, tied to the page that opened it.
//!
//! A **blank window** is opened first and only then sent somewhere: `w = window.open("")`, followed by
//! `w.location = …` or by writing a page that redirects. Google's sites open their outside links
//! this way. The page needs a real window to work on, so it gets a hidden one; the first web
//! address it is sent to becomes a tab and the window goes away.
//!
//! A window that is written into and never sent anywhere (a print preview) is shown after a moment.
//!
//! Both have labels of their own, which no capability names, so they can call none of the app's
//! commands. Both are closed by the lock.

use serde_json::json;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    webview::{NewWindowFeatures, NewWindowResponse},
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Wry,
};
use url::Url;

use crate::{
    downloads, load_errors,
    navigation::{self, BlankStep, Navigation, NewWindow},
    page_dialogs,
    persist::guard,
    util, vault,
};

const PREFIX: &str = "blank-";
const POPUP: &str = "popup-";
/// A page opening more than this at once is misbehaving.
const MAX_OPEN: usize = 4;
/// How long a blank window may stay hidden without being sent anywhere.
const SHOW_AFTER: Duration = Duration::from_millis(1500);

fn unlocked(app: &AppHandle) -> bool {
    app.try_state::<crate::security::Security>()
        .is_some_and(|s| s.is_unlocked())
}

/// Off this thread: the engine must not lose a window from inside one of its own callbacks.
fn close_soon(app: &AppHandle, label: &str) {
    let (app, label) = (app.clone(), label.to_string());
    tauri::async_runtime::spawn(async move {
        if let Some(w) = app.get_webview_window(&label) {
            let _ = w.destroy();
        }
    });
}

fn show_soon(app: &AppHandle, label: &str, wait: Duration, gone: &Arc<AtomicBool>) {
    let (app, label, gone) = (app.clone(), label.to_string(), gone.clone());
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        if unlocked(&app) && !gone.load(Ordering::Acquire) {
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
    });
}

/// Part of the lock: none may stay on screen, or appear later.
pub fn close_all(app: &AppHandle) {
    for label in app.webview_windows().keys() {
        if label.starts_with(PREFIX) || label.starts_with(POPUP) {
            close_soon(app, label);
        }
    }
}

/// The page that asked for a window. The window must be in the same engine profile, or the engine
/// refuses it.
#[derive(Clone)]
pub struct Opener {
    pub label: String,
    pub private: bool,
    /// A session's own profile.
    pub profile: Option<[u8; 16]>,
}

/// What kind of window to make.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Opened blank, and about to be sent somewhere: see the top of this file.
    Blank,
    /// A small window that stays one: a sign-in, a payment, a page's own document.
    Popup,
}

/// The site a window shows, for its title: a popup has no address bar, so this is how you can tell
/// whose page is asking for a password.
fn site(url: &Url) -> String {
    match url.origin() {
        url::Origin::Tuple(_, host, _) => host.to_string(),
        url::Origin::Opaque(_) => String::new(),
    }
}

fn titled(site: &str, title: &str) -> String {
    let title: String = title.chars().take(200).collect();
    match (site, title.as_str()) {
        ("", "" | "about:blank") => "Threadix".into(),
        ("", t) => t.into(),
        (s, "" | "about:blank") => s.into(),
        (s, t) => format!("{s} - {t}"),
    }
}

/// Makes the window a page asked for. It is the app's own window, known by its label, so the lock
/// can always close it; the engine's own popups could only be asked to, through the page.
pub fn open(
    app: &AppHandle,
    opener: &Opener,
    features: NewWindowFeatures,
    kind: Kind,
) -> NewWindowResponse<Wry> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let prefix = match kind {
        Kind::Blank => PREFIX,
        Kind::Popup => POPUP,
    };
    let open = app
        .webview_windows()
        .keys()
        .filter(|l| l.starts_with(prefix))
        .count();
    let Ok(blank) = Url::parse("about:blank") else {
        return NewWindowResponse::Deny;
    };
    if open >= MAX_OPEN || !unlocked(app) {
        return NewWindowResponse::Deny;
    }
    let label = format!("{prefix}{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let gone = Arc::new(AtomicBool::new(false));
    let showing = Arc::new(Mutex::new(String::new())); // the site, once its page is there
    let popup = kind == Kind::Popup;

    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(blank))
        .title("Threadix")
        .inner_size(900.0, 700.0)
        .visible(popup)
        .focused(popup)
        .devtools(false)
        .additional_browser_args(util::BROWSER_ARGS)
        .incognito(opener.private)
        .window_features(features)
        .on_page_load({
            let showing = showing.clone();
            move |w, page| {
                let now = site(page.url());
                let _ = w.set_title(&titled(&now, ""));
                *guard(&showing) = now;
            }
        })
        .on_document_title_changed(move |w, title| {
            let _ = w.set_title(&titled(&guard(&showing), &title));
        })
        .on_new_window({
            let (app, opener) = (app.clone(), opener.clone());
            move |url, features| window_for(&app, &opener, &url, features)
        })
        .on_download({
            let (app, private) = (app.clone(), opener.private);
            move |_, event| private || downloads::handle(&app, event)
        })
        .on_navigation({
            let (app, label, opener, gone) = (
                app.clone(),
                label.clone(),
                opener.label.clone(),
                gone.clone(),
            );
            move |url| {
                if popup {
                    return match navigation::navigation(url) {
                        Navigation::Allow => true,
                        Navigation::External => {
                            page_dialogs::ask_external(&app, &opener, url);
                            false
                        }
                        Navigation::Block => false,
                    };
                }
                let step = navigation::blank_step(url);
                match step {
                    BlankStep::Wait => return true,
                    BlankStep::Show => {
                        show_soon(&app, &label, Duration::ZERO, &gone);
                        return true;
                    }
                    BlankStep::Refuse => return false,
                    BlankStep::Tab | BlankStep::External => {}
                }
                if !gone.swap(true, Ordering::AcqRel) {
                    if step == BlankStep::Tab {
                        to_tab(&app, &opener, url);
                    } else {
                        page_dialogs::ask_external(&app, &opener, url);
                    }
                    close_soon(&app, &label);
                }
                false
            }
        });
    if let Some(dir) = vault::work_dir() {
        builder = builder.data_directory(dir.to_path_buf());
    }
    if let Some(bytes) = opener.profile {
        builder = builder.profile_identifier(bytes);
    }
    match builder.build() {
        Ok(window) => {
            close_with_page(app, &window);
            load_errors::refuse_bad_certificates(window.as_ref());
            if !popup {
                show_soon(app, &label, SHOW_AFTER, &gone);
            }
            if !unlocked(app) {
                close_soon(app, &label); // the lock came while it was being made
            }
            NewWindowResponse::Create { window }
        }
        Err(_) => {
            crate::diag::event("blank-window-failed");
            NewWindowResponse::Deny
        }
    }
}

fn to_tab(app: &AppHandle, opener: &str, url: &Url) {
    util::emit_main(
        app,
        "view://new-window",
        json!({ "label": opener, "url": url.as_str() }),
    );
}

/// Answers a page, or a popup of its, that asks for a new window.
pub fn window_for(
    app: &AppHandle,
    opener: &Opener,
    url: &Url,
    features: NewWindowFeatures,
) -> NewWindowResponse<Wry> {
    match navigation::new_window(url, features.size().is_some()) {
        NewWindow::Popup => open(app, opener, features, Kind::Popup),
        NewWindow::Blank => open(app, opener, features, Kind::Blank),
        NewWindow::Tab => {
            to_tab(app, &opener.label, url);
            NewWindowResponse::Deny
        }
        NewWindow::Deny => NewWindowResponse::Deny,
    }
}

/// `w.close()` ends the page; without this its empty frame would stay.
#[cfg(windows)]
fn close_with_page(app: &AppHandle, window: &tauri::WebviewWindow) {
    #![allow(unsafe_code)]
    use webview2_com::WindowCloseRequestedEventHandler;
    let (app, label) = (app.clone(), window.label().to_string());
    let _ = window.with_webview(move |platform| {
        let handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            close_soon(&app, &label);
            Ok(())
        }));
        // SAFETY: `with_webview` runs this on the thread that owns the controller.
        unsafe {
            if let Ok(core) = platform.controller().CoreWebView2() {
                let mut token = 0i64;
                let _ = core.add_WindowCloseRequested(&handler, &mut token);
            }
        }
    });
}

#[cfg(not(windows))]
fn close_with_page(_: &AppHandle, _: &tauri::WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popup_says_whose_page_it_is() {
        let at = |u: &str| site(&Url::parse(u).unwrap());
        assert_eq!(at("https://accounts.google.com/o/x"), "accounts.google.com");
        assert_eq!(at("blob:https://shop.example/1234"), "shop.example");
        assert_eq!(at("about:blank"), "");
        // what a page calls itself never stands alone once its site is known
        assert_eq!(titled("evil.example", "Google"), "evil.example - Google");
        assert_eq!(titled("evil.example", ""), "evil.example");
        assert_eq!(titled("", "about:blank"), "Threadix");
    }
}
