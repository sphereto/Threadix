//! Two things only the engine knows about a page: whether closing it would lose work, and that
//! the person zoomed it (Ctrl+scroll never passes through the app).

use std::time::Duration;
use tauri::{AppHandle, Manager, Webview};

/// Would the page warn before being left? Asked the way the browser would ask it: by raising
/// `beforeunload`, and only for a page the person has touched, as browsers require.
#[cfg_attr(not(windows), allow(dead_code))]
const UNSAVED: &str = "(()=>{try{if(!navigator.userActivation.hasBeenActive)return false;\
const e=document.createEvent('BeforeUnloadEvent');e.initEvent('beforeunload',false,true);\
window.dispatchEvent(e);return e.defaultPrevented||(typeof e.returnValue==='string'&&e.returnValue!=='')}\
catch(_){return false}})()";

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use serde_json::json;
    use std::{cell::Cell, rc::Rc, sync::mpsc::Sender};
    use tauri::{webview::PlatformWebview, AppHandle, Webview};
    use webview2_com::{
        take_pwstr, ExecuteScriptCompletedHandler, NavigationCompletedEventHandler,
        NavigationStartingEventHandler, ZoomFactorChangedEventHandler,
    };
    use windows_core::{HSTRING, PWSTR};

    pub(super) fn ask(platform: &PlatformWebview, tx: Sender<bool>) -> windows_core::Result<()> {
        // SAFETY: called from `with_webview`, on the thread that owns the controller.
        unsafe {
            let done = ExecuteScriptCompletedHandler::create(Box::new(move |status, result| {
                let _ = tx.send(status.is_ok() && result == "true");
                Ok(())
            }));
            platform
                .controller()
                .CoreWebView2()?
                .ExecuteScript(&HSTRING::from(super::UNSAVED), &done)
        }
    }

    pub(super) fn watch_zoom(app: &AppHandle, wv: &Webview) {
        let app = app.clone();
        let label = wv.label().to_string();
        let _ = wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller, and the
            // handler is called on it.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                // The engine also changes the zoom by itself while a new page loads (a person's
                // zoom lasts only for the page they zoomed). Those are not choices to remember.
                let loading = Rc::new(Cell::new(false));
                let flag = loading.clone();
                let _ = core.add_NavigationStarting(
                    &NavigationStartingEventHandler::create(Box::new(move |_, _| {
                        flag.set(true);
                        Ok(())
                    })),
                    &mut Default::default(),
                );
                let flag = loading.clone();
                let _ = core.add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                        flag.set(false);
                        Ok(())
                    })),
                    &mut Default::default(),
                );
                let handler = ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
                    if loading.get() {
                        return Ok(());
                    }
                    let Some(c) = c else {
                        return Ok(());
                    };
                    let mut factor = 1.0;
                    c.ZoomFactor(&mut factor)?;
                    // the address as the engine has it now, not as the app last heard it
                    let mut url = PWSTR::null();
                    c.CoreWebView2()?.Source(&mut url)?;
                    crate::util::emit_main(
                        &app,
                        "view://zoom",
                        json!({ "label": label, "factor": factor, "url": take_pwstr(url) }),
                    );
                    Ok(())
                }));
                let _ = platform
                    .controller()
                    .add_ZoomFactorChanged(&handler, &mut Default::default());
            }
        });
    }
}

pub fn watch_zoom(app: &AppHandle, wv: &Webview) {
    #[cfg(windows)]
    win::watch_zoom(app, wv);
    #[cfg(not(windows))]
    let _ = (app, wv);
}

/// False when the page does not answer quickly: a hung page must still be closable.
#[tauri::command]
pub async fn view_unsaved(app: AppHandle, label: String) -> Result<bool, String> {
    if !label.starts_with("tab-") {
        return Err("Not a tab.".into());
    }
    let wv = app.get_webview(&label).ok_or("That page is gone.")?;
    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        wv.with_webview(move |platform| {
            let _ = win::ask(&platform, tx);
        })
        .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || {
            rx.recv_timeout(Duration::from_millis(400)).unwrap_or(false)
        })
        .await
        .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (wv, Duration::ZERO);
        Ok(false)
    }
}
