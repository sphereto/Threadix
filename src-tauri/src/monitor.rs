//! Background monitoring: errors, warnings, failed operations, crashes and slow steps, written as
//! readable JSON lines to `<data>/diagnostics/`, with the state of the app at the time. These files
//! are not encrypted, so no web address is ever written to them (`without_addresses`). It can be
//! turned off in Settings, and it is capped in size.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

static MONITOR: OnceLock<Monitor> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(true);
/// 0 errors only, 1 and warnings, 2 and everything (slow steps too).
static LEVEL: AtomicU64 = AtomicU64::new(2);
static CAP_MB: AtomicU64 = AtomicU64::new(50);
static SEQ: AtomicU64 = AtomicU64::new(0);

struct Monitor {
    dir: PathBuf,
    session: String,
    lock: Mutex<()>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// `(year, month, day, hour, minute, second, millisecond)` in UTC.
fn civil(ms: u64) -> (i64, u64, u64, u64, u64, u64, u64) {
    let z = (ms / 86_400_000) as i64 + 719_468;
    let secs = ms / 1000 % 86_400;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe as i64 + era * 400 + i64::from(month <= 2);
    (
        year,
        month,
        day,
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        ms % 1000,
    )
}

fn iso(ms: u64) -> String {
    let (y, mo, d, h, mi, s, f) = civil(ms);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{f:03}Z")
}

fn day_file(ms: u64) -> String {
    let (y, mo, d, ..) = civil(ms);
    format!("events-{y:04}-{mo:02}-{d:02}.jsonl")
}

fn rank(level: &str) -> u64 {
    match level {
        "error" => 0,
        "warn" => 1,
        _ => 2,
    }
}

impl Monitor {
    fn new(base: &Path) -> Option<Self> {
        let dir = base.join("diagnostics");
        fs::create_dir_all(&dir).ok()?;
        Some(Self {
            dir,
            session: format!("{:x}", now_ms()),
            lock: Mutex::new(()),
        })
    }

    fn append(&self, ms: u64, line: &str) {
        let Ok(_guard) = self.lock.lock() else { return };
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(day_file(ms)))
        {
            let _ = writeln!(file, "{line}");
        }
    }

    /// Deletes the oldest day files until the folder is under `cap` bytes. Today's file stays.
    fn trim(&self, cap: u64, today: &str) {
        let Ok(_guard) = self.lock.lock() else { return };
        let mut files: Vec<(String, u64)> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.ends_with(".jsonl")
                    .then(|| (name, e.metadata().map_or(0, |m| m.len())))
            })
            .collect();
        files.sort();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        for (name, size) in files {
            if total <= cap || name == today {
                break;
            }
            if fs::remove_file(self.dir.join(&name)).is_ok() {
                total -= size;
            }
        }
    }
}

/// Starts monitoring. A session that did not end cleanly last time is recorded as a crash.
pub fn init(base: &Path) {
    let Some(monitor) = Monitor::new(base) else {
        return;
    };
    let marker = monitor.dir.join("session.json");
    let previous = fs::read_to_string(&marker)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let _ = fs::write(
        &marker,
        json!({ "session": monitor.session, "started": iso(now_ms()), "ended": false, "version": env!("CARGO_PKG_VERSION"), "os": std::env::consts::OS }).to_string(),
    );
    let _ = MONITOR.set(monitor);
    if let Some(prev) = previous.filter(|p| p["ended"] == json!(false)) {
        log(
            "error",
            "unclean-exit",
            "The last session ended without closing properly (a crash, a kill or a power cut)",
            json!({ "previous": prev }),
        );
    }
    let chained = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log("error", "panic", &info.to_string(), json!({}));
        chained(info);
    }));
}

pub fn log(level: &str, kind: &str, message: &str, detail: Value) {
    let Some(monitor) = MONITOR.get() else { return };
    if !ENABLED.load(Ordering::Relaxed) || rank(level) > LEVEL.load(Ordering::Relaxed) {
        return;
    }
    let ms = now_ms();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let detail = if detail.to_string().len() > 16_000 {
        json!({ "truncated": true })
    } else {
        detail
    };
    let message: String = message.chars().take(4000).collect();
    let line = json!({ "t": iso(ms), "session": monitor.session, "seq": seq, "level": level, "kind": kind, "message": message, "detail": detail });
    monitor.append(ms, &line.to_string());
    if seq % 200 == 199 {
        monitor.trim(CAP_MB.load(Ordering::Relaxed) * 1_048_576, &day_file(ms));
    }
}

/// Marks the session as ended properly.
pub fn on_run_event(event: &tauri::RunEvent) {
    if let (tauri::RunEvent::Exit, Some(monitor)) = (event, MONITOR.get()) {
        let _ = fs::write(
            monitor.dir.join("session.json"),
            json!({ "session": monitor.session, "ended": true, "endedAt": iso(now_ms()), "version": env!("CARGO_PKG_VERSION") }).to_string(),
        );
    }
}

/// Replaces every web address, in an error's text say, by `[address]`.
fn without_addresses(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
        let start = rest[..at].rfind(|c| !word(c)).map_or(0, |i| {
            i + rest[i..].chars().next().map_or(1, char::len_utf8)
        });
        let end = rest[at..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | ')'))
            .map_or(rest.len(), |i| at + i);
        // the interface's own files, which a stack trace is made of
        if rest[at + 3..end].starts_with("tauri.localhost") {
            out.push_str(&rest[..end]);
        } else {
            out.push_str(&rest[..start]);
            out.push_str("[address]");
        }
        rest = &rest[end..];
    }
    out + rest
}

fn scrub(v: &mut Value) {
    match v {
        Value::String(s) => *s = without_addresses(s),
        Value::Array(a) => a.iter_mut().for_each(scrub),
        Value::Object(o) => o.values_mut().for_each(scrub),
        _ => {}
    }
}

// Off the main thread: it writes to a file.
#[tauri::command(async)]
pub fn monitor_log(level: String, kind: String, message: String, detail: Option<Value>) {
    let mut detail = detail.unwrap_or(Value::Null);
    scrub(&mut detail);
    log(&level, &kind, &without_addresses(&message), detail);
}

#[tauri::command]
pub fn monitor_configure(enabled: bool, level: String, cap_mb: u64) {
    ENABLED.store(enabled, Ordering::Relaxed);
    LEVEL.store(
        match level.as_str() {
            "error" => 0,
            "warn" => 1,
            _ => 2,
        },
        Ordering::Relaxed,
    );
    CAP_MB.store(cap_mb.clamp(5, 1000), Ordering::Relaxed);
    if let Some(monitor) = MONITOR.get() {
        monitor.trim(cap_mb.clamp(5, 1000) * 1_048_576, &day_file(now_ms()));
    }
}

#[tauri::command]
pub fn monitor_status() -> Value {
    let Some(monitor) = MONITOR.get() else {
        return Value::Null;
    };
    let (mut files, mut bytes) = (0u64, 0u64);
    for entry in fs::read_dir(&monitor.dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().ends_with(".jsonl") {
            files += 1;
            bytes += entry.metadata().map_or(0, |m| m.len());
        }
    }
    json!({ "dir": monitor.dir.to_string_lossy(), "files": files, "bytes": bytes })
}

#[tauri::command]
pub fn monitor_open_folder() -> Result<(), String> {
    let monitor = MONITOR.get().ok_or("Monitoring has not started.")?;
    tauri_plugin_opener::open_path(monitor.dir.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn monitor_clear() -> u64 {
    let Some(monitor) = MONITOR.get() else {
        return 0;
    };
    let Ok(_guard) = monitor.lock.lock() else {
        return 0;
    };
    fs::read_dir(&monitor.dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name().to_string_lossy().ends_with(".jsonl") && fs::remove_file(e.path()).is_ok()
        })
        .count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_address_reaches_the_file() {
        for (text, kept) in [
            (
                "failed: https://a.example/x?token=1 again",
                "failed: [address] again",
            ),
            ("(\"blob:https://b.example/1\")", "(\"blob:[address]\")"),
            ("é→http://a.example", "é→[address]"),
            (
                "at f (http://tauri.localhost/a.js:1:2)",
                "at f (http://tauri.localhost/a.js:1:2)",
            ),
            ("nothing here", "nothing here"),
        ] {
            assert_eq!(without_addresses(text), kept);
        }
        let mut v = json!({ "a": ["https://a.example/"], "n": 1 });
        scrub(&mut v);
        assert_eq!(v, json!({ "a": ["[address]"], "n": 1 }));
    }

    #[test]
    fn dates_are_right() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_700_000_000_000), "2023-11-14T22:13:20.000Z");
        assert_eq!(day_file(1_709_164_800_000), "events-2024-02-29.jsonl");
    }

    #[test]
    fn the_oldest_files_go_first_and_today_stays() {
        let base = std::env::temp_dir().join(format!("tx-monitor-{}", now_ms()));
        let monitor = Monitor::new(&base).unwrap();
        for day in [
            "events-2026-01-01.jsonl",
            "events-2026-01-02.jsonl",
            "events-2026-01-03.jsonl",
        ] {
            fs::write(monitor.dir.join(day), vec![b'x'; 1000]).unwrap();
        }
        monitor.trim(1500, "events-2026-01-03.jsonl");
        assert!(!monitor.dir.join("events-2026-01-01.jsonl").exists());
        assert!(!monitor.dir.join("events-2026-01-02.jsonl").exists());
        assert!(monitor.dir.join("events-2026-01-03.jsonl").exists());
        monitor.append(1_700_000_000_000, "{}");
        assert!(monitor.dir.join("events-2023-11-14.jsonl").exists());
        let _ = fs::remove_dir_all(base);
    }
}
