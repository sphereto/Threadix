//! Pages visited in **shared** sessions, kept encrypted in `history.bin`. Isolated sessions never
//! record anything. It stays small (newest 5000 pages) and is searchable and clearable.

use crate::{keystore::VaultKey, sealed::SealedFile, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_ENTRIES: usize = 5000;
const AAD: &[u8] = b"threadix/history/v1";

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Entry {
    pub url: String,
    pub title: String,
    /// Unix seconds.
    pub last_visit: i64,
    pub visits: u32,
}

// No derived Debug: addresses and titles are private.
impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("visits", &self.visits)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct History {
    pub version: u32,
    pub entries: Vec<Entry>,
}

/// Only plain web pages, without the `#fragment`, and not absurdly long.
pub fn normalize(url: &str) -> Option<String> {
    let u = url.trim();
    let lower = u.get(..8).unwrap_or(u).to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) || u.len() > 2048 {
        return None;
    }
    if u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(u.split('#').next().unwrap_or(u).to_string())
}

impl History {
    /// A visit. Returns true if anything changed.
    pub fn record(&mut self, url: &str, title: &str, now: i64) -> bool {
        let Some(url) = normalize(url) else {
            return false;
        };
        let title: String = title.trim().chars().take(200).collect();
        match self.entries.iter_mut().find(|e| e.url == url) {
            Some(e) => {
                e.visits = e.visits.saturating_add(1);
                e.last_visit = now;
                if !title.is_empty() {
                    e.title = title;
                }
            }
            None => {
                self.entries.push(Entry {
                    url,
                    title,
                    last_visit: now,
                    visits: 1,
                });
                if self.entries.len() > MAX_ENTRIES + 100 {
                    self.entries
                        .sort_by_key(|e| std::cmp::Reverse(e.last_visit));
                    self.entries.truncate(MAX_ENTRIES);
                }
            }
        }
        true
    }

    /// Pages usually announce their title after loading, so the title is filled in afterwards.
    pub fn set_title(&mut self, url: &str, title: &str) -> bool {
        let (Some(url), title) = (normalize(url), title.trim()) else {
            return false;
        };
        match self.entries.iter_mut().find(|e| e.url == url) {
            Some(e) if !title.is_empty() && e.title != title => {
                e.title = title.chars().take(200).collect();
                true
            }
            _ => false,
        }
    }

    /// Newest first. Every word of `query` must appear in the address or the title (any case).
    /// An empty query returns the most recent pages.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| {
                let hay = format!("{} {}", e.url, e.title).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .collect();
        hits.sort_by_key(|e| std::cmp::Reverse(e.last_visit));
        hits.into_iter().take(limit).cloned().collect()
    }

    pub fn remove(&mut self, url: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.url != url);
        self.entries.len() != before
    }

    pub fn clear(&mut self) -> bool {
        let had = !self.entries.is_empty();
        self.entries.clear();
        had
    }
}

pub struct HistoryFile(SealedFile);

impl HistoryFile {
    pub fn new(main: impl Into<PathBuf>, backup: impl Into<PathBuf>) -> Self {
        Self(SealedFile::new(main, backup, AAD, "history"))
    }
    pub fn load(&self, key: &VaultKey) -> Result<History> {
        self.0.load(key)
    }
    pub fn save(&self, key: &VaultKey, h: &History) -> Result<()> {
        let mut h = h.clone();
        h.version = 1;
        self.0.save(key, &h)
    }
    /// For "clear history": nothing is left on the drive.
    pub fn delete(&self) {
        self.0.delete();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_without_fragments() {
        assert_eq!(
            normalize(" https://a.com/x#top "),
            Some("https://a.com/x".into())
        );
        assert_eq!(normalize("HTTP://A.com"), Some("HTTP://A.com".into()));
        for bad in [
            "",
            "about:blank",
            "javascript:alert(1)",
            "file:///c:/x",
            "threadix-cmd://t/lock",
            "https://a b.com",
            "ftp://x",
        ] {
            assert_eq!(normalize(bad), None, "{bad}");
        }
        assert_eq!(
            normalize(&format!("https://a.com/{}", "x".repeat(3000))),
            None
        );
    }

    #[test]
    fn repeat_visits_count_and_update() {
        let mut h = History::default();
        assert!(h.record("https://a.com/p#one", "A", 10));
        assert!(h.record("https://a.com/p#two", "", 20));
        assert_eq!(h.entries.len(), 1);
        assert_eq!(
            (
                h.entries[0].visits,
                h.entries[0].last_visit,
                h.entries[0].title.as_str()
            ),
            (2, 20, "A")
        );
        assert!(!h.record("about:blank", "x", 30));
    }

    #[test]
    fn titles_arrive_after_the_visit() {
        let mut h = History::default();
        h.record("https://a.com", "", 1);
        assert!(h.set_title("https://a.com#x", "Home"));
        assert!(
            !h.set_title("https://a.com", "Home"),
            "unchanged is not a change"
        );
        assert!(!h.set_title("https://unknown.com", "T"));
        assert_eq!(h.entries[0].title, "Home");
    }

    #[test]
    fn search_is_newest_first_and_needs_every_word() {
        let mut h = History::default();
        h.record("https://docs.rs/serde", "Serde docs", 1);
        h.record("https://claude.ai/chat/1", "Rust help", 3);
        h.record("https://example.com/rust", "Other", 2);
        let all = h.search("", 10);
        assert_eq!(
            all.iter().map(|e| e.last_visit).collect::<Vec<_>>(),
            [3, 2, 1]
        );
        assert_eq!(h.search("RUST", 10).len(), 2);
        assert_eq!(h.search("rust help", 10).len(), 1);
        assert_eq!(h.search("nothing here", 10).len(), 0);
        assert_eq!(h.search("", 2).len(), 2);
    }

    #[test]
    fn keeps_only_the_newest_pages() {
        let mut h = History::default();
        for i in 0..(MAX_ENTRIES + 150) {
            h.record(&format!("https://a.com/{i}"), "", i as i64);
        }
        assert!(h.entries.len() <= MAX_ENTRIES + 100);
        assert!(
            h.entries
                .iter()
                .any(|e| e.url.ends_with(&format!("/{}", MAX_ENTRIES + 149))),
            "newest kept"
        );
        assert!(
            !h.entries.iter().any(|e| e.url == "https://a.com/0"),
            "oldest dropped"
        );
    }

    #[test]
    fn remove_and_clear() {
        let mut h = History::default();
        h.record("https://a.com", "", 1);
        h.record("https://b.com", "", 2);
        assert!(h.remove("https://a.com") && !h.remove("https://a.com"));
        assert!(h.clear() && !h.clear());
    }

    #[test]
    fn debug_hides_addresses_and_titles() {
        let mut h = History::default();
        h.record("https://secret-site.example/page", "Secret title", 1);
        let shown = format!("{h:?}");
        assert!(!shown.contains("secret") && !shown.contains("Secret"));
    }

    #[test]
    fn encrypted_round_trip_with_backup_fallback() {
        use crate::{keystore::Keystore, secret::KdfParams};
        let d = tempfile::tempdir().unwrap();
        let fast = KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        };
        let key = Keystore::open_with_kdf(d.path().join("c.json"), fast)
            .unwrap()
            .setup("123456")
            .unwrap();
        let f = HistoryFile::new(d.path().join("history.bin"), d.path().join("history.bak"));
        assert_eq!(f.load(&key).unwrap().entries.len(), 0);
        let mut h = History::default();
        h.record("https://a.com", "A", 1);
        f.save(&key, &h).unwrap();
        h.record("https://b.com", "B", 2);
        f.save(&key, &h).unwrap();
        std::fs::write(
            d.path().join("history.bin"),
            b"junk junk junk junk junk junk junk junk",
        )
        .unwrap();
        assert_eq!(
            f.load(&key).unwrap().entries.len(),
            1,
            "falls back to the backup"
        );
        let raw = std::fs::read(d.path().join("history.bak")).unwrap();
        assert!(
            !String::from_utf8_lossy(&raw).contains("a.com"),
            "it is encrypted"
        );
        f.delete();
        assert!(!d.path().join("history.bin").exists() && !d.path().join("history.bak").exists());
    }
}
