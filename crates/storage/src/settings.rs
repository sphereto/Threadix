//! `settings.json`: non-secret preferences that travel with the drive.
//! A damaged file never stops the app: it is set aside and defaults are used.

use crate::{fsutil::atomic_write, ids, Error, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

pub const MAX_SESSIONS: usize = 12;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub url: String,
}

/// How many sessions sit side by side.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Single,
    Split2,
    Split3,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct WindowState {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub maximized: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub sessions: Vec<Session>,
    pub layout: Layout,
    /// Hidden sessions are unloaded after this many minutes (the page reloads when shown again, so
    /// an answer still being written is lost). 0 = never. Replaced by real suspend once proven.
    pub idle_unload_minutes: u32,
    /// Hidden sessions are paused (WebView2 suspend, resumes when shown) after this many minutes.
    /// A page that is still streaming an answer pauses too. 0 = never.
    pub suspend_after_minutes: u32,
    /// Lock after this many minutes without keyboard or mouse use anywhere on the computer. 0 = never.
    pub auto_lock_minutes: u32,
    pub window: Option<WindowState>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            sessions: vec![Session {
                id: "claude".into(),
                title: "Claude".into(),
                url: "https://claude.ai".into(),
            }],
            layout: Layout::Single,
            idle_unload_minutes: 0,
            suspend_after_minutes: 10,
            auto_lock_minutes: 30,
            window: None,
        }
    }
}

/// Accepts only plain http(s) addresses. The app layer parses them again before loading.
pub fn validate_url(url: &str) -> Result<String> {
    let u = url.trim();
    let rest = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .ok_or(Error::InvalidInput(
            "Address must start with https:// or http://",
        ))?;
    let bad = u.len() > 2048 || u.chars().any(|c| c.is_whitespace() || c.is_control());
    if bad || rest.is_empty() || rest.starts_with('/') {
        return Err(Error::InvalidInput("That doesn't look like a web address"));
    }
    Ok(u.to_string())
}

/// Moves session `id` so it ends up at position `to` (clamped). Returns false if nothing moved.
pub fn move_session(list: &mut Vec<Session>, id: &str, to: usize) -> bool {
    let Some(from) = list.iter().position(|s| s.id == id) else {
        return false;
    };
    let to = to.min(list.len() - 1);
    if from == to {
        return false;
    }
    let s = list.remove(from);
    list.insert(to, s);
    true
}

pub fn new_session(title: &str, url: &str) -> Result<Session> {
    let url = validate_url(url)?;
    Ok(Session {
        id: ids::new_session_id()?,
        title: clean_title(title, &url),
        url,
    })
}

fn clean_title(title: &str, url: &str) -> String {
    let t: String = title.trim().chars().take(60).collect();
    if !t.is_empty() {
        return t;
    }
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("Session")
        .to_string()
}

fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Settings {
    /// Drops anything invalid so a hand-edited file can't break the app.
    pub fn sanitize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.sessions.retain_mut(|s| {
            let Ok(url) = validate_url(&s.url) else {
                return false;
            };
            s.title = clean_title(&s.title, &url);
            s.url = url;
            id_ok(&s.id) && seen.insert(s.id.clone())
        });
        self.sessions.truncate(MAX_SESSIONS);
        self.idle_unload_minutes = self.idle_unload_minutes.min(24 * 60);
        self.suspend_after_minutes = self.suspend_after_minutes.min(24 * 60);
        self.auto_lock_minutes = self.auto_lock_minutes.min(24 * 60);
    }
}

pub struct SettingsStore {
    path: PathBuf,
    current: Settings,
    /// Set when a damaged file was moved aside on load, so the UI can say so.
    pub set_aside: Option<PathBuf>,
}

impl SettingsStore {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let mut set_aside = None;
        let mut current = match fs::read(&path) {
            Ok(b) => match serde_json::from_slice::<Settings>(&b) {
                Ok(s) => s,
                Err(_) => {
                    let mut name = path.as_os_str().to_owned();
                    name.push(".damaged");
                    let dest = PathBuf::from(name);
                    fs::rename(&path, &dest)?;
                    set_aside = Some(dest);
                    Settings::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.into()),
        };
        current.sanitize();
        Ok(Self {
            path,
            current,
            set_aside,
        })
    }

    pub fn get(&self) -> &Settings {
        &self.current
    }

    /// Applies `f`, and writes the file only if something actually changed.
    pub fn update(&mut self, f: impl FnOnce(&mut Settings)) -> Result<bool> {
        let mut next = self.current.clone();
        f(&mut next);
        next.sanitize();
        if next == self.current {
            return Ok(false);
        }
        atomic_write(&self.path, &serde_json::to_vec_pretty(&next)?)?;
        self.current = next;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing_and_no_write_when_unchanged() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let mut s = SettingsStore::load(&p).unwrap();
        assert_eq!(s.get().sessions.len(), 1);
        assert!(!s.update(|_| {}).unwrap());
        assert!(!p.exists(), "an unchanged update must not touch the drive");
        assert!(s.update(|x| x.layout = Layout::Split2).unwrap());
        assert_eq!(
            SettingsStore::load(&p).unwrap().get().layout,
            Layout::Split2
        );
    }

    #[test]
    fn damaged_file_is_set_aside() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        fs::write(&p, b"{{{{").unwrap();
        let s = SettingsStore::load(&p).unwrap();
        assert!(s.set_aside.as_ref().unwrap().exists());
        assert_eq!(s.get(), &Settings::default());
    }

    #[test]
    fn suspend_setting_defaults_and_clamps() {
        let d = tempfile::tempdir().unwrap();
        let mut s = SettingsStore::load(d.path().join("s.json")).unwrap();
        assert_eq!(s.get().suspend_after_minutes, 10);
        s.update(|x| x.suspend_after_minutes = 999_999).unwrap();
        assert_eq!(s.get().suspend_after_minutes, 24 * 60);
    }

    #[test]
    fn old_settings_files_without_the_field_still_load() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s.json");
        fs::write(&p, r#"{"version":1,"layout":"split2"}"#).unwrap();
        let s = SettingsStore::load(&p).unwrap();
        assert_eq!(
            (s.get().layout, s.get().suspend_after_minutes),
            (Layout::Split2, 10)
        );
    }

    fn named(ids: &[&str]) -> Vec<Session> {
        ids.iter()
            .map(|i| Session {
                id: (*i).into(),
                title: (*i).into(),
                url: "https://x.com".into(),
            })
            .collect()
    }
    fn order(l: &[Session]) -> String {
        l.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join("")
    }

    #[test]
    fn moving_sessions() {
        let mut l = named(&["a", "b", "c", "d"]);
        assert!(move_session(&mut l, "a", 2));
        assert_eq!(order(&l), "bcad");
        assert!(move_session(&mut l, "d", 0));
        assert_eq!(order(&l), "dbca");
        assert!(move_session(&mut l, "b", 99)); // clamped to the end
        assert_eq!(order(&l), "dcab");
        assert!(!move_session(&mut l, "b", 3)); // already there
        assert!(!move_session(&mut l, "zzz", 0));
        assert!(!move_session(&mut Vec::new(), "a", 0));
    }

    #[test]
    fn auto_lock_defaults_to_30_and_clamps() {
        let d = tempfile::tempdir().unwrap();
        let mut s = SettingsStore::load(d.path().join("s.json")).unwrap();
        assert_eq!(s.get().auto_lock_minutes, 30);
        s.update(|x| x.auto_lock_minutes = 5).unwrap();
        assert_eq!(s.get().auto_lock_minutes, 5);
        s.update(|x| x.auto_lock_minutes = u32::MAX).unwrap();
        assert_eq!(s.get().auto_lock_minutes, 24 * 60);
    }

    #[test]
    fn url_rules() {
        assert!(validate_url("https://claude.ai/new").is_ok());
        assert!(validate_url(" http://localhost:3000 ").is_ok());
        for bad in [
            "claude.ai",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://",
            "https:///x",
            "https://a b.com",
        ] {
            assert!(validate_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn sanitize_drops_bad_dupes_and_caps() {
        let d = tempfile::tempdir().unwrap();
        let mut s = SettingsStore::load(d.path().join("s.json")).unwrap();
        s.update(|x| {
            x.sessions = (0..20)
                .map(|i| Session {
                    id: format!("a{}", i % 15),
                    title: "".into(),
                    url: "https://x.com".into(),
                })
                .chain([Session {
                    id: "BAD ID".into(),
                    title: "t".into(),
                    url: "https://x.com".into(),
                }])
                .chain([Session {
                    id: "ok".into(),
                    title: "t".into(),
                    url: "ftp://x".into(),
                }])
                .collect();
        })
        .unwrap();
        let ids: Vec<_> = s.get().sessions.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids.len(), 12);
        assert!(!ids.contains(&"BAD ID".to_string()));
        assert_eq!(s.get().sessions[0].title, "x.com");
    }

    #[test]
    fn new_sessions_get_unique_ids() {
        let a = new_session("A", "https://a.com").unwrap();
        let b = new_session("", "https://b.com/x").unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(b.title, "b.com");
        assert!(new_session("x", "nope").is_err());
    }
}
