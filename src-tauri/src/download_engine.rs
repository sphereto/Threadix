//! What only the engine knows about a running download: its full size, and how to pause, resume
//! or cancel it. The wrapper around the engine reports just the start and the end.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Webview};

/// Bytes received and the full size, if the server said.
type Progress = (u64, Option<u64>);

/// By destination file.
static LIVE: LazyLock<Mutex<HashMap<String, Progress>>> = LazyLock::new(Mutex::default);

/// Files are compared as Windows does, without case.
#[cfg_attr(not(windows), allow(dead_code))]
fn key(path: &str) -> String {
    path.to_lowercase()
}

pub fn progress(path: &str) -> Option<Progress> {
    LIVE.lock().ok()?.get(&key(path)).copied()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Pause,
    Resume,
    Cancel,
}

impl Action {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pause" => Some(Self::Pause),
            "resume" => Some(Self::Resume),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// Starts noting the downloads of a page. Call after the page is created, so that the wrapper's
/// own handler (which picks the destination) runs first.
pub fn track(wv: &Webview) {
    #[cfg(windows)]
    win::track(wv);
    #[cfg(not(windows))]
    let _ = wv;
}

/// Tells the engine to pause, resume or cancel. False if it has no such download.
/// Must not be called on the main thread.
pub fn control(app: &AppHandle, path: &str, action: Action) -> bool {
    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let file = key(path);
        // the engine's objects live on the main thread
        if app
            .run_on_main_thread(move || {
                let _ = tx.send(win::control(&file, action));
            })
            .is_err()
        {
            return false;
        }
        rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, path, action, Duration::ZERO);
        false
    }
}

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use super::{key, Action, LIVE};
    use std::{cell::RefCell, collections::HashMap};
    use tauri::Webview;
    use webview2_com::{
        take_pwstr, BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
        Microsoft::Web::WebView2::Win32::*,
    };
    use windows::core::{Interface, PWSTR};

    thread_local! {
        static RUNNING: RefCell<HashMap<String, ICoreWebView2DownloadOperation>> =
            RefCell::new(HashMap::new());
    }

    /// SAFETY: `op` must be a live operation on the current thread.
    unsafe fn note(file: &str, op: &ICoreWebView2DownloadOperation) {
        let (mut got, mut all) = (0i64, 0i64);
        if op.BytesReceived(&mut got).is_err() {
            return;
        }
        let _ = op.TotalBytesToReceive(&mut all);
        if let Ok(mut live) = LIVE.lock() {
            // an unknown size is reported as zero or less
            live.insert(
                file.to_string(),
                (
                    got.max(0) as u64,
                    u64::try_from(all).ok().filter(|n| *n > 0),
                ),
            );
        }
    }

    pub(super) fn track(wv: &Webview) {
        let _ = wv.with_webview(|platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller, and the
            // handlers are called on it.
            unsafe {
                let Ok(core) = platform
                    .controller()
                    .CoreWebView2()
                    .and_then(|c| c.cast::<ICoreWebView2_4>())
                else {
                    return;
                };
                let started = DownloadStartingEventHandler::create(Box::new(|_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let op = args.DownloadOperation()?;
                    let mut path = PWSTR::null();
                    args.ResultFilePath(&mut path)?;
                    let file = key(&take_pwstr(path));
                    note(&file, &op);
                    let name = file.clone();
                    op.add_BytesReceivedChanged(
                        &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                            if let Some(op) = op {
                                note(&name, &op);
                            }
                            Ok(())
                        })),
                        &mut Default::default(),
                    )?;
                    RUNNING.with(|r| r.borrow_mut().insert(file, op));
                    Ok(())
                }));
                let _ = core.add_DownloadStarting(&started, &mut Default::default());
            }
        });
    }

    pub(super) fn control(file: &str, action: Action) -> bool {
        // taken out of the map first: the engine may call back while it works
        let Some(op) = RUNNING.with(|r| r.borrow().get(file).cloned()) else {
            return false;
        };
        // SAFETY: called on the main thread, which owns the operation.
        unsafe {
            match action {
                Action::Pause => op.Pause(),
                Action::Resume => op.Resume(),
                Action::Cancel => op.Cancel(),
            }
            .is_ok()
        }
    }
}
