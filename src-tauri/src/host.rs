//! Owns the session webviews. Everything that talks to a session's webview goes through here, so
//! WebView2-specific improvements (shared-process profiles, suspend/resume) can replace the
//! internals later without touching commands or the UI.

use crate::{cookies, downloads, popup};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    webview::{DownloadEvent, PageLoadEvent, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl,
};
use threadix_security::vault::StoredCookie;
use threadix_storage::settings::Session;

/// A rectangle in the UI webview's coordinates (logical pixels), which equal window coordinates.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Frame {
    /// Rejects NaN, negatives and absurd sizes from a misbehaving UI.
    pub fn valid(&self) -> bool {
        [self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite())
            && self.x >= 0.0
            && self.y >= 0.0
            && (1.0..=20_000.0).contains(&self.w)
            && (1.0..=20_000.0).contains(&self.h)
    }
}

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Nav {
    Reload,
    Back,
    Forward,
}

#[derive(serde::Serialize, Clone)]
struct PageEvent {
    id: String,
    url: String,
    loading: bool,
}

#[derive(serde::Serialize, Clone)]
struct DownloadNote {
    name: String,
    ok: bool,
}

struct Live {
    visible: bool,
    since: Instant,
}

pub struct SessionHost {
    app: AppHandle,
    data_root: PathBuf,
    live: Mutex<HashMap<String, Live>>,
    /// Serialises layout changes so two quick resizes can't both create the same webview.
    gate: tokio::sync::Mutex<()>,
}

impl SessionHost {
    pub fn new(app: AppHandle, data_root: PathBuf) -> Self {
        Self {
            app,
            data_root,
            live: Mutex::new(HashMap::new()),
            gate: tokio::sync::Mutex::new(()),
        }
    }

    fn live(&self) -> std::sync::MutexGuard<'_, HashMap<String, Live>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn live_ids(&self) -> Vec<String> {
        self.live().keys().cloned().collect()
    }

    /// Show `frames` (creating webviews on first use) and hide every other session.
    pub async fn apply(
        &self,
        sessions: &[Session],
        frames: &[(String, Frame)],
        cookies: &std::collections::BTreeMap<String, Vec<StoredCookie>>,
    ) -> Result<(), String> {
        let _gate = self.gate.lock().await;
        let mut wanted = HashSet::new();
        for (id, frame) in frames {
            let Some(session) = sessions.iter().find(|s| &s.id == id) else {
                continue;
            };
            wanted.insert(id.as_str());
            if !self.live().contains_key(id) {
                self.create(
                    session,
                    *frame,
                    cookies.get(id).map(Vec::as_slice).unwrap_or(&[]),
                )?;
            }
            self.place(id, *frame);
        }
        for id in self.live_ids() {
            if !wanted.contains(id.as_str()) {
                self.hide(&id);
            }
        }
        Ok(())
    }

    fn create(
        &self,
        session: &Session,
        frame: Frame,
        saved: &[StoredCookie],
    ) -> Result<(), String> {
        let url: Url = session
            .url
            .parse()
            .map_err(|_| "That address is not valid".to_string())?;
        let window = self.app.get_window("main").ok_or("main window is gone")?;
        let dir = self.data_root.join(&session.id);
        let (app_new, app_page, app_dl) = (self.app.clone(), self.app.clone(), self.app.clone());

        let builder = WebviewBuilder::new(
            &session.id,
            WebviewUrl::External("about:blank".parse().expect("valid url")),
        )
        .data_directory(dir)
        .on_new_window(move |url, features| popup::route(&app_new, url, features))
        .on_page_load(move |wv, payload| {
            let loading = matches!(payload.event(), PageLoadEvent::Started);
            let _ = app_page.emit_to(
                "ui",
                "session-page",
                PageEvent {
                    id: wv.label().to_string(),
                    url: payload.url().to_string(),
                    loading,
                },
            );
        })
        .on_download(move |_wv, event| {
            match event {
                DownloadEvent::Requested { destination, .. } => {
                    if let Ok(dir) = app_dl.path().download_dir() {
                        *destination = downloads::destination(&dir, destination);
                    }
                }
                DownloadEvent::Finished { path, success, .. } => {
                    let name = path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "file".into());
                    let _ = app_dl.emit_to("ui", "download", DownloadNote { name, ok: success });
                }
                _ => {}
            }
            true
        });

        let wv = window
            .add_child(
                builder,
                LogicalPosition::new(frame.x, frame.y),
                LogicalSize::new(frame.w, frame.h),
            )
            .map_err(|e| e.to_string())?;
        // Logins go in before the real page loads, so it sees them on its first request.
        for c in saved {
            let _ = wv.set_cookie(cookies::from_stored(c));
        }
        wv.navigate(url).map_err(|e| e.to_string())?;
        self.live().insert(
            session.id.clone(),
            Live {
                visible: false,
                since: Instant::now(),
            },
        );
        Ok(())
    }

    fn place(&self, id: &str, f: Frame) {
        let Some(wv) = self.app.get_webview(id) else {
            return;
        };
        let _ = wv.set_position(LogicalPosition::new(f.x, f.y));
        let _ = wv.set_size(LogicalSize::new(f.w, f.h));
        let _ = wv.show();
        if let Some(l) = self.live().get_mut(id) {
            if !l.visible {
                *l = Live {
                    visible: true,
                    since: Instant::now(),
                };
            }
        }
    }

    fn hide(&self, id: &str) {
        if let Some(wv) = self.app.get_webview(id) {
            let _ = wv.hide();
        }
        if let Some(l) = self.live().get_mut(id) {
            if l.visible {
                *l = Live {
                    visible: false,
                    since: Instant::now(),
                };
            }
        }
    }

    pub fn close(&self, id: &str) {
        if let Some(wv) = self.app.get_webview(id) {
            let _ = wv.close();
        }
        self.live().remove(id);
    }

    pub fn close_all(&self) {
        for id in self.live_ids() {
            self.close(&id);
        }
    }

    /// Sessions hidden for longer than `older_than`.
    pub fn idle(&self, older_than: Duration) -> Vec<String> {
        self.live()
            .iter()
            .filter(|(_, l)| !l.visible && l.since.elapsed() >= older_than)
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn navigate(&self, id: &str, url: &str) -> Result<(), String> {
        let url: Url = url
            .parse()
            .map_err(|_| "That address is not valid".to_string())?;
        match self.app.get_webview(id) {
            Some(wv) => wv.navigate(url).map_err(|e| e.to_string()),
            None => Ok(()), // not loaded yet: it will open the saved address when first shown
        }
    }

    pub fn nav(&self, id: &str, action: Nav) {
        let js = match action {
            Nav::Reload => "location.reload()",
            Nav::Back => "history.back()",
            Nav::Forward => "history.forward()",
        };
        if let Some(wv) = self.app.get_webview(id) {
            let _ = wv.eval(js);
        }
    }

    /// Must not run on the main thread (deadlocks on Windows): call from async code only.
    pub fn read_cookies(&self, id: &str) -> Result<Vec<StoredCookie>, String> {
        let wv = self.app.get_webview(id).ok_or("session is not loaded")?;
        let list = wv.cookies().map_err(|e| e.to_string())?;
        Ok(list.iter().map(cookies::to_stored).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(x: f64, y: f64, w: f64, h: f64) -> Frame {
        Frame { x, y, w, h }
    }

    #[test]
    fn frame_validation() {
        assert!(f(0.0, 88.0, 800.0, 600.0).valid());
        for bad in [
            f(-1.0, 0.0, 10.0, 10.0),
            f(0.0, 0.0, 0.0, 10.0),
            f(f64::NAN, 0.0, 10.0, 10.0),
            f(0.0, 0.0, 1e9, 10.0),
            f(0.0, f64::INFINITY, 10.0, 10.0),
        ] {
            assert!(!bad.valid(), "{bad:?}");
        }
    }
}
