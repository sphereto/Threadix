//! Where everything lives.
//!
//! Two editions share one binary:
//! - **Portable**: `ThreadixData/` beside the executable, so it travels with the drive.
//! - **Installed**: the installer puts `uninstall.exe` beside the executable. Program Files is not
//!   writable, and data should follow the Windows user, so data goes to `%APPDATA%\Threadix`.
//!
//! `THREADIX_DATA_DIR` overrides both (development, tests).

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edition {
    Portable,
    Installed,
}

#[derive(Clone, Debug)]
pub struct DataPaths {
    root: PathBuf,
    edition: Edition,
}

/// Everything `resolve_with` needs, so the decision can be tested without touching the machine.
pub struct Inputs<'a> {
    pub exe_dir: &'a Path,
    pub override_dir: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub installed: bool,
}

impl DataPaths {
    pub fn at(root: impl Into<PathBuf>, edition: Edition) -> Self {
        Self {
            root: root.into(),
            edition,
        }
    }

    pub fn resolve_with(i: Inputs) -> Self {
        if let Some(dir) = i.override_dir {
            return Self::at(dir, Edition::Portable);
        }
        match (i.installed, i.app_data) {
            (true, Some(app_data)) => Self::at(app_data.join("Threadix"), Edition::Installed),
            _ => Self::at(i.exe_dir.join("ThreadixData"), Edition::Portable),
        }
    }

    pub fn resolve() -> io::Result<Self> {
        let exe = env::current_exe()?;
        let exe_dir = exe
            .parent()
            .ok_or_else(|| io::Error::other("executable has no folder"))?;
        Ok(Self::resolve_with(Inputs {
            exe_dir,
            override_dir: env::var_os("THREADIX_DATA_DIR").map(PathBuf::from),
            app_data: env::var_os("APPDATA").map(PathBuf::from),
            installed: exe_dir.join("uninstall.exe").is_file(),
        }))
    }

    pub fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(self.logs())
    }

    pub fn edition(&self) -> Edition {
        self.edition
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn config(&self) -> PathBuf {
        self.root.join("config.json")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn vault(&self) -> PathBuf {
        self.root.join("vault.bin")
    }
    pub fn vault_backup(&self) -> PathBuf {
        self.root.join("vault.bak")
    }
    pub fn history(&self) -> PathBuf {
        self.root.join("history.bin")
    }
    pub fn history_backup(&self) -> PathBuf {
        self.root.join("history.bak")
    }
    pub fn workspace(&self) -> PathBuf {
        self.root.join("workspace.bin")
    }
    pub fn workspace_backup(&self) -> PathBuf {
        self.root.join("workspace.bak")
    }
    pub fn ui_state(&self) -> PathBuf {
        self.root.join("state.bin")
    }
    pub fn ui_state_backup(&self) -> PathBuf {
        self.root.join("state.bak")
    }
    pub fn lock_file(&self) -> PathBuf {
        self.root.join(".threadix.lock")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(installed: bool, app_data: bool, over: bool) -> DataPaths {
        DataPaths::resolve_with(Inputs {
            exe_dir: Path::new("/drive/Threadix"),
            override_dir: over.then(|| PathBuf::from("/dev/data")),
            app_data: app_data.then(|| PathBuf::from("/users/me/AppData/Roaming")),
            installed,
        })
    }

    #[test]
    fn portable_by_default() {
        let p = inputs(false, true, false);
        assert_eq!(p.edition(), Edition::Portable);
        assert_eq!(p.root(), Path::new("/drive/Threadix/ThreadixData"));
    }

    #[test]
    fn installed_uses_the_users_app_data() {
        let p = inputs(true, true, false);
        assert_eq!(p.edition(), Edition::Installed);
        assert_eq!(p.root(), Path::new("/users/me/AppData/Roaming/Threadix"));
    }

    #[test]
    fn installed_without_app_data_falls_back_to_beside_the_exe() {
        assert_eq!(inputs(true, false, false).edition(), Edition::Portable);
    }

    #[test]
    fn override_wins() {
        assert_eq!(inputs(true, true, true).root(), Path::new("/dev/data"));
    }

    #[test]
    fn ensure_creates_logs() {
        let d = tempfile::tempdir().unwrap();
        let p = DataPaths::at(d.path().join("ThreadixData"), Edition::Portable);
        p.ensure().unwrap();
        assert!(p.logs().is_dir());
        assert_eq!(p.vault_backup().file_name().unwrap(), "vault.bak");
    }
}
