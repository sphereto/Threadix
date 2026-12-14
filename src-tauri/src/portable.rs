//! Portable mode. If a file named `portable.txt` sits next to the executable, ALL user data
//! (settings, tabs, history, downloads list, saved logins, window position) is kept in a
//! `ThreadixData/` folder beside it, so the whole app can live on a USB stick.
//!
//! What it leaves on the computer: the web engine's own working files, in
//! `%LOCALAPPDATA%\Threadix\work` (see `vault::prepare`). They are deleted when Threadix quits.
//! If it is killed or the power fails they stay until the next start on that computer, which
//! deletes them first. So "leaves nothing behind" holds after a normal exit, not after a crash.
use std::{env, path::PathBuf};

pub fn data_dir() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join("portable.txt")
        .is_file()
        .then(|| dir.join("ThreadixData"))
}

pub fn is_portable() -> bool {
    data_dir().is_some()
}

/// Must run before any webview is created: it redirects where the web engine keeps its profile.
pub fn prepare() {
    let Some(root) = data_dir() else { return };
    let profile = root.join("webview");
    let _ = std::fs::create_dir_all(&profile);
    #[cfg(windows)]
    env::set_var("WEBVIEW2_USER_DATA_FOLDER", &profile);
    #[cfg(target_os = "linux")]
    {
        env::set_var("XDG_DATA_HOME", root.join("xdg-data"));
        env::set_var("XDG_CACHE_HOME", root.join("xdg-cache"));
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = profile; // macOS: the webview profile follows the OS; app data still honours portable mode
}
