//! Whether closing a page would lose work, which only the page itself can say.

use std::time::Duration;
use tauri::{AppHandle, Manager};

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
    use std::sync::mpsc::Sender;
    use tauri::webview::PlatformWebview;
    use webview2_com::{
        ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::ICoreWebView2_3,
    };
    use windows_core::{Interface, HSTRING};

    pub(super) fn ask(platform: &PlatformWebview, tx: Sender<bool>) -> windows_core::Result<()> {
        // SAFETY: called from `with_webview`, on the thread that owns the controller.
        unsafe {
            // a paused page would not answer, and would then close without the question
            let core = platform.controller().CoreWebView2()?;
            if let Ok(pausable) = core.cast::<ICoreWebView2_3>() {
                let _ = pausable.Resume();
            }
            let done = ExecuteScriptCompletedHandler::create(Box::new(move |status, result| {
                let _ = tx.send(status.is_ok() && result == "true");
                Ok(())
            }));
            core.ExecuteScript(&HSTRING::from(super::UNSAVED), &done)
        }
    }
}

/// False when the page does not answer quickly: a hung page must still be closable.
#[tauri::command]
pub async fn view_unsaved(app: AppHandle, label: String) -> Result<bool, String> {
    if !crate::util::is_content_label(&label) {
        return Err("Not a page.".into());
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
