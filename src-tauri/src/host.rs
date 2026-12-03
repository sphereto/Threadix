//! Owns the session webviews. Everything that talks to a session's webview goes through here, so
//! WebView2-specific improvements (shared-process profiles, suspend/resume) can replace the
//! internals later without touching commands or the UI.

use crate::state::AppState;
use crate::{
    cookies, downloads,
    platform::{self, Mode},
    popup,
    shortcuts::{self, Shortcut},
    watchdog::{Watchdog, LOAD_TIMEOUT},
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    webview::{DownloadEvent, NewWindowResponse, PageLoadEvent, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl,
};
use threadix_security::vault::StoredCookie;
use threadix_storage::{
    ids,
    settings::{Isolation, SHARED_KEY},
    workspace::ViewSpec,
};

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
struct ErrorEvent {
    id: String,
    reason: &'static str,
}

#[derive(serde::Serialize, Clone)]
struct TitleEvent {
    id: String,
    title: String,
}

#[derive(serde::Serialize, Clone)]
struct FlagsEvent {
    id: String,
    #[serde(flatten)]
    flags: platform::PageFlags,
}

#[derive(serde::Serialize, Clone)]
struct DownloadNote {
    name: String,
    ok: bool,
}

struct Live {
    visible: bool,
    since: Instant,
    mode: Mode,
    /// Uses the one browser profile shared with other shared tabs.
    shared: bool,
}

/// Which webview to ask for each cookie jar: every isolated session for its own jar, and just one
/// live shared session for the single shared jar (they all return the same cookies).
fn pick_sources<'a>(
    entries: impl Iterator<Item = (&'a String, &'a Live)>,
) -> Vec<(String, String)> {
    let mut items: Vec<_> = entries.filter(|(_, l)| l.mode != Mode::Suspended).collect();
    items.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = Vec::new();
    let mut have_shared = false;
    for (id, l) in items {
        if !l.shared {
            out.push((id.clone(), id.clone()));
        } else if !have_shared {
            have_shared = true;
            out.push((id.clone(), SHARED_KEY.to_string()));
        }
    }
    out
}

/// Hidden sessions in `mode` that have been that way for at least `older_than`.
fn select_idle<'a>(
    entries: impl Iterator<Item = (&'a String, &'a Live)>,
    older_than: Duration,
    mode: Mode,
) -> Vec<String> {
    entries
        .filter(|(_, l)| !l.visible && l.mode == mode && l.since.elapsed() >= older_than)
        .map(|(k, _)| k.clone())
        .collect()
}

/// Tell the UI, and for the shortcuts that edit the address bar, move keyboard focus to it.
fn deliver(app: &AppHandle, s: Shortcut) {
    if s.wants_ui_focus() {
        if let Some(ui) = app.get_webview("ui") {
            let _ = ui.set_focus();
        }
    }
    let _ = app.emit_to("ui", "shortcut", &s);
}

/// Start the stuck-page timer for a navigation.
fn watch(app: &AppHandle, wd: &Watchdog, id: &str) {
    let generation = wd.start(id);
    let (app, wd, id) = (app.clone(), wd.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LOAD_TIMEOUT).await;
        if wd.expire(&id, generation) {
            log::warn!(
                "session {id} did not finish loading within {}s",
                LOAD_TIMEOUT.as_secs()
            );
            let _ = app.emit_to(
                "ui",
                "session-error",
                ErrorEvent {
                    id,
                    reason: "timeout",
                },
            );
        }
    });
}

pub struct SessionHost {
    app: AppHandle,
    data_root: PathBuf,
    live: Mutex<HashMap<String, Live>>,
    watchdog: Watchdog,
    /// Last finished page per session, so a title change can be matched to its address without
    /// asking the webview (which must not be done from its own callback).
    last_url: std::sync::Arc<Mutex<HashMap<String, String>>>,
    /// Serialises layout changes so two quick resizes can't both create the same webview.
    gate: tokio::sync::Mutex<()>,
}

impl SessionHost {
    pub fn new(app: AppHandle, data_root: PathBuf) -> Self {
        Self {
            app,
            data_root,
            live: Mutex::new(HashMap::new()),
            watchdog: Watchdog::default(),
            last_url: Default::default(),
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
        views: &[ViewSpec],
        frames: &[(String, Frame)],
        cookies: &std::collections::BTreeMap<String, Vec<StoredCookie>>,
    ) -> Result<(), String> {
        let _gate = self.gate.lock().await;
        let mut wanted = HashSet::new();
        for (id, frame) in frames {
            let Some(session) = views.iter().find(|s| &s.id == id) else {
                continue;
            };
            wanted.insert(id.as_str());
            if !self.live().contains_key(id) {
                // The first shared tab restores the shared logins. Later ones already see them,
                // and restoring again could overwrite newer cookies with older saved ones.
                let skip = session.isolation == Isolation::Shared
                    && self.live().values().any(|l| l.shared);
                let saved = if skip {
                    &[][..]
                } else {
                    cookies
                        .get(session.cookie_key())
                        .map(Vec::as_slice)
                        .unwrap_or(&[])
                };
                self.create(session, *frame, saved)?;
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
        session: &ViewSpec,
        frame: Frame,
        saved: &[StoredCookie],
    ) -> Result<(), String> {
        let url: Url = session
            .url
            .parse()
            .map_err(|_| "That address is not valid".to_string())?;
        let window = self.app.get_window("main").ok_or("main window is gone")?;
        let shared = session.isolation == Isolation::Shared;
        // Same folder means the same WebView2 browser profile (and process); a folder per session isolates.
        let dir = if shared {
            self.data_root.join("shared")
        } else {
            self.data_root.join(&session.id)
        };
        let (app_title, app_hist) = (self.app.clone(), self.app.clone());
        let (urls_page, urls_title) = (self.last_url.clone(), self.last_url.clone());
        let (app_new, app_page, app_dl) = (self.app.clone(), self.app.clone(), self.app.clone());
        let wd = self.watchdog.clone();
        let token = ids::new_token().map_err(|e| e.to_string())?;

        let builder = WebviewBuilder::new(
            &session.id,
            WebviewUrl::External("about:blank".parse().expect("valid url")),
        )
        .data_directory(dir)
        // Without this WebView2 swallows file drops, so dragging a file into a chat would do nothing.
        .disable_drag_drop_handler()
        .initialization_script(shortcuts::init_script(&token))
        .on_new_window(move |url, features| {
            if url.scheme() == shortcuts::SCHEME {
                // Our own shortcut channel (see shortcuts.rs): act on it, never open a window.
                if let Some(s) = shortcuts::parse(&url, &token) {
                    deliver(&app_new, s);
                }
                return NewWindowResponse::Deny;
            }
            popup::route(&app_new, url, features)
        })
        .on_page_load(move |wv, payload| {
            let id = wv.label().to_string();
            let url = payload.url().to_string();
            let loading = matches!(payload.event(), PageLoadEvent::Started);
            if url != "about:blank" {
                if loading {
                    watch(&app_page, &wd, &id);
                } else {
                    wd.finish(&id);
                }
            }
            if shared && !loading && url != "about:blank" {
                urls_page
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id.clone(), url.clone());
                if let Some(st) = app_hist.try_state::<AppState>() {
                    st.record_visit(&url);
                    // Keep the tab's saved address current, so it restores where you left off.
                    st.edit_workspace(|w| w.update_tab(&id, Some(&url), None));
                }
            }
            let _ = app_page.emit_to("ui", "session-page", PageEvent { id, url, loading });
        })
        .on_document_title_changed(move |wv, title| {
            let id = wv.label().to_string();
            let _ = app_title.emit_to(
                "ui",
                "session-title",
                TitleEvent {
                    id: id.clone(),
                    title: title.clone(),
                },
            );
            if shared {
                let url = urls_title
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&id)
                    .cloned();
                if let Some(st) = app_title.try_state::<AppState>() {
                    st.edit_workspace(|w| w.update_tab(&id, None, Some(&title)));
                    if let Some(url) = url {
                        st.set_history_title(&url, &title);
                    }
                }
            }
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
        let (app_flags, flag_id) = (self.app.clone(), session.id.clone());
        platform::observe(&wv, move |flags| {
            let _ = app_flags.emit_to(
                "ui",
                "session-flags",
                FlagsEvent {
                    id: flag_id.clone(),
                    flags,
                },
            );
        });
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
                mode: Mode::Active,
                shared,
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
            if !l.visible || l.mode != Mode::Active {
                // Showing wakes a paused page and lifts the memory limit.
                platform::apply(&wv, Mode::Active);
                *l = Live {
                    visible: true,
                    since: Instant::now(),
                    mode: Mode::Active,
                    shared: l.shared,
                };
            }
        }
    }

    fn hide(&self, id: &str) {
        let wv = self.app.get_webview(id);
        if let Some(wv) = &wv {
            let _ = wv.hide();
        }
        if let Some(l) = self.live().get_mut(id) {
            if l.visible {
                // Not suspended yet (a chat may still be answering), but told to use less memory.
                if let Some(wv) = &wv {
                    platform::apply(wv, Mode::Low);
                }
                *l = Live {
                    visible: false,
                    since: Instant::now(),
                    mode: Mode::Low,
                    shared: l.shared,
                };
            }
        }
    }

    pub fn close(&self, id: &str) {
        self.watchdog.finish(id);
        self.last_url
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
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
        let live = self.live();
        let hidden = live
            .iter()
            .filter(|(_, l)| !l.visible && l.since.elapsed() >= older_than);
        hidden.map(|(k, _)| k.clone()).collect()
    }

    /// Pause sessions that have been hidden for `older_than`. They resume when shown again.
    pub fn suspend_idle(&self, older_than: Duration) -> Vec<String> {
        let ids = select_idle(self.live().iter(), older_than, Mode::Low);
        for id in &ids {
            if let Some(wv) = self.app.get_webview(id) {
                platform::apply(&wv, Mode::Suspended);
            }
            if let Some(l) = self.live().get_mut(id) {
                l.mode = Mode::Suspended;
            }
        }
        ids
    }

    /// (webview id, vault key) pairs to read cookies from. A paused page may never answer, so it is
    /// skipped (its cookies were saved before it was paused, and a paused page cannot change them).
    pub fn cookie_sources(&self) -> Vec<(String, String)> {
        pick_sources(self.live().iter())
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

    /// Give keyboard focus to a session's page (after switching to it).
    pub fn focus(&self, id: &str) {
        if let Some(wv) = self.app.get_webview(id) {
            let _ = wv.set_focus();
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

    fn live(visible: bool, ago: u64, mode: Mode) -> Live {
        Live {
            visible,
            since: Instant::now()
                .checked_sub(Duration::from_secs(ago))
                .unwrap(),
            mode,
            shared: false,
        }
    }

    #[test]
    fn only_long_hidden_low_power_sessions_are_suspended() {
        let (a, b, c, d) = (
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "d".to_string(),
        );
        let (la, lb, lc, ld) = (
            live(false, 700, Mode::Low),
            live(false, 60, Mode::Low),
            live(true, 900, Mode::Active),
            live(false, 900, Mode::Suspended),
        );
        let entries = [(&a, &la), (&b, &lb), (&c, &lc), (&d, &ld)];
        let ready = select_idle(entries.iter().copied(), Duration::from_secs(600), Mode::Low);
        assert_eq!(ready, vec!["a".to_string()]); // b too recent, c is on screen, d already paused
    }

    #[test]
    fn one_shared_jar_and_one_jar_per_isolated_session() {
        let mk = |shared, mode| Live {
            shared,
            ..live(false, 0, mode)
        };
        let names = ["a", "b", "c", "d", "e"].map(String::from);
        let lives = [
            mk(true, Mode::Low),
            mk(true, Mode::Active),
            mk(false, Mode::Active),
            mk(false, Mode::Suspended),
            mk(true, Mode::Suspended),
        ];
        let got = pick_sources(names.iter().zip(lives.iter()));
        assert_eq!(
            got,
            vec![
                ("a".to_string(), SHARED_KEY.to_string()),
                ("c".to_string(), "c".to_string())
            ]
        );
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
