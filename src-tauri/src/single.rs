//! One running copy per data folder. A second copy would delete the first one's engine working
//! folder at startup and write over its files, so it asks the first to come forward and exits.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use url::Url;

const LOCK: &str = "instance.lock";
const SHOW: &str = "instance.show";
/// Longer than an exit can take while it saves logins.
const HAND_OVER: Duration = Duration::from_secs(12);

/// The data folder and the lock on it, held until the process ends (however it ends).
static HELD: OnceLock<(PathBuf, File)> = OnceLock::new();

/// Web addresses Windows asked us to open, waiting for the interface to take them.
static LINKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Only web addresses: whatever else is on a command line is ignored.
fn links_in<S: AsRef<str>>(args: impl Iterator<Item = S>) -> Vec<String> {
    args.filter_map(|a| Url::parse(a.as_ref().trim()).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(String::from)
        .take(20)
        .collect()
}

fn queue(links: Vec<String>) {
    if let Ok(mut waiting) = LINKS.lock() {
        waiting.extend(links);
    }
}

/// Were any given at the start?
pub fn has_links() -> bool {
    LINKS.lock().is_ok_and(|l| !l.is_empty())
}

/// The interface collects them. Refused while locked, so they wait for the unlock.
#[tauri::command]
pub fn take_links() -> Vec<String> {
    LINKS
        .lock()
        .map(|mut w| std::mem::take(&mut *w))
        .unwrap_or_default()
}

/// Windows lets only the person choose the default browser; this opens the page where they do.
#[tauri::command]
pub fn open_default_apps() -> Result<(), String> {
    tauri_plugin_opener::open_url(
        "ms-settings:defaultapps?registeredAppUser=Threadix",
        None::<&str>,
    )
    .map_err(|e| e.to_string())
}

enum Claim {
    First(File),
    Second,
    /// The folder cannot be locked (read-only drive, unusual file system): run unguarded.
    Unguarded,
}

fn claim(dir: &Path) -> Claim {
    let _ = fs::create_dir_all(dir);
    let Ok(file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK))
    else {
        return Claim::Unguarded;
    };
    match file.try_lock() {
        Ok(()) => Claim::First(file),
        Err(TryLockError::WouldBlock) => Claim::Second,
        Err(_) => Claim::Unguarded,
    }
}

/// The folder `Store` will use, worked out before Tauri exists.
pub fn data_dir() -> Option<PathBuf> {
    crate::portable::data_dir().or_else(|| {
        cfg!(windows)
            .then(|| std::env::var_os("APPDATA"))
            .flatten()
            .map(|a| PathBuf::from(a).join(crate::vault::IDENTIFIER))
    })
}

/// Call first thing in `run`. False means another copy has this data folder: exit at once,
/// having touched nothing.
pub fn first_instance() -> bool {
    let links = links_in(std::env::args().skip(1));
    let Some(dir) = data_dir() else {
        queue(links);
        return true;
    };
    match claim_or_hand_over(&dir, HAND_OVER, &links.join("\n")) {
        Claim::First(file) => {
            let _ = fs::remove_file(dir.join(SHOW)); // left over from an earlier run
            let _ = HELD.set((dir, file));
            queue(links);
            true
        }
        Claim::Second => false,
        Claim::Unguarded => {
            queue(links);
            true
        }
    }
}

/// When another copy holds the folder, asks it to come forward. A copy that is shutting down does
/// not answer, so this waits for it to finish and then takes its place.
fn claim_or_hand_over(dir: &Path, patience: Duration, links: &str) -> Claim {
    let first = claim(dir);
    if !matches!(first, Claim::Second) {
        return first;
    }
    let show = dir.join(SHOW);
    if fs::write(&show, links).is_err() {
        return Claim::Second;
    }
    let until = Instant::now() + patience;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
        if !show.exists() {
            break; // the running copy took the request
        }
        let again = claim(dir);
        if !matches!(again, Claim::Second) {
            return again;
        }
    }
    Claim::Second
}

/// Brings the window forward if a second copy asked for it.
pub fn answer(app: &AppHandle) {
    let Some((dir, _)) = HELD.get() else { return };
    if crate::vault::exiting() {
        return; // leave the request, so the new copy waits for this one to finish
    }
    let show = dir.join(SHOW);
    let asked = fs::read_to_string(&show).unwrap_or_default();
    if fs::remove_file(show).is_ok() {
        let links = links_in(asked.lines());
        if !links.is_empty() {
            queue(links);
            crate::util::emit_ui(app, "app://links", ());
        }
        if let Some(w) = app.get_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_copy_holds_a_data_folder() {
        let d = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let Claim::First(held) = claim(d.path()) else {
            panic!("the first copy gets the folder");
        };
        assert!(matches!(claim(d.path()), Claim::Second));
        assert!(
            matches!(claim(other.path()), Claim::First(_)),
            "another folder is free"
        );
        drop(held);
        assert!(
            matches!(claim(d.path()), Claim::First(_)),
            "free again after exit"
        );
    }

    #[test]
    fn a_new_copy_takes_over_from_one_that_is_closing() {
        let d = tempfile::tempdir().unwrap();
        let Claim::First(held) = claim(d.path()) else {
            panic!("the first copy gets the folder");
        };
        let closing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        let next = claim_or_hand_over(d.path(), Duration::from_secs(5), "");
        assert!(matches!(next, Claim::First(_)));
        closing.join().unwrap();
    }

    #[test]
    fn only_web_addresses_are_opened_from_a_command_line() {
        let args = [
            "--flag",
            "https://a.com/x?y=1",
            "file:///c:/x",
            "javascript:1",
            "C:\\a.txt",
        ];
        assert_eq!(links_in(args.iter()), vec!["https://a.com/x?y=1"]);
    }
}
