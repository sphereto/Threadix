//! Where downloads go and what they are called. The webview does the transfer; we only choose the
//! destination: the user's Downloads folder, a safe file name, and never overwriting an old file.

use crate::state::AppState;
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{webview::DownloadEvent, AppHandle, Emitter, Manager};
use threadix_storage::{
    downloads::{Item, State as DlState},
    ids,
};

/// A file name that can't escape the folder or use characters Windows rejects.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "download".into()
    } else {
        trimmed.chars().take(180).collect()
    }
}

/// `report.pdf` -> `report (1).pdf` -> `report (2).pdf` until the name is free.
pub fn unique_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.into());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|c| !exists(c))
        .expect("endless range")
}

/// The final path for a download the page suggested as `suggested`.
pub fn destination(dir: &Path, suggested: &Path) -> PathBuf {
    let name = suggested
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    unique_path(dir, &safe_name(&name), |p| p.exists())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Tells the interface (and the downloads popout, which is its own webview) the list changed.
pub fn broadcast(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let list = state.downloads(|d| d.items.clone());
    let _ = app.emit_to("ui", "downloads-changed", &list);
    let _ = app.emit_to("popout", "downloads-changed", &list);
}

fn display_name(url: &tauri::Url, suggested: &Path) -> String {
    suggested
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .or_else(|| {
            url.path_segments()
                .and_then(|mut s| s.next_back())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "download".into())
}

#[derive(serde::Serialize, Clone)]
struct LegacyNote {
    name: String,
    ok: bool,
}

/// Wired into every page webview's `on_download`. Returns whether to allow the download.
pub fn handle(app: &AppHandle, event: DownloadEvent<'_>) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return true;
    };
    match event {
        DownloadEvent::Requested {
            url,
            destination: dest,
        } => {
            let dir = app
                .path()
                .download_dir()
                .unwrap_or_else(|_| std::env::temp_dir());
            let target = destination(&dir, &PathBuf::from(display_name(&url, dest)));
            let item = Item {
                id: ids::new_id("dl").unwrap_or_else(|_| format!("dl-{}", now_ms())),
                url: url.to_string(),
                file_name: target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "download".into()),
                host: url.host_str().unwrap_or("unknown").to_owned(),
                path: Some(target.to_string_lossy().into_owned()),
                state: DlState::Downloading,
                size: None,
                started_at: now_ms(),
            };
            *dest = target;
            state.edit_downloads(|d| d.start(item));
            broadcast(app);
            true
        }
        DownloadEvent::Finished { url, path, success } => {
            let size = path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len());
            let path_str = path.as_ref().map(|p| p.to_string_lossy().into_owned());
            let name = path
                .as_ref()
                .and_then(|p| p.file_name())
                .map_or_else(|| "file".to_string(), |n| n.to_string_lossy().into_owned());
            state.edit_downloads(|d| d.finish(url.as_str(), success, path_str, size));
            broadcast(app);
            let _ = app.emit_to("ui", "download", LegacyNote { name, ok: success });
            true
        }
        _ => true,
    }
}

/// Shows the file in Explorer with it selected.
pub fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let dir = path.parent().unwrap_or(path);
        webbrowser::open(&dir.to_string_lossy()).map_err(|e| e.to_string())
    }
}

/// Opens the file with the program Windows associates with it. Callers must have checked it is
/// not a program (`threadix_storage::downloads::is_risky`).
pub fn open_file(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        webbrowser::open(&path.to_string_lossy()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_escape_the_folder() {
        assert!(!safe_name("../../evil.exe").contains(['/', '\\']));
        assert!(!safe_name("a/b\\c:d.txt").contains(['/', '\\', ':']));
        assert_eq!(safe_name("   "), "download");
        assert_eq!(safe_name("..."), "download");
        assert_eq!(safe_name("ok name.pdf"), "ok name.pdf");
    }

    #[test]
    fn taken_names_get_a_number() {
        let taken = ["/d/a.pdf", "/d/a (1).pdf"];
        let exists = |p: &Path| taken.iter().any(|t| Path::new(t) == p);
        assert_eq!(
            unique_path(Path::new("/d"), "a.pdf", exists),
            PathBuf::from("/d/a (2).pdf")
        );
        assert_eq!(
            unique_path(Path::new("/d"), "b.pdf", exists),
            PathBuf::from("/d/b.pdf")
        );
        assert_eq!(
            unique_path(Path::new("/d"), "noext", |p| p == Path::new("/d/noext")),
            PathBuf::from("/d/noext (1)")
        );
    }

    #[test]
    fn destination_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("f.txt"), b"x").unwrap();
        let got = destination(d.path(), Path::new("/tmp/whatever/f.txt"));
        assert_eq!(got, d.path().join("f (1).txt"));
    }
}
