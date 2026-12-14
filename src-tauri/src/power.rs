//! Locks when the computer is left alone, and suspends then unloads pages nobody can see.
//! All three times are settings, read every second, so a change applies at once.

use crate::{downloads::Downloads, idle, security, single, store::Store, util, vault};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, Webview};

const TICK: Duration = Duration::from_secs(1);
const MEMORY_EVERY_TICKS: u32 = 10;
/// Less free memory than this suspends hidden pages without waiting.
const LOW_MEMORY_PERCENT: u64 = 10;
const MAX_MINUTES: f64 = 1440.0;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Minutes {
    auto_lock_minutes: f64,
    suspend_after_minutes: f64,
    unload_after_minutes: f64,
}

/// Shared with the interface, so each default is written down once.
fn defaults() -> Minutes {
    serde_json::from_str(include_str!("../../src/power-defaults.json")).unwrap_or_default()
}

/// `None` means never.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Limits {
    pub lock: Option<Duration>,
    pub suspend: Option<Duration>,
    pub unload: Option<Duration>,
}

pub fn limits(settings: &Map<String, Value>) -> Limits {
    let d = defaults();
    let read = |key: &str, fallback: f64| {
        let minutes = settings
            .get(key)
            .and_then(Value::as_f64)
            .unwrap_or(fallback)
            .clamp(0.0, MAX_MINUTES)
            .floor() as u64;
        (minutes > 0).then(|| Duration::from_secs(minutes * 60))
    };
    let suspend = read("suspendAfterMinutes", d.suspend_after_minutes);
    let mut unload = read("unloadAfterMinutes", d.unload_after_minutes);
    if let (Some(s), Some(u)) = (suspend, unload) {
        unload = Some(u.max(s));
    }
    Limits {
        lock: read("autoLockMinutes", d.auto_lock_minutes),
        suspend,
        unload,
    }
}

#[derive(Default)]
struct Due {
    suspend: Vec<String>,
    unload: Vec<String>,
}

/// When each hidden page was first seen hidden, and whether it has been suspended since.
#[derive(Default)]
struct Hidden(HashMap<String, (Instant, bool)>);

impl Hidden {
    fn check(
        &mut self,
        views: &[(String, bool)],
        l: Limits,
        low_memory: bool,
        now: Instant,
    ) -> Due {
        self.0
            .retain(|label, _| views.iter().any(|(v, shown)| v == label && !shown));
        let mut due = Due::default();
        for (label, _) in views.iter().filter(|(_, shown)| !shown) {
            let (since, suspended) = self.0.entry(label.clone()).or_insert((now, false));
            let hidden_for = now.saturating_duration_since(*since);
            if l.unload.is_some_and(|u| hidden_for >= u) {
                due.unload.push(label.clone());
            } else if !*suspended && l.suspend.is_some_and(|s| low_memory || hidden_for >= s) {
                *suspended = true;
                due.suspend.push(label.clone());
            }
        }
        due
    }
}

fn low_memory(sys: &mut sysinfo::System) -> bool {
    sys.refresh_memory();
    sys.available_memory() < sys.total_memory() / 100 * LOW_MEMORY_PERCENT
}

/// The engine resumes a suspended page by itself when it is shown again.
#[cfg(windows)]
fn suspend(wv: &Webview) {
    #![allow(unsafe_code)]
    let _ = wv.with_webview(|platform| {
        use webview2_com::{
            Microsoft::Web::WebView2::Win32::ICoreWebView2_3, TrySuspendCompletedHandler,
        };
        use windows_core::Interface;
        // SAFETY: called on the thread that owns the controller, as `with_webview` guarantees.
        unsafe {
            let core = platform.controller().CoreWebView2();
            if let Ok(core) = core.and_then(|c| c.cast::<ICoreWebView2_3>()) {
                // Refusing (for example while the page plays sound) leaves it running.
                let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = core.TrySuspend(&done);
            }
        }
    });
}

#[cfg(not(windows))]
fn suspend(_: &Webview) {}

/// Closes a page that is not on screen (hidden, or behind the error panel). Its logins are saved first; if that is not possible it stays loaded.
pub(crate) fn unload(app: &AppHandle, label: &str) -> bool {
    let (Some(wv), Some(sec)) = (
        app.get_webview(label),
        app.try_state::<security::Security>(),
    ) else {
        return false;
    };
    if !vault::keep_cookies(app, &wv) || wv.close().is_err() {
        return false;
    }
    sec.forget_view(label);
    util::emit_ui(app, "view://unloaded", json!({ "label": label }));
    true
}

fn step(app: &AppHandle, hidden: &mut Hidden, low: bool) {
    let (Some(sec), Some(store)) = (
        app.try_state::<security::Security>(),
        app.try_state::<Store>(),
    ) else {
        return;
    };
    // While locked every page is hidden and nothing here applies.
    let settings = match store.snapshot_checked() {
        Ok(Value::Object(s)) if sec.is_unlocked() => s,
        _ => return hidden.0.clear(),
    };
    let l = limits(&settings);
    if let (Some(limit), Some(idle_for)) = (l.lock, idle::since_last_input()) {
        if idle_for >= limit {
            let _ = security::lock(app, security::Reason::Idle);
            return;
        }
    }
    let due = hidden.check(&sec.view_states(), l, low, Instant::now());
    for label in due.suspend {
        if let Some(wv) = app.get_webview(&label) {
            suspend(&wv);
        }
    }
    // Closing a page could cancel a download it started.
    let downloading = app.try_state::<Downloads>().is_some_and(|d| d.busy());
    if !downloading {
        for label in due.unload {
            if !unload(app, &label) {
                hidden.0.remove(&label); // try again after another full wait, not every second
            }
        }
    }
}

/// The portable data folder going away (a drive pulled out) and coming back.
struct Drive {
    folder: Option<std::path::PathBuf>,
    present: bool,
}

impl Drive {
    /// The new state, when it has just changed.
    fn changed(&mut self) -> Option<bool> {
        let present = self.folder.as_ref().is_none_or(|f| f.is_dir());
        (present != self.present).then(|| {
            self.present = present;
            present
        })
    }
}

fn check_drive(app: &AppHandle, drive: &mut Drive) {
    let Some(present) = drive.changed() else {
        return;
    };
    util::emit_ui(app, "storage://drive", json!({ "present": present }));
    if present {
        if let Some(store) = app.try_state::<Store>() {
            store.retry_saves();
        }
    }
}

/// Starts the once-a-second check. Call once in `setup`.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    // Looked up once: with the drive gone, the portable marker is gone too.
    let mut drive = Drive {
        folder: crate::portable::data_dir(),
        present: true,
    };
    std::thread::spawn(move || {
        let mut hidden = Hidden::default();
        let mut sys = sysinfo::System::new().ok();
        let (mut tick, mut low) = (0u32, false);
        loop {
            std::thread::sleep(TICK);
            single::answer(&app);
            check_drive(&app, &mut drive);
            if tick.is_multiple_of(MEMORY_EVERY_TICKS) {
                low = sys.as_mut().is_some_and(low_memory);
            }
            tick = tick.wrapping_add(1);
            step(&app, &mut hidden, low);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }
    fn mins(m: u64) -> Option<Duration> {
        Some(Duration::from_secs(m * 60))
    }

    #[test]
    fn a_data_folder_that_goes_and_returns_is_reported_once_each_way() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("data");
        std::fs::create_dir(&folder).unwrap();
        let mut drive = Drive {
            folder: Some(folder.clone()),
            present: true,
        };
        assert_eq!(drive.changed(), None);
        std::fs::remove_dir(&folder).unwrap();
        assert_eq!(drive.changed(), Some(false));
        assert_eq!(drive.changed(), None);
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(drive.changed(), Some(true));
    }

    #[test]
    fn missing_settings_use_the_shared_defaults() {
        assert_eq!(
            limits(&Map::new()),
            Limits {
                lock: mins(30),
                suspend: mins(10),
                unload: mins(60)
            }
        );
    }

    #[test]
    fn each_setting_changes_the_next_reading() {
        let l = limits(&settings(json!({
            "autoLockMinutes": 5, "suspendAfterMinutes": 0, "unloadAfterMinutes": 2
        })));
        assert_eq!(
            l,
            Limits {
                lock: mins(5),
                suspend: None,
                unload: mins(2)
            }
        );
        let l = limits(&settings(json!({
            "autoLockMinutes": 0, "suspendAfterMinutes": 20, "unloadAfterMinutes": 5
        })));
        assert_eq!(l.lock, None);
        assert_eq!(l.unload, mins(20), "raised to the suspend time");
        let l = limits(&settings(json!({
            "autoLockMinutes": 99999, "suspendAfterMinutes": -3, "unloadAfterMinutes": "soon"
        })));
        assert_eq!((l.lock, l.suspend, l.unload), (mins(1440), None, mins(60)));
    }

    #[test]
    fn hidden_pages_are_suspended_once_then_unloaded() {
        let l = limits(&Map::new());
        let views = [("tab-a".to_string(), false), ("tab-b".to_string(), true)];
        let start = Instant::now();
        let at = |m: u64| start + Duration::from_secs(m * 60);
        let mut h = Hidden::default();
        assert!(h.check(&views, l, false, at(0)).suspend.is_empty());
        assert_eq!(h.check(&views, l, false, at(10)).suspend, ["tab-a"]);
        assert!(h.check(&views, l, false, at(11)).suspend.is_empty());
        assert_eq!(h.check(&views, l, false, at(60)).unload, ["tab-a"]);

        // Shown again: the clock starts over.
        let shown = [("tab-a".to_string(), true)];
        h.check(&shown, l, false, at(61));
        assert!(h.check(&views, l, false, at(62)).suspend.is_empty());
    }

    #[test]
    fn low_memory_suspends_at_once_unless_suspending_is_off() {
        let views = [("tab-a".to_string(), false)];
        let now = Instant::now();
        let on = limits(&Map::new());
        assert_eq!(
            Hidden::default().check(&views, on, true, now).suspend,
            ["tab-a"]
        );
        let off = limits(&settings(json!({ "suspendAfterMinutes": 0 })));
        assert!(Hidden::default()
            .check(&views, off, true, now)
            .suspend
            .is_empty());
    }
}
