//! Diagnostics: a small log and the report behind "Copy diagnostics".
//!
//! Nothing private can get in. Log lines are a time, a fixed word and at most one number: the
//! word is a `&'static str`, so the compiler refuses a web address, a title or a name. The notes
//! the storage layers keep are shortened to plain sentences and anything that looks like a path,
//! an address or a secret is replaced before it is kept. The report is built from counts and
//! settings, never from page data.
//!
//! The log's size limit is a setting (`diagLogKilobytes`, 0 = no log), read every second by the
//! power ticker, so a change applies at once; the default lives in `src/diag-defaults.json`.

use crate::{
    power, security, store::Store, util::is_content_label, vault, workspace::WorkspaceState,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, MutexGuard, OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

const MAX_KILOBYTES: u64 = 4096;
const KEEP_NOTES: usize = 50;
const REPORT_LOG_LINES: usize = 40;
/// A word this long without spaces is more likely a key or token than a sentence.
const LONGEST_PLAIN_WORD: usize = 24;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Defaults {
    diag_log_kilobytes: u64,
}

/// Shared with the interface, so the default is written down once.
fn default_kilobytes() -> u64 {
    serde_json::from_str::<Defaults>(include_str!("../../src/diag-defaults.json"))
        .unwrap_or_default()
        .diag_log_kilobytes
}

/// The log size limit in kilobytes. A missing or unreadable value is the default; 0 is no log.
pub fn cap_kilobytes(settings: &Map<String, Value>) -> u64 {
    settings
        .get("diagLogKilobytes")
        .and_then(Value::as_f64)
        .map_or_else(default_kilobytes, |n| {
            n.clamp(0.0, MAX_KILOBYTES as f64).floor() as u64
        })
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- the log ---------------------------------------------------------------------------------

/// One current file and one old copy, so the log never grows past about twice its limit.
pub struct Log {
    path: PathBuf,
    old: PathBuf,
    busy: Mutex<()>,
}

impl Log {
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("diag.log"),
            old: dir.join("diag.old"),
            busy: Mutex::new(()),
        }
    }

    /// Adds a line. When it would not fit in `cap_bytes`, the current file becomes the old copy.
    pub fn append(&self, line: &str, cap_bytes: u64) -> std::io::Result<()> {
        if cap_bytes == 0 {
            return Ok(());
        }
        let _one_at_a_time = guard(&self.busy);
        let size = fs::metadata(&self.path).map_or(0, |m| m.len());
        if size > 0 && size + line.len() as u64 + 1 > cap_bytes {
            let _ = fs::remove_file(&self.old); // Windows cannot rename over a file
            fs::rename(&self.path, &self.old)?;
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{line}")
    }

    /// The newest `max` lines, oldest first.
    pub fn tail(&self, max: usize) -> Vec<String> {
        let _one_at_a_time = guard(&self.busy);
        let read = |p: &Path| fs::read_to_string(p).unwrap_or_default();
        let all = format!("{}{}", read(&self.old), read(&self.path));
        let lines: Vec<&str> = all.lines().collect();
        lines[lines.len().saturating_sub(max)..]
            .iter()
            .map(|l| (*l).to_string())
            .collect()
    }
}

static LOG: OnceLock<Log> = OnceLock::new();
static CAP_KB: AtomicU64 = AtomicU64::new(0);
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// A lock emptied memory while a save was failing, and the person has not been told yet.
static LOST: AtomicBool = AtomicBool::new(false);

/// Call once in `setup`, after the data folder exists.
pub fn init(dir: &Path) {
    CAP_KB.store(default_kilobytes(), Ordering::SeqCst);
    let _ = LOG.set(Log::new(dir));
    event("start");
}

/// Called every second with the settings while unlocked, so a new limit applies at once.
pub fn apply_settings(settings: &Map<String, Value>) {
    CAP_KB.store(cap_kilobytes(settings), Ordering::SeqCst);
}

fn write(line: String) {
    if let Some(log) = LOG.get() {
        // A full or pulled disk must never take the app down with it.
        let _ = log.append(&line, CAP_KB.load(Ordering::SeqCst) * 1024);
    }
}

fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Records that something happened. `what` is a fixed word, never data.
pub fn event(what: &'static str) {
    write(format!("{} {what}", seconds()));
}

/// Same, with one number (a count).
pub fn event_n(what: &'static str, n: u64) {
    write(format!("{} {what} {n}", seconds()));
}

/// The lock emptied memory with changes the disk had refused: they are gone. The next unlock tells
/// the interface (`storage://lost`); the details are in the notes.
pub fn lost_on_lock() {
    LOST.store(true, Ordering::SeqCst);
    event("lock-lost");
}

/// Whether `lost_on_lock` happened since the last time this was asked.
pub fn take_lost() -> bool {
    LOST.swap(false, Ordering::SeqCst)
}

/// Hooks the lock so locking and unlocking are logged. Call once in `setup`.
pub fn install(app: &AppHandle) {
    let Some(sec) = app.try_state::<security::Security>() else {
        return;
    };
    sec.on_lock(|reason| {
        event(match reason {
            security::Reason::Idle => "lock-idle",
            security::Reason::User => "lock",
        });
    });
    let a = app.clone();
    sec.on_unlock(move || {
        event("unlock");
        if take_lost() {
            crate::util::emit_ui(&a, "storage://lost", serde_json::json!({}));
        }
    });
}

// ---- notes -----------------------------------------------------------------------------------

/// A note as plain words. Anything that looks like a path, an address, an account or a secret is
/// replaced, because the sentences come from error texts that could carry one.
pub fn scrub(note: &str) -> String {
    note.split_whitespace()
        .map(|word| {
            let odd = word.contains("://")
                || word.contains('\\')
                || word.contains('/')
                || word.contains('@')
                || word.len() > LONGEST_PLAIN_WORD
                || word.as_bytes().get(1) == Some(&b':')
                    && word.as_bytes()[0].is_ascii_alphabetic();
            if odd {
                "[removed]"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn keep(note: &str) {
    let note = scrub(note);
    let mut notes = guard(&NOTES);
    if notes.last() != Some(&note) {
        notes.push(note);
    }
    let extra = notes.len().saturating_sub(KEEP_NOTES);
    notes.drain(..extra);
}

/// Moves what the storage layers want the person told into this module's own list, so it is not
/// lost when a report is copied (taking it clears it there) and does not pile up unseen.
pub fn collect_notes(app: &AppHandle) {
    let mut fresh = vault::take_notes(app);
    if let Some(ws) = app.try_state::<WorkspaceState>() {
        fresh.extend(ws.take_notes());
    }
    if !fresh.is_empty() {
        event_n("notes", fresh.len() as u64);
    }
    for note in &fresh {
        keep(note);
    }
}

// ---- the report ------------------------------------------------------------------------------

/// Everything the report says, gathered. Kept apart from the text so the text can be tested.
#[derive(Default)]
pub struct Facts {
    pub version: String,
    pub tauri: String,
    pub engine: Option<String>,
    pub os: String,
    pub arch: String,
    pub memory_mb: Option<u64>,
    pub portable: bool,
    pub unlocked: bool,
    pub lock: Option<u64>,
    pub lock_wait: Option<u64>,
    pub suspend: Option<u64>,
    pub unload: Option<u64>,
    pub log_kb: u64,
    pub pages: usize,
    pub notes: Vec<String>,
    pub log: Vec<String>,
}

fn minutes(m: Option<u64>) -> String {
    m.map_or_else(|| "never".to_string(), |m| format!("{m} min"))
}

pub fn render(f: &Facts) -> String {
    let mut out = String::from(
        "Threadix diagnostics\nNo web addresses, page titles, names or saved data are included.\n\n",
    );
    let mut line = |label: &str, value: String| out.push_str(&format!("{label}: {value}\n"));
    line("Version", f.version.clone());
    line("Tauri", f.tauri.clone());
    line(
        "Web engine",
        f.engine.clone().unwrap_or_else(|| "unknown".into()),
    );
    line("System", format!("{} {}", f.os, f.arch));
    line(
        "Memory",
        f.memory_mb
            .map_or_else(|| "unknown".into(), |m| format!("{m} MB")),
    );
    line(
        "Edition",
        if f.portable { "portable" } else { "installed" }.into(),
    );
    line(
        "State",
        if f.unlocked { "unlocked" } else { "locked" }.into(),
    );
    line("Auto-lock", minutes(f.lock));
    line("Wait for saving before locking", minutes(f.lock_wait));
    line("Pause hidden pages", minutes(f.suspend));
    line("Unload hidden pages", minutes(f.unload));
    line(
        "Log size limit",
        if f.log_kb == 0 {
            "no log".into()
        } else {
            format!("{} KB", f.log_kb)
        },
    );
    line("Open pages", f.pages.to_string());
    out.push_str("\nNotes\n");
    if f.notes.is_empty() {
        out.push_str("  none\n");
    }
    for n in &f.notes {
        out.push_str(&format!("  {n}\n"));
    }
    out.push_str("\nRecent events (time in seconds since 1970, then what happened)\n");
    if f.log.is_empty() {
        out.push_str("  none\n");
    }
    for l in &f.log {
        out.push_str(&format!("  {l}\n"));
    }
    out
}

fn as_minutes(d: Option<std::time::Duration>) -> Option<u64> {
    d.map(|d| d.as_secs() / 60)
}

fn gather(app: &AppHandle) -> Facts {
    collect_notes(app);
    let settings = app
        .try_state::<Store>()
        .and_then(|s| s.snapshot_checked().ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let limits = power::limits(&settings);
    let mut sys = sysinfo::System::new().ok();
    let memory_mb = sys.as_mut().map(|s| {
        s.refresh_memory();
        s.total_memory() / (1024 * 1024)
    });
    Facts {
        version: env!("CARGO_PKG_VERSION").into(),
        tauri: tauri::VERSION.into(),
        engine: tauri::webview_version().ok(),
        os: format!(
            "{} {}",
            std::env::consts::OS,
            sysinfo::System::long_os_version().unwrap_or_default()
        )
        .trim()
        .into(),
        arch: std::env::consts::ARCH.into(),
        memory_mb,
        portable: crate::portable::is_portable(),
        unlocked: app
            .try_state::<security::Security>()
            .is_some_and(|s| s.is_unlocked()),
        lock: as_minutes(limits.lock),
        lock_wait: as_minutes(limits.lock_wait),
        suspend: as_minutes(limits.suspend),
        unload: as_minutes(limits.unload),
        log_kb: cap_kilobytes(&settings),
        pages: app
            .webviews()
            .keys()
            .filter(|l| is_content_label(l))
            .count(),
        notes: guard(&NOTES).clone(),
        log: LOG
            .get()
            .map(|l| l.tail(REPORT_LOG_LINES))
            .unwrap_or_default(),
    }
}

/// The text behind "Copy diagnostics".
pub fn report(app: &AppHandle) -> String {
    render(&gather(app))
}

#[tauri::command]
pub async fn diag_report(app: AppHandle) -> Result<String, String> {
    Ok(report(&app))
}

#[cfg(test)]
#[path = "diag_tests.rs"]
mod diag_tests;
