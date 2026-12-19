//! Notices a page whose process died or stopped answering. A dead page is reloaded once; after
//! that, and for a stuck one, the interface is told and offers to try again.

use crate::{power, util};
use tauri::{AppHandle, Manager, Webview};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(windows), allow(dead_code))] // only the Windows engine reports these
enum Failure {
    Exited,
    Unresponsive,
}

#[derive(PartialEq, Eq, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Action {
    Reload,
    ReportCrash,
    ReportStuck,
    Ignore,
}

/// `interface` is the app's own page, which has nowhere to show a message: it is only reloaded.
#[cfg_attr(not(windows), allow(dead_code))]
fn respond(failure: Failure, interface: bool, reloaded: bool) -> Action {
    match failure {
        Failure::Exited if !reloaded => Action::Reload,
        _ if interface => Action::Ignore,
        Failure::Exited => Action::ReportCrash,
        Failure::Unresponsive => Action::ReportStuck,
    }
}

/// Watches one view for as long as it exists. A new view starts with a fresh count.
#[cfg(windows)]
pub fn watch(app: &AppHandle, wv: &Webview) {
    #![allow(unsafe_code)]
    use crate::{diag, views};
    use serde_json::json;
    use std::cell::Cell;
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        },
        ProcessFailedEventHandler,
    };

    let (app, label) = (app.clone(), wv.label().to_string());
    let _ = wv.with_webview(move |platform| {
        let reloaded = Cell::new(false);
        let handler = ProcessFailedEventHandler::create(Box::new(move |core, args| {
            let (Some(core), Some(args)) = (core, args) else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            // SAFETY: `kind` is a valid place for the engine to write to.
            unsafe { args.ProcessFailedKind(&mut kind)? };
            // Other kinds (graphics, helpers) are restarted by the engine itself.
            let failure = match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Failure::Exited,
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
                    Failure::Unresponsive
                }
                _ => return Ok(()),
            };
            match respond(failure, label == "ui", reloaded.get()) {
                Action::Reload => {
                    reloaded.set(true);
                    if label == "ui" {
                        diag::event("interface-reloaded");
                        // The interface forgets its pages when it restarts (CONTRACT.md, Views).
                        views::hide_all(&app);
                    } else {
                        diag::event("page-reloaded");
                        crate::monitor::log(
                            "warn",
                            "page-crashed-reloaded",
                            "A page crashed and was reloaded",
                            json!({ "label": label }),
                        );
                    }
                    // SAFETY: called on the thread that owns the view, inside its own event.
                    unsafe { core.Reload()? };
                }
                Action::ReportCrash => {
                    diag::event("page-crashed");
                    crate::monitor::log(
                        "error",
                        "page-crashed",
                        "A page crashed and was not reloaded automatically",
                        json!({ "label": label }),
                    );
                    util::emit_ui(&app, "view://crashed", json!({ "label": label }));
                }
                Action::ReportStuck => {
                    diag::event("page-stuck");
                    let detail = json!({ "label": label, "reason": "unresponsive" });
                    util::emit_ui(&app, "view://error", detail);
                }
                Action::Ignore => {}
            }
            Ok(())
        }));
        // SAFETY: `with_webview` runs this on the thread that owns the controller, and the
        // engine keeps its own reference to the handler.
        unsafe {
            if let Ok(core) = platform.controller().CoreWebView2() {
                let mut token = 0;
                let _ = core.add_ProcessFailed(&handler, &mut token);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn watch(_: &AppHandle, _: &Webview) {}

/// The error panel's "try again". Closes the page so the interface makes a new one; if its logins
/// cannot be saved right now, reloads it where it is instead.
#[tauri::command]
pub async fn view_retry(app: AppHandle, label: String) -> Result<(), String> {
    if !util::is_content_label(&label) {
        return Err("invalid view label".into());
    }
    if !power::unload(&app, &label) {
        if let Some(wv) = app.get_webview(&label) {
            wv.reload().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_page_is_reloaded_once_then_reported() {
        assert_eq!(respond(Failure::Exited, false, false), Action::Reload);
        assert_eq!(respond(Failure::Exited, false, true), Action::ReportCrash);
        assert_eq!(
            respond(Failure::Unresponsive, false, false),
            Action::ReportStuck
        );
    }

    #[test]
    fn the_interface_is_reloaded_at_most_once() {
        assert_eq!(respond(Failure::Exited, true, false), Action::Reload);
        assert_eq!(respond(Failure::Exited, true, true), Action::Ignore);
        assert_eq!(respond(Failure::Unresponsive, true, false), Action::Ignore);
    }
}
