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

/// What the page can do and is doing, as WebView2 reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct PageFlags {
    pub can_back: bool,
    pub can_forward: bool,
    pub playing_audio: bool,
}

/// Calls `on_change` whenever the back/forward history or the audio state of the page changes.
/// (Off Windows this reports nothing.)
pub fn observe(wv: &Webview, on_change: impl Fn(PageFlags) + Send + Sync + 'static) {
    imp::observe(wv, std::sync::Arc::new(on_change));
}

#[cfg(windows)]
mod imp {
    // COM calls are `unsafe` by construction. This block is the only place in the app that needs it.
    #![allow(unsafe_code)]

    use super::{Mode, PageFlags};
    use std::sync::Arc;
    use tauri::Webview;
    use webview2_com::{
        HistoryChangedEventHandler, IsDocumentPlayingAudioChangedEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2, ICoreWebView2_19, ICoreWebView2_3, ICoreWebView2_8,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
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

    /// SAFETY: `core` must be a live WebView2 interface, used on the main thread.
    unsafe fn read_flags(core: &ICoreWebView2) -> PageFlags {
        let (mut back, mut forward, mut audio) = (
            windows_core::BOOL::default(),
            windows_core::BOOL::default(),
            windows_core::BOOL::default(),
        );
        let mut flags = PageFlags::default();
        if core.CanGoBack(&mut back).is_ok() {
            flags.can_back = back.as_bool();
        }
        if core.CanGoForward(&mut forward).is_ok() {
            flags.can_forward = forward.as_bool();
        }
        if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
            if c8.IsDocumentPlayingAudio(&mut audio).is_ok() {
                flags.playing_audio = audio.as_bool();
            }
        }
        flags
    }

    pub fn observe(wv: &Webview, on_change: Arc<dyn Fn(PageFlags) + Send + Sync>) {
        let label = wv.label().to_string();
        let result = wv.with_webview(move |platform| {
            // SAFETY: COM objects owned by this webview, used on the main thread. The event handlers
            // live as long as the webview does, so their registration tokens are never removed.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                let mut token = 0i64;

                let (cb, c) = (on_change.clone(), core.clone());
                let history = HistoryChangedEventHandler::create(Box::new(move |_, _| {
                    // Still inside the `unsafe` block above: this runs on the main thread while the
                    // webview is alive, which is what `read_flags` requires.
                    cb(read_flags(&c));
                    Ok(())
                }));
                if let Err(e) = core.add_HistoryChanged(&history, &mut token) {
                    log::warn!("session {label}: history events unavailable ({e})");
                }

                // Older runtimes lack the audio interface; then only history is reported.
                if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
                    let (cb, c) = (on_change.clone(), core.clone());
                    let audio =
                        IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
                            // As above: the enclosing `unsafe` block covers this call.
                            cb(read_flags(&c));
                            Ok(())
                        }));
                    if let Err(e) = c8.add_IsDocumentPlayingAudioChanged(&audio, &mut token) {
                        log::warn!("session {label}: audio events unavailable ({e})");
                    }
                }
            }
        });
        if let Err(e) = result {
            log::warn!("could not reach the webview to observe it: {e}");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::PageFlags;
    use std::sync::Arc;

    pub fn apply(_: &tauri::Webview, _: super::Mode) {}
    pub fn observe(_: &tauri::Webview, _: Arc<dyn Fn(PageFlags) + Send + Sync>) {}
}
