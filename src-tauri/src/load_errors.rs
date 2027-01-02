//! Our own page for a site that can't be reached or has a bad certificate. There is no way past a
//! certificate warning: the load is cancelled.

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use std::cell::Cell;
    use std::rc::Rc;

    use serde_json::json;
    use tauri::{AppHandle, Webview};
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
        ServerCertificateErrorDetectedEventHandler,
    };
    use windows_core::{Interface, BOOL};

    pub(super) fn refuse(wv: &Webview) {
        let _ = wv.with_webview(|platform| {
            let handler =
                ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                    // SAFETY: live arguments, on the thread that owns them.
                    args.map_or(Ok(()), |a| unsafe {
                        a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)
                    })
                }));
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                let core = platform.controller().CoreWebView2();
                if let Ok(core) = core.and_then(|c| c.cast::<ICoreWebView2_14>()) {
                    let mut token = 0i64;
                    let _ = core.add_ServerCertificateErrorDetected(&handler, &mut token);
                }
            }
        });
    }

    pub(super) fn attach(app: &AppHandle, wv: &Webview) {
        let app = app.clone();
        let label = wv.label().to_string();
        let _ = wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                let bad_certificate = Rc::new(Cell::new(false));
                let mut token = 0i64;
                if let Ok(core) = core.cast::<ICoreWebView2_14>() {
                    let seen = bad_certificate.clone();
                    let handler = ServerCertificateErrorDetectedEventHandler::create(Box::new(
                        move |_, args| {
                            if let Some(args) = args {
                                seen.set(true);
                                args.SetAction(
                                    COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL,
                                )?;
                            }
                            Ok(())
                        },
                    ));
                    let _ = core.add_ServerCertificateErrorDetected(&handler, &mut token);
                }
                let done = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let certificate = bad_certificate.replace(false);
                    let mut ok = BOOL::default();
                    args.IsSuccess(&mut ok)?;
                    if ok.as_bool() {
                        return Ok(());
                    }
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    args.WebErrorStatus(&mut status)?;
                    // Anything else (a stopped load, a site's own error page) is left alone.
                    let kind = match status {
                        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
                        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
                        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
                        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => "certificate",
                        _ if certificate => "certificate",
                        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "dns",
                        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "offline",
                        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
                        | COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
                        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "connect",
                        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "timeout",
                        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE
                        | COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "response",
                        _ => return Ok(()),
                    };
                    crate::util::emit_main(
                        &app,
                        "view://load-error",
                        json!({ "label": label, "kind": kind }),
                    );
                    Ok(())
                }));
                // The engine's error page is turned off only once ours is listening.
                if core.add_NavigationCompleted(&done, &mut token).is_ok() {
                    if let Ok(settings) = core.Settings() {
                        let _ = settings.SetIsBuiltInErrorPageEnabled(false);
                    }
                }
            }
        });
    }
}

/// For windows and panes that cannot draw our page: the engine's own error page stays, without its
/// way past the warning.
pub fn refuse_bad_certificates(wv: &tauri::Webview) {
    #[cfg(windows)]
    win::refuse(wv);
    #[cfg(not(windows))]
    let _ = wv;
}

/// Tabs only: a session pane has no place to draw this, so it keeps the engine's pages.
pub fn attach(app: &tauri::AppHandle, wv: &tauri::Webview) {
    #[cfg(windows)]
    if wv.label().starts_with("tab-") {
        win::attach(app, wv);
    } else {
        win::refuse(wv);
    }
    #[cfg(not(windows))]
    let _ = (app, wv);
}
