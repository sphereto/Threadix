//! Locks when the computer is left alone, and suspends then unloads pages nobody can see.
//! All three times are settings, read every second, so a change applies at once.

use crate::{diag, downloads::Downloads, idle, security, single, store::Store, util, vault};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    sync::Mutex,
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
    lock_wait_minutes: f64,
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
    /// How long the idle lock waits for a failing save to work again. `None`: lock at once.
    pub lock_wait: Option<Duration>,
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
        lock_wait: read("lockWaitMinutes", d.lock_wait_minutes),
        suspend,
        unload,
    }
}

/// Whether the idle lock happens now. While a save is failing the lock waits up to `lock_wait` for
/// it to work again, so the latest changes are not thrown away; then it locks anyway, so an
/// unattended computer never stays open. `held` remembers when the waiting began.
fn idle_lock_due(
    idle_for: Duration,
    l: Limits,
    failing: bool,
    held: &mut Option<Instant>,
    now: Instant,
) -> bool {
    let Some(limit) = l.lock else {
        *held = None;
        return false;
    };
    if idle_for < limit {
        *held = None;
        return false;
    }
    match (failing, l.lock_wait) {
        (true, Some(wait)) => now.duration_since(*held.get_or_insert(now)) >= wait,
        _ => {
            *held = None;
            true
        }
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

/// Pages the person wants left running (pinned tabs): never paused or unloaded.
static KEEP_AWAKE: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[tauri::command]
pub fn power_keep_awake(labels: Vec<String>) {
    if let Ok(mut keep) = KEEP_AWAKE.lock() {
        *keep = labels;
    }
}

/// A kept page is treated as if it were on screen.
fn keeping(mut views: Vec<(String, bool)>, keep: &[String]) -> Vec<(String, bool)> {
    for (label, shown) in &mut views {
        *shown |= keep.contains(label);
    }
    views
}

/// Whether the page is making sound that can be heard. Called from the power thread, never the main one.
#[cfg(windows)]
fn playing(wv: &Webview) -> bool {
    #![allow(unsafe_code)]
    let (tx, rx) = std::sync::mpsc::channel();
    let asked = wv.with_webview(move |platform| {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
        use windows_core::{Interface, BOOL};
        // SAFETY: called on the thread that owns the controller, as `with_webview` guarantees.
        unsafe {
            let (mut on, mut muted) = (BOOL::default(), BOOL::default());
            let core = platform
                .controller()
                .CoreWebView2()
                .and_then(|c| c.cast::<ICoreWebView2_8>());
            let read = core.and_then(|c| {
                c.IsMuted(&mut muted)?; // a muted page still counts as playing to the engine
                c.IsDocumentPlayingAudio(&mut on)
            });
            let _ = tx.send(read.is_ok() && on.as_bool() && !muted.as_bool());
        }
    });
    asked.is_ok() && rx.recv_timeout(Duration::from_millis(500)).unwrap_or(false)
}

#[cfg(not(windows))]
fn playing(_: &Webview) -> bool {
    false
}

/// The longest that playing holds the idle lock off. A page can play something nobody hears, and
/// must not keep an unattended computer open for ever.
const LONGEST_PLAYING: Duration = Duration::from_secs(4 * 3600);
/// How often to ask again while it does: every page is asked.
const ASK_AGAIN: Duration = Duration::from_secs(30);

/// Whether the idle lock waits because something is playing. `asked` is when the answer was last
/// yes, which holds for `ASK_AGAIN`.
fn held_by_sound(
    past_limit: Duration,
    asked: &mut Option<Instant>,
    now: Instant,
    playing: impl FnOnce() -> bool,
) -> bool {
    if past_limit >= LONGEST_PLAYING {
        return false;
    }
    if asked.is_some_and(|t| now.duration_since(t) < ASK_AGAIN) {
        return true;
    }
    *asked = playing().then_some(now);
    asked.is_some()
}

/// A video or music playing counts as somebody being there.
fn anything_playing(app: &AppHandle) -> bool {
    app.webviews()
        .iter()
        .any(|(label, wv)| util::is_content_label(label) && playing(wv))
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

/// Closes a page that is not on screen (hidden, or behind the error panel). Its logins stay in the
/// engine's folder.
pub(crate) fn unload(app: &AppHandle, label: &str) -> bool {
    let (Some(wv), Some(sec)) = (
        app.get_webview(label),
        app.try_state::<security::Security>(),
    ) else {
        return false;
    };
    crate::permissions::withdraw(app, label);
    if wv.close().is_err() {
        return false;
    }
    sec.forget_view(label);
    util::emit_ui(app, "view://unloaded", json!({ "label": label }));
    diag::event("page-unloaded");
    true
}

fn step(
    app: &AppHandle,
    hidden: &mut Hidden,
    held: &mut Option<Instant>,
    sound: &mut Option<Instant>,
    low: bool,
) {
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
    diag::apply_settings(&settings);
    let l = limits(&settings);
    // Without a password there is nothing to lock behind.
    let lock_after = l.lock.filter(|_| sec.has_password());
    if let (Some(limit), Some(idle_for)) = (lock_after, idle::since_last_input()) {
        let mut failing = idle_for >= limit && vault::saves_failing(app);
        if failing && l.lock_wait.is_some() {
            vault::retry_saves(app); // it may work again now
            failing = vault::saves_failing(app);
        }
        let was_held = held.is_some();
        let due = idle_lock_due(idle_for, l, failing, held, Instant::now());
        if held.is_some() && !was_held {
            diag::event("lock-held");
        }
        let past = idle_for.saturating_sub(limit);
        if due && !held_by_sound(past, sound, Instant::now(), || anything_playing(app)) {
            if failing {
                diag::event("lock-after-wait");
            }
            let _ = security::lock(app, security::Reason::Idle);
            return;
        }
    } else {
        *held = None;
    }
    let keep = KEEP_AWAKE.lock().map(|k| k.clone()).unwrap_or_default();
    let views = keeping(sec.view_states(), &keep);
    let due = hidden.check(&views, l, low, Instant::now());
    for label in due.suspend {
        if let Some(wv) = app.get_webview(&label) {
            suspend(&wv);
        }
    }
    // Closing a page could cancel a download it started.
    let downloading = app.try_state::<Downloads>().is_some_and(|d| d.busy());
    if !downloading {
        for label in due.unload {
            let audible = app.get_webview(&label).is_some_and(|wv| playing(&wv));
            if audible || !unload(app, &label) {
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
    diag::event(if present { "drive-back" } else { "drive-gone" });
    if present {
        vault::retry_saves(app);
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
        let mut held = None;
        let mut sound = None;
        let mut sys = sysinfo::System::new().ok();
        let (mut tick, mut low) = (0u32, false);
        loop {
            std::thread::sleep(TICK);
            single::answer(&app);
            check_drive(&app, &mut drive);
            if tick.is_multiple_of(MEMORY_EVERY_TICKS) {
                low = sys.as_mut().is_some_and(low_memory);
                diag::collect_notes(&app); // so they do not pile up unseen
            }
            tick = tick.wrapping_add(1);
            step(&app, &mut hidden, &mut held, &mut sound, low);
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
    fn sound_holds_the_lock_off_but_not_for_ever() {
        let t = Instant::now();
        let mut asked = None;
        let past = Duration::from_secs(1);
        assert!(!held_by_sound(past, &mut asked, t, || false));
        assert!(held_by_sound(past, &mut asked, t, || true));
        // not asked again at once, then asked
        assert!(held_by_sound(past, &mut asked, t, || unreachable!()));
        let later = t + ASK_AGAIN;
        assert!(!held_by_sound(past, &mut asked, later, || false));
        assert!(!held_by_sound(LONGEST_PLAYING, &mut asked, later, || true));
    }

    #[test]
    fn a_kept_page_counts_as_on_screen() {
        let views = vec![("tab-a".into(), false), ("tab-b".into(), false)];
        let out = keeping(views, &["tab-b".into()]);
        assert_eq!(out, vec![("tab-a".into(), false), ("tab-b".into(), true)]);
    }

    #[test]
    fn missing_settings_use_the_shared_defaults() {
        assert_eq!(
            limits(&Map::new()),
            Limits {
                lock: mins(30),
                lock_wait: mins(5),
                suspend: mins(10),
                unload: None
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
                lock_wait: mins(5),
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
        assert_eq!((l.lock, l.suspend, l.unload), (mins(1440), None, None));
    }

    fn l(lock: u64, wait: u64) -> Limits {
        limits(&settings(
            json!({ "autoLockMinutes": lock, "lockWaitMinutes": wait }),
        ))
    }

    #[test]
    fn the_wait_setting_is_read_each_time() {
        assert_eq!(l(30, 0).lock_wait, None);
        assert_eq!(l(30, 12).lock_wait, mins(12));
        assert_eq!(l(30, 99999).lock_wait, mins(1440));
    }

    #[test]
    fn the_idle_lock_waits_for_a_failing_save_then_locks_anyway() {
        let start = Instant::now();
        let at = |m: u64| start + Duration::from_secs(m * 60);
        let idle = |m: u64| Duration::from_secs(m * 60);
        let mut held = None;
        // Not idle long enough: nothing happens and nothing is held.
        assert!(!idle_lock_due(idle(29), l(30, 5), true, &mut held, at(0)));
        assert_eq!(held, None);
        // Idle, saves fine: locks at once.
        assert!(idle_lock_due(idle(30), l(30, 5), false, &mut held, at(0)));
        // Idle, saving fails: held, then locked after the wait, counted from the first hold.
        assert!(!idle_lock_due(idle(30), l(30, 5), true, &mut held, at(0)));
        assert_eq!(held, Some(at(0)));
        assert!(!idle_lock_due(idle(34), l(30, 5), true, &mut held, at(4)));
        assert!(idle_lock_due(idle(35), l(30, 5), true, &mut held, at(5)));
    }

    #[test]
    fn a_failing_save_does_not_delay_the_lock_when_waiting_is_off() {
        let mut held = None;
        let idle = Duration::from_secs(30 * 60);
        assert!(idle_lock_due(
            idle,
            l(30, 0),
            true,
            &mut held,
            Instant::now()
        ));
        assert_eq!(held, None);
    }

    #[test]
    fn the_wait_starts_over_when_the_person_returns_or_saving_works_again() {
        let start = Instant::now();
        let at = |m: u64| start + Duration::from_secs(m * 60);
        let idle = |m: u64| Duration::from_secs(m * 60);
        let mut held = None;
        assert!(!idle_lock_due(idle(30), l(30, 5), true, &mut held, at(0)));
        // Input: idle time resets.
        assert!(!idle_lock_due(idle(1), l(30, 5), true, &mut held, at(3)));
        assert_eq!(held, None);
        // Idle again and failing: a fresh wait.
        assert!(!idle_lock_due(idle(30), l(30, 5), true, &mut held, at(10)));
        assert!(!idle_lock_due(idle(34), l(30, 5), true, &mut held, at(14)));
        // Saving works again: the lock goes ahead, nothing is held.
        assert!(idle_lock_due(idle(35), l(30, 5), false, &mut held, at(15)));
        assert_eq!(held, None);
        // Auto-lock off: never.
        assert!(!idle_lock_due(idle(9999), l(0, 5), true, &mut held, at(16)));
    }

    #[test]
    fn hidden_pages_are_suspended_once_then_unloaded() {
        let l = limits(&settings(json!({ "unloadAfterMinutes": 60 }))); // off unless chosen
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
