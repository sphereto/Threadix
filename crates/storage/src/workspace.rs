//! The windowed part of the app, as data: shared browser tabs, isolated sessions (the toolbar chips),
//! which isolated sessions are toggled open as panes, and how wide each pane is.
//!
//! Layout model "A" (see docs/LAYOUT.md): the content area is one resizable row made of the active
//! tab's page followed by the open panes. The interface computes the rectangles; this module only
//! keeps the facts and enforces the rules. It is stored encrypted, because the sites you use and the
//! tabs you have open are a browsing record.

use crate::{
    ids,
    settings::{validate_url, Isolation},
    Error, Result,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const MAX_TABS: usize = 60;
pub const MAX_ISOLATED: usize = 12;
pub const MAX_PANES: usize = 6;
/// Weight key for the active tab's page in `weights`.
pub const TAB_KEY: &str = "tab";
pub const INTERNAL_PREFIX: &str = "threadix://";
/// Pages drawn by the interface itself, which have no webview.
pub const INTERNAL_PAGES: &[&str] = &["newtab", "settings", "downloads", "history"];

pub fn is_internal(url: &str) -> bool {
    url.strip_prefix(INTERNAL_PREFIX)
        .is_some_and(|p| INTERNAL_PAGES.contains(&p))
}

/// An address a tab may hold: one of our internal pages, or a normalised web address.
fn tab_url(url: &str) -> Result<String> {
    if is_internal(url.trim()) {
        Ok(url.trim().to_string())
    } else {
        validate_url(url)
    }
}

fn clean_title(t: &str) -> String {
    t.trim().chars().take(200).collect()
}

/// `#rrggbb` or nothing.
fn clean_color(c: &str) -> Option<String> {
    let c = c.trim();
    (c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| c.to_ascii_lowercase())
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct IsolatedSession {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub url: String,
    pub title: String,
}

/// What the host needs to know to show a page: where it lives and which profile it uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewSpec {
    pub id: String,
    pub url: String,
    pub isolation: Isolation,
}

impl ViewSpec {
    /// Where this view's cookies live in the vault.
    pub fn cookie_key(&self) -> &str {
        match self.isolation {
            Isolation::Shared => crate::settings::SHARED_KEY,
            Isolation::Isolated => &self.id,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Workspace {
    pub version: u32,
    pub isolated: Vec<IsolatedSession>,
    pub tabs: Vec<Tab>,
    pub active_tab: Option<String>,
    /// Isolated session ids toggled open, left to right after the tab's page.
    pub panes: Vec<String>,
    /// Relative widths keyed by `TAB_KEY` or an isolated session id. Only ratios matter.
    pub weights: BTreeMap<String, f32>,
}

// Addresses and titles are private; show only counts.
impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("tabs", &self.tabs.len())
            .field("isolated", &self.isolated.len())
            .field("panes", &self.panes.len())
            .finish()
    }
}

impl Default for Workspace {
    /// A fresh workspace is one empty "new tab" and no isolated sessions.
    fn default() -> Self {
        let mut w = Self {
            version: 1,
            isolated: Vec::new(),
            tabs: Vec::new(),
            active_tab: None,
            panes: Vec::new(),
            weights: BTreeMap::new(),
        };
        w.sanitize();
        w
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct IsolatedEdit {
    pub name: Option<String>,
    pub url: Option<String>,
    /// `#rrggbb`; an empty string clears the colour.
    pub color: Option<String>,
}

impl Workspace {
    // ---- tabs
    pub fn open_tab(&mut self, url: &str, activate: bool) -> Result<Tab> {
        if self.tabs.len() >= MAX_TABS {
            return Err(Error::InvalidInput("Too many tabs are open"));
        }
        let url = tab_url(url)?;
        let title = if is_internal(&url) {
            internal_title(&url)
        } else {
            String::new()
        };
        let tab = Tab {
            id: ids::new_tab_id()?,
            url,
            title,
        };
        self.tabs.push(tab.clone());
        if activate || self.active_tab.is_none() {
            self.active_tab = Some(tab.id.clone());
        }
        Ok(tab)
    }

    /// Closes a tab; the neighbour takes over if it was active. There is always at least one tab.
    pub fn close_tab(&mut self, id: &str) -> bool {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        self.tabs.remove(i);
        if self.active_tab.as_deref() == Some(id) {
            self.active_tab = self
                .tabs
                .get(i)
                .or_else(|| i.checked_sub(1).and_then(|j| self.tabs.get(j)))
                .map(|t| t.id.clone());
        }
        self.sanitize();
        true
    }

    pub fn activate_tab(&mut self, id: &str) -> bool {
        if self.tabs.iter().any(|t| t.id == id) && self.active_tab.as_deref() != Some(id) {
            self.active_tab = Some(id.to_string());
            return true;
        }
        false
    }

    pub fn move_tab(&mut self, id: &str, to: usize) -> bool {
        move_item(&mut self.tabs, |t| t.id == id, to)
    }

    /// Records what a page reports about itself, so tabs restore with the right address and title.
    pub fn update_tab(&mut self, id: &str, url: Option<&str>, title: Option<&str>) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return false;
        };
        let mut changed = false;
        if let Some(Ok(u)) = url.map(tab_url) {
            if tab.url != u {
                tab.url = u;
                changed = true;
            }
        }
        if let Some(t) = title.map(clean_title).filter(|t| !t.is_empty()) {
            if tab.title != t {
                tab.title = t;
                changed = true;
            }
        }
        changed
    }

    // ---- isolated sessions
    pub fn add_isolated(
        &mut self,
        name: &str,
        url: &str,
        color: Option<&str>,
    ) -> Result<IsolatedSession> {
        if self.isolated.len() >= MAX_ISOLATED {
            return Err(Error::InvalidInput("Too many isolated sessions"));
        }
        let url = validate_url(url)?;
        let name = if name.trim().is_empty() {
            host_of(&url)
        } else {
            clean_title(name)
        };
        let s = IsolatedSession {
            id: ids::new_session_id()?,
            name,
            url,
            color: color.and_then(clean_color),
        };
        self.isolated.push(s.clone());
        Ok(s)
    }

    pub fn edit_isolated(&mut self, id: &str, edit: &IsolatedEdit) -> Result<bool> {
        let url = edit.url.as_deref().map(validate_url).transpose()?;
        let Some(s) = self.isolated.iter_mut().find(|s| s.id == id) else {
            return Ok(false);
        };
        let before = s.clone();
        if let Some(n) = edit
            .name
            .as_deref()
            .map(clean_title)
            .filter(|n| !n.is_empty())
        {
            s.name = n;
        }
        if let Some(u) = url {
            s.url = u;
        }
        if let Some(c) = &edit.color {
            s.color = clean_color(c);
        }
        Ok(*s != before)
    }

    pub fn remove_isolated(&mut self, id: &str) -> bool {
        let before = self.isolated.len();
        self.isolated.retain(|s| s.id != id);
        self.sanitize();
        self.isolated.len() != before
    }

    pub fn move_isolated(&mut self, id: &str, to: usize) -> bool {
        move_item(&mut self.isolated, |s| s.id == id, to)
    }

    // ---- panes
    /// Toggles an isolated session as a pane. Returns whether it is open now.
    pub fn toggle_pane(&mut self, id: &str) -> Result<bool> {
        if !self.isolated.iter().any(|s| s.id == id) {
            return Err(Error::InvalidInput("That session no longer exists"));
        }
        if let Some(i) = self.panes.iter().position(|p| p == id) {
            self.panes.remove(i);
            return Ok(false);
        }
        if self.panes.len() >= MAX_PANES {
            return Err(Error::InvalidInput("At most 6 panes can be open at once"));
        }
        self.panes.push(id.to_string());
        Ok(true)
    }

    pub fn set_weights(&mut self, weights: BTreeMap<String, f32>) -> bool {
        let before = self.weights.clone();
        self.weights = weights;
        self.sanitize();
        self.weights != before
    }

    // ---- lookups for the host
    pub fn view(&self, id: &str) -> Option<ViewSpec> {
        if let Some(t) = self
            .tabs
            .iter()
            .find(|t| t.id == id)
            .filter(|t| !is_internal(&t.url))
        {
            return Some(ViewSpec {
                id: t.id.clone(),
                url: t.url.clone(),
                isolation: Isolation::Shared,
            });
        }
        self.isolated.iter().find(|s| s.id == id).map(|s| ViewSpec {
            id: s.id.clone(),
            url: s.url.clone(),
            isolation: Isolation::Isolated,
        })
    }

    /// Makes any data (loaded from disk, or from a misbehaving UI) obey the rules.
    pub fn sanitize(&mut self) {
        self.version = 1;
        let mut seen = HashSet::new();
        self.isolated.retain_mut(|s| match validate_url(&s.url) {
            Ok(u) => {
                s.url = u;
                s.name = if clean_title(&s.name).is_empty() {
                    host_of(&s.url)
                } else {
                    clean_title(&s.name)
                };
                s.color = s.color.as_deref().and_then(clean_color);
                !s.id.is_empty() && seen.insert(s.id.clone())
            }
            Err(_) => false,
        });
        self.isolated.truncate(MAX_ISOLATED);

        let mut seen = HashSet::new();
        self.tabs.retain_mut(|t| match tab_url(&t.url) {
            Ok(u) => {
                t.url = u;
                t.title = clean_title(&t.title);
                !t.id.is_empty() && seen.insert(t.id.clone())
            }
            Err(_) => false,
        });
        self.tabs.truncate(MAX_TABS);
        if self.tabs.is_empty() {
            let id = ids::new_tab_id().unwrap_or_else(|_| "t-fallback".into());
            self.tabs.push(Tab {
                id,
                url: format!("{INTERNAL_PREFIX}newtab"),
                title: "New tab".into(),
            });
        }
        if !self
            .active_tab
            .as_ref()
            .is_some_and(|a| self.tabs.iter().any(|t| &t.id == a))
        {
            self.active_tab = self.tabs.first().map(|t| t.id.clone());
        }

        let known: HashSet<&str> = self.isolated.iter().map(|s| s.id.as_str()).collect();
        let mut seen = HashSet::new();
        self.panes
            .retain(|p| known.contains(p.as_str()) && seen.insert(p.clone()));
        self.panes.truncate(MAX_PANES);

        let isolated_ids: HashSet<&str> = self.isolated.iter().map(|s| s.id.as_str()).collect();
        self.weights
            .retain(|k, w| (k == TAB_KEY || isolated_ids.contains(k.as_str())) && w.is_finite());
        for w in self.weights.values_mut() {
            *w = w.clamp(0.05, 100.0);
        }
    }
}

fn internal_title(url: &str) -> String {
    match url.strip_prefix(INTERNAL_PREFIX).unwrap_or("") {
        "newtab" => "New tab",
        "settings" => "Settings",
        "downloads" => "Downloads",
        "history" => "History",
        _ => "",
    }
    .to_string()
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split(['/', '?', '#']).next())
        .unwrap_or("Session")
        .to_string()
}

/// Moves the first item matching `is` so it ends up at `to` (clamped). Returns false if nothing moved.
fn move_item<T>(list: &mut Vec<T>, is: impl Fn(&T) -> bool, to: usize) -> bool {
    let Some(from) = list.iter().position(is) else {
        return false;
    };
    let to = to.min(list.len() - 1);
    if from == to {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(w: &Workspace) -> Vec<String> {
        w.tabs.iter().map(|t| t.id.clone()).collect()
    }

    #[test]
    fn a_fresh_workspace_has_one_new_tab() {
        let w = Workspace::default();
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.tabs[0].url, "threadix://newtab");
        assert_eq!(w.active_tab.as_deref(), Some(w.tabs[0].id.as_str()));
        assert!(
            w.view(&w.tabs[0].id).is_none(),
            "internal pages have no webview"
        );
    }

    #[test]
    fn opening_tabs_and_activation() {
        let mut w = Workspace::default();
        let a = w.open_tab("https://a.com", true).unwrap();
        let b = w.open_tab("https://b.com", false).unwrap();
        assert_eq!(w.active_tab.as_deref(), Some(a.id.as_str()));
        assert_eq!(w.view(&b.id).unwrap().isolation, Isolation::Shared);
        assert!(w.open_tab("javascript:alert(1)", true).is_err());
        assert!(w.open_tab("threadix://secrets", true).is_err());
        assert!(w.activate_tab(&b.id) && !w.activate_tab(&b.id) && !w.activate_tab("nope"));
    }

    #[test]
    fn closing_the_active_tab_picks_a_neighbour_and_never_leaves_zero() {
        let mut w = Workspace::default();
        let first = w.tabs[0].id.clone();
        let a = w.open_tab("https://a.com", true).unwrap();
        let b = w.open_tab("https://b.com", false).unwrap();
        assert!(w.close_tab(&a.id));
        assert_eq!(w.active_tab, Some(b.id.clone()), "the next tab takes over");
        assert!(w.close_tab(&b.id));
        assert_eq!(w.active_tab, Some(first.clone()), "then the previous one");
        assert!(w.close_tab(&first));
        assert_eq!(w.tabs.len(), 1, "closing the last tab leaves a new tab");
        assert!(w.tabs[0].url.ends_with("newtab") && w.active_tab == Some(w.tabs[0].id.clone()));
        assert!(!w.close_tab("nope"));
    }

    #[test]
    fn tab_limit_and_reordering() {
        let mut w = Workspace::default();
        for _ in 0..MAX_TABS - 1 {
            w.open_tab("https://a.com", false).unwrap();
        }
        assert!(w.open_tab("https://a.com", false).is_err());
        let last = ids(&w).pop().unwrap();
        assert!(w.move_tab(&last, 0));
        assert_eq!(ids(&w)[0], last);
        assert!(!w.move_tab(&last, 0));
    }

    #[test]
    fn pages_update_their_tab_but_only_with_valid_data() {
        let mut w = Workspace::default();
        let t = w.open_tab("https://a.com", true).unwrap();
        assert!(w.update_tab(&t.id, Some("https://a.com/next"), Some("  Hello  ")));
        assert_eq!(
            (w.tabs[1].url.as_str(), w.tabs[1].title.as_str()),
            ("https://a.com/next", "Hello")
        );
        assert!(
            !w.update_tab(&t.id, Some("javascript:x"), Some("")),
            "junk is ignored"
        );
        assert!(!w.update_tab("nope", Some("https://x.com"), None));
    }

    #[test]
    fn isolated_sessions_lifecycle() {
        let mut w = Workspace::default();
        let c = w
            .add_isolated("", "https://claude.ai", Some("#D97757"))
            .unwrap();
        assert_eq!(
            (c.name.as_str(), c.color.as_deref()),
            ("claude.ai", Some("#d97757"))
        );
        assert_eq!(w.view(&c.id).unwrap().isolation, Isolation::Isolated);
        assert!(w.add_isolated("x", "ftp://x", None).is_err());
        let edit = IsolatedEdit {
            name: Some("Work Claude".into()),
            color: Some(String::new()),
            ..Default::default()
        };
        assert!(w.edit_isolated(&c.id, &edit).unwrap());
        assert_eq!(
            (w.isolated[0].name.as_str(), w.isolated[0].color.clone()),
            ("Work Claude", None)
        );
        assert!(!w.edit_isolated(&c.id, &edit).unwrap(), "unchanged");
        assert!(!w.edit_isolated("nope", &edit).unwrap());
        assert!(w
            .edit_isolated(
                &c.id,
                &IsolatedEdit {
                    url: Some("nonsense".into()),
                    ..Default::default()
                }
            )
            .is_err());
        for i in 0..MAX_ISOLATED - 1 {
            w.add_isolated(&format!("s{i}"), "https://a.com", None)
                .unwrap();
        }
        assert!(w.add_isolated("one more", "https://a.com", None).is_err());
    }

    #[test]
    fn panes_toggle_and_are_capped() {
        let mut w = Workspace::default();
        let made: Vec<_> = (0..MAX_ISOLATED)
            .map(|i| {
                w.add_isolated(&format!("s{i}"), "https://a.com", None)
                    .unwrap()
                    .id
            })
            .collect();
        assert!(w.toggle_pane(&made[0]).unwrap());
        assert!(!w.toggle_pane(&made[0]).unwrap());
        for id in made.iter().take(MAX_PANES) {
            assert!(w.toggle_pane(id).unwrap());
        }
        assert!(
            w.toggle_pane(&made[MAX_PANES]).is_err(),
            "the seventh pane is refused"
        );
        assert!(w.toggle_pane("nope").is_err());
        assert_eq!(w.panes.len(), MAX_PANES);
    }

    #[test]
    fn removing_an_isolated_session_closes_its_pane_and_weight() {
        let mut w = Workspace::default();
        let s = w.add_isolated("a", "https://a.com", None).unwrap();
        w.toggle_pane(&s.id).unwrap();
        w.set_weights(BTreeMap::from([(TAB_KEY.into(), 2.0), (s.id.clone(), 1.0)]));
        assert!(w.remove_isolated(&s.id));
        assert!(w.panes.is_empty());
        assert_eq!(w.weights.keys().collect::<Vec<_>>(), vec![TAB_KEY]);
    }

    #[test]
    fn weights_are_cleaned() {
        let mut w = Workspace::default();
        let s = w.add_isolated("a", "https://a.com", None).unwrap();
        assert!(w.set_weights(BTreeMap::from([
            (TAB_KEY.into(), f32::NAN),
            (s.id.clone(), 0.0),
            ("ghost".into(), 1.0),
        ])));
        assert_eq!(w.weights.len(), 1, "NaN and unknown keys are dropped");
        assert_eq!(
            w.weights[&s.id], 0.05,
            "tiny weights are lifted so a pane never vanishes"
        );
        assert!(!w.set_weights(w.weights.clone()), "no change");
    }

    #[test]
    fn loaded_data_that_breaks_the_rules_is_repaired() {
        let json = r#"{"isolated":[{"id":"a","name":"","url":"https://a.com"},{"id":"a","name":"dup","url":"https://b.com"},{"id":"b","name":"bad","url":"ftp://x"}],
                       "tabs":[{"id":"t1","url":"javascript:x","title":""}],
                       "active_tab":"gone","panes":["a","a","zzz"]}"#;
        let mut w: Workspace = serde_json::from_str(json).unwrap();
        w.sanitize();
        assert_eq!(w.isolated.len(), 1);
        assert_eq!(w.isolated[0].name, "a.com");
        assert_eq!(w.tabs.len(), 1, "the bad tab was replaced by a new tab");
        assert!(w.tabs[0].url.ends_with("newtab"));
        assert_eq!(w.active_tab, Some(w.tabs[0].id.clone()));
        assert_eq!(w.panes, vec!["a".to_string()]);
    }

    #[test]
    fn debug_hides_addresses() {
        let mut w = Workspace::default();
        w.open_tab("https://very-private.example", true).unwrap();
        assert!(!format!("{w:?}").contains("private"));
    }

    #[test]
    fn view_specs_know_their_cookie_jar() {
        let mut w = Workspace::default();
        let t = w.open_tab("https://a.com", true).unwrap();
        let s = w.add_isolated("a", "https://a.com", None).unwrap();
        assert_eq!(w.view(&t.id).unwrap().cookie_key(), "@shared");
        assert_eq!(w.view(&s.id).unwrap().cookie_key(), s.id);
        assert!(w.view("missing").is_none());
    }
}
