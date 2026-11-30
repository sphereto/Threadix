//! WebView2-specific control of hidden sessions. Everywhere else these calls do nothing.
//!
//! Hidden sessions go through two stages so they cost less memory without breaking anything:
//! 1. `Low`: the page keeps running (a chat can finish its answer) but WebView2 is told to
//!    trim its memory.
//! 2. `Suspended`: after a while hidden, the page is paused entirely. It resumes by itself when
//!    shown again, with its state intact.

use tauri::Webview;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Active,
    Low,
    Suspended,
}

pub fn apply(wv: &Webview, mode: Mode) {
    imp::apply(wv, mode);
}

#[cfg(windows)]
mod imp {
    // COM calls are `unsafe` by construction. This block is the only place in the app that needs it.
    #![allow(unsafe_code)]

    use super::Mode;
    use tauri::Webview;
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        },
        TrySuspendCompletedHandler,
    };
    use windows_core::Interface;

    pub fn apply(wv: &Webview, mode: Mode) {
        let label = wv.label().to_string();
        let result = wv.with_webview(move |platform| {
            // SAFETY: these are calls on COM objects owned by this webview, made on the main thread.
            unsafe {
                let core = match platform.controller().CoreWebView2() {
                    Ok(core) => core,
                    Err(e) => {
                        log::warn!("session {label}: no WebView2 core ({e})");
                        return;
                    }
                };
                // Older runtimes lack these interfaces; then we simply do nothing.
                if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
                    let level = if mode == Mode::Active {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    };
                    if let Err(e) = c19.SetMemoryUsageTargetLevel(level) {
                        log::warn!("session {label}: memory level not set ({e})");
                    }
                }
                if let Ok(c3) = core.cast::<ICoreWebView2_3>() {
                    match mode {
                        Mode::Suspended => {
                            let name = label.clone();
                            let handler = TrySuspendCompletedHandler::create(Box::new(
                                move |result: windows_core::Result<()>, _suspended: bool| {
                                    if let Err(e) = &result {
                                        log::info!("session {name} was not suspended ({e})");
                                    }
                                    Ok(())
                                },
                            ));
                            if let Err(e) = c3.TrySuspend(&handler) {
                                log::info!("session {label}: suspend request failed ({e})");
                            }
                        }
                        // Harmless if it was not suspended.
                        Mode::Active => {
                            let _ = c3.Resume();
                        }
                        Mode::Low => {}
                    }
                }
            }
        });
        if let Err(e) = result {
            log::warn!("could not reach the webview to change its mode: {e}");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn apply(_: &tauri::Webview, _: super::Mode) {}
}
