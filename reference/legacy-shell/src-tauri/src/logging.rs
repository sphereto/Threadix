//! A small file log in `<data>/logs/threadix.log`, rotated at 1 MB (one old copy is kept).
//! It never records secrets, cookie values or full addresses: only session ids and events.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BYTES: u64 = 1_000_000;

/// "2023-11-14 22:13:20Z" from Unix seconds (UTC), without pulling in a date crate.
pub fn utc(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn rotate_if_needed(path: &Path, max: u64) {
    if fs::metadata(path).map(|m| m.len() > max).unwrap_or(false) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        let _ = fs::rename(path, PathBuf::from(old));
    }
}

struct FileLogger {
    path: PathBuf,
    file: Mutex<Option<File>>,
}

impl Log for FileLogger {
    fn enabled(&self, m: &Metadata) -> bool {
        // Our own code at Info; dependencies only when they have something wrong to say.
        m.level()
            <= if m.target().starts_with("threadix") {
                Level::Info
            } else {
                Level::Warn
            }
    }

    fn log(&self, r: &Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let line = format!("{} {:<5} {}\n", utc(now), r.level(), r.args());
        let mut guard = self.file.lock().unwrap_or_else(|e| e.into_inner());
        if guard
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .is_some_and(|m| m.len() > MAX_BYTES)
        {
            *guard = None;
            rotate_if_needed(&self.path, MAX_BYTES);
        }
        if guard.is_none() {
            *guard = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .ok();
        }
        if let Some(f) = guard.as_mut() {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

/// Logging must never stop the app from starting, so every failure here is ignored.
pub fn init(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let path = dir.join("threadix.log");
    rotate_if_needed(&path, MAX_BYTES);
    let logger = FileLogger {
        path,
        file: Mutex::new(None),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
    std::panic::set_hook(Box::new(|info| log::error!("panic: {info}")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_dates() {
        assert_eq!(utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc(1_700_000_000), "2023-11-14 22:13:20Z");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00Z"); // leap day
        assert_eq!(utc(-1), "1969-12-31 23:59:59Z");
    }

    #[test]
    fn rotates_only_when_too_big() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("t.log");
        fs::write(&p, "x".repeat(10)).unwrap();
        rotate_if_needed(&p, 100);
        assert!(p.exists());
        rotate_if_needed(&p, 5);
        assert!(!p.exists() && d.path().join("t.log.1").exists());
    }
}
