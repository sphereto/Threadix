//! The engine's pop-ups, drawn by the app: alert, confirm, prompt, "leave site?", the sign-in box,
//! and the question before a link opens another program. Nothing typed here is stored.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use serde_json::json;
use tauri::{AppHandle, Url, Webview};

/// Takes: accepted, the typed text (or user name), the password.
type Answer = Box<dyn FnOnce(bool, &str, &str)>;

thread_local! {
    /// Questions waiting for an answer. The engine's objects belong to the main thread.
    static PENDING: RefCell<HashMap<u32, Answer>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u32> = const { Cell::new(0) };
}

fn ask(
    app: &AppHandle,
    label: &str,
    kind: &str,
    origin: &str,
    message: &str,
    value: &str,
    answer: Answer,
) {
    let id = NEXT.with(|n| {
        n.set(n.get().wrapping_add(1));
        n.get()
    });
    PENDING.with(|p| p.borrow_mut().insert(id, answer));
    let message: String = message.chars().take(2000).collect();
    crate::util::emit_main(
        app,
        "view://page-dialog",
        json!({ "id": id, "label": label, "kind": kind, "origin": origin, "message": message, "value": value }),
    );
}

/// A mail, phone or app link: the other program opens only after a yes.
pub fn ask_external(app: &AppHandle, label: &str, url: &Url) {
    let target = url.to_string();
    let answer = Box::new(move |ok: bool, _: &str, _: &str| {
        if ok {
            let _ = tauri_plugin_opener::open_url(target, None::<&str>);
        }
    });
    ask(app, label, "external", "", url.as_str(), "", answer);
}

/// Turns on the engine's own "save this password?" offer, which is off unless asked for. Saved
/// passwords stay in the engine's folder, encrypted for the Windows account.
pub fn offer_to_save_passwords(wv: &tauri::Webview) {
    #[cfg(windows)]
    win::password_saving(wv);
    #[cfg(not(windows))]
    let _ = wv;
}

#[tauri::command]
pub async fn page_dialog_answer(
    app: AppHandle,
    id: u32,
    ok: bool,
    text: String,
    secret: String,
) -> Result<(), String> {
    app.run_on_main_thread(move || {
        if let Some(answer) = PENDING.with(|p| p.borrow_mut().remove(&id)) {
            answer(ok, &text, &secret);
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use tauri::{AppHandle, Webview};
    use webview2_com::{
        take_pwstr, BasicAuthenticationRequestedEventHandler, Microsoft::Web::WebView2::Win32::*,
        ScriptDialogOpeningEventHandler,
    };
    use windows_core::{Interface, HSTRING, PWSTR};

    unsafe fn text(get: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> String {
        let mut raw = PWSTR::null();
        match get(&mut raw) {
            Ok(()) => take_pwstr(raw),
            Err(_) => String::new(),
        }
    }

    pub(super) fn password_saving(wv: &Webview) {
        let _ = wv.with_webview(|platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                let _ = platform
                    .controller()
                    .CoreWebView2()
                    .and_then(|core| core.Settings())
                    .and_then(|s| s.cast::<ICoreWebView2Settings4>())
                    .and_then(|s| s.SetIsPasswordAutosaveEnabled(true));
            }
        });
    }

    pub(super) fn attach(app: &AppHandle, wv: &Webview) {
        let (app, label) = (app.clone(), wv.label().to_string());
        let _ = wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                let from = label.clone();
                let asker = app.clone();
                let script = ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
                    args.Kind(&mut kind)?;
                    let kind = match kind {
                        COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => "alert",
                        COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => "confirm",
                        COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => "prompt",
                        _ => "leave",
                    };
                    let origin = text(|p| args.Uri(p));
                    let message = text(|p| args.Message(p));
                    let value = text(|p| args.DefaultText(p));
                    let deferral = args.GetDeferral()?;
                    let answer = Box::new(move |ok: bool, typed: &str, _: &str| {
                        if ok {
                            let _ = args.SetResultText(&HSTRING::from(typed));
                            let _ = args.Accept();
                        }
                        let _ = deferral.Complete();
                    });
                    super::ask(&asker, &from, kind, &origin, &message, &value, answer);
                    Ok(())
                }));
                let mut token = 0i64;
                // The engine's own boxes are turned off only once ours is listening.
                if core.add_ScriptDialogOpening(&script, &mut token).is_ok() {
                    if let Ok(settings) = core.Settings() {
                        let _ = settings.SetAreDefaultScriptDialogsEnabled(false);
                    }
                }

                let Ok(core) = core.cast::<ICoreWebView2_10>() else {
                    return;
                };
                let sign_in =
                    BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let origin = text(|p| args.Uri(p));
                        let message = text(|p| args.Challenge(p));
                        let response = args.Response()?;
                        let deferral = args.GetDeferral()?;
                        let answer = Box::new(move |ok: bool, user: &str, password: &str| {
                            if ok {
                                let _ = response.SetUserName(&HSTRING::from(user));
                                let _ = response.SetPassword(&HSTRING::from(password));
                            } else {
                                let _ = args.SetCancel(true);
                            }
                            let _ = deferral.Complete();
                        });
                        super::ask(&app, &label, "auth", &origin, &message, "", answer);
                        Ok(())
                    }));
                let _ = core.add_BasicAuthenticationRequested(&sign_in, &mut token);
            }
        });
    }
}

pub fn attach(app: &AppHandle, wv: &Webview) {
    #[cfg(windows)]
    win::attach(app, wv);
    #[cfg(not(windows))]
    let _ = (app, wv);
}
