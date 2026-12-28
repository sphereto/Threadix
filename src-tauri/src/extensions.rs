//! Unpacked browser extensions (an ad blocker, say), from the `extensions` folder in the data
//! folder: one sub-folder each. With nothing there, the engine runs exactly as without this.
//!
//! Every view must be told the same thing (on or off), so it is decided once, at start.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use tauri::{webview::WebviewBuilder, Wry};

struct Found {
    folder: PathBuf,
    count: usize,
}

static FOUND: OnceLock<Found> = OnceLock::new();

/// How many extensions are in `folder`; none unless everything in it is one. The engine wrapper
/// hands it every entry, and a stray file could stop pages from opening.
fn count(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    let mut found = 0;
    for entry in entries {
        match entry {
            Ok(e) if e.path().join("manifest.json").is_file() => found += 1,
            _ => return 0,
        }
    }
    found
}

/// Call before any page view exists.
pub fn init(data: &Path) {
    let folder = data.join("extensions");
    let count = count(&folder);
    let _ = FOUND.set(Found { folder, count });
}

/// Applies the start-up decision to a view. `load`: this view's profile should have them.
pub fn apply(builder: WebviewBuilder<Wry>, load: bool) -> WebviewBuilder<Wry> {
    match FOUND.get() {
        Some(f) if f.count > 0 => {
            let builder = builder.browser_extensions_enabled(true);
            if load {
                builder.extensions_path(&f.folder)
            } else {
                builder
            }
        }
        _ => builder,
    }
}

#[derive(serde::Serialize)]
pub struct Info {
    folder: String,
    running: usize,
}

#[tauri::command]
pub fn extensions_info() -> Info {
    let found = FOUND.get();
    Info {
        folder: found.map_or_else(String::new, |f| f.folder.display().to_string()),
        running: found.map_or(0, |f| f.count),
    }
}

#[tauri::command]
pub fn extensions_open_folder() -> Result<(), String> {
    let folder = &FOUND.get().ok_or("Not ready")?.folder;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn counts_only_a_folder_of_nothing_but_extensions() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(count(&d.path().join("none")), 0);
        std::fs::create_dir(d.path().join("a")).unwrap();
        assert_eq!(count(d.path()), 0, "no manifest");
        std::fs::write(d.path().join("a/manifest.json"), "{}").unwrap();
        assert_eq!(count(d.path()), 1);
        std::fs::write(d.path().join("notes.txt"), "x").unwrap();
        assert_eq!(count(d.path()), 0, "a stray file turns them all off");
    }
}
