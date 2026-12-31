//! Windows a page opens blank and only then sends somewhere: `w = window.open("")`, followed by
//! `w.location = …` or by writing a page that redirects. Google's sites open their outside links
//! this way. The page needs a real window to work on, so it gets a hidden one; the first web
//! address it is sent to becomes a tab and the window goes away.
//!
//! A window that is written into and never sent anywhere (a print preview) is shown after a moment.
//! It has a label of its own, which no capability names, so it can call none of the app's commands.

use serde_json::json;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::{
    webview::{NewWindowFeatures, NewWindowResponse},
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Wry,
};
use url::Url;

use crate::{
    navigation::{self, BlankStep},
    page_dialogs, util, vault,
};

const PREFIX: &str = "blank-";
/// A page opening more than this at once is misbehaving.
const MAX_OPEN: usize = 4;
/// How long a blank window may stay hidden without being sent anywhere.
const SHOW_AFTER: Duration = Duration::from_millis(1500);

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
        let open = app
            .try_state::<crate::security::Security>()
            .is_some_and(|s| s.is_unlocked());
        if open && !gone.load(Ordering::Acquire) {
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
        if label.starts_with(PREFIX) {
            close_soon(app, label);
        }
    }
}

/// Answers a page in `opener` (a tab) that asked for a blank window.
pub fn open(
    app: &AppHandle,
    opener: &str,
    features: NewWindowFeatures,
    private: bool,
) -> NewWindowResponse<Wry> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let open = app
        .webview_windows()
        .keys()
        .filter(|l| l.starts_with(PREFIX))
        .count();
    let Ok(blank) = Url::parse("about:blank") else {
        return NewWindowResponse::Deny;
    };
    if open >= MAX_OPEN {
        return NewWindowResponse::Deny;
    }
    let label = format!("{PREFIX}{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let gone = Arc::new(AtomicBool::new(false));

    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(blank))
        .title("Threadix")
        .inner_size(900.0, 700.0)
        .visible(false)
        .focused(false)
        .additional_browser_args(util::BROWSER_ARGS)
        .incognito(private) // the same profile as the page that asked, or the engine refuses
        .window_features(features)
        .on_document_title_changed(|w, title| {
            if title != "about:blank" {
                let _ = w.set_title(&title.chars().take(300).collect::<String>());
            }
        })
        .on_navigation({
            let (app, label, opener, gone) =
                (app.clone(), label.clone(), opener.to_string(), gone.clone());
            move |url| {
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
                        util::emit_main(
                            &app,
                            "view://new-window",
                            json!({ "label": opener, "url": url.as_str() }),
                        );
                    } else {
                        page_dialogs::ask_external(&app, url);
                    }
                    close_soon(&app, &label);
                }
                false
            }
        });
    if let Some(dir) = vault::work_dir() {
        builder = builder.data_directory(dir.to_path_buf());
    }
    match builder.build() {
        Ok(window) => {
            close_with_page(app, &window);
            show_soon(app, &label, SHOW_AFTER, &gone);
            NewWindowResponse::Create { window }
        }
        Err(_) => {
            crate::diag::event("blank-window-failed");
            NewWindowResponse::Deny
        }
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
