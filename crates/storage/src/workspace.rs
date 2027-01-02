//! The windowed part of the app, as data: shared browser tabs, isolated sessions (the toolbar chips)
//! grouped in profiles, which sessions of the shown profile are toggled open as panes, and how wide
//! each pane is.
//!
//! Layout model "A" (see docs/LAYOUT.md): the content area is one resizable row made of the active
//! tab's page followed by the open panes. The interface computes the rectangles; this module only
//! keeps the facts and enforces the rules of `docs/plan/CONTRACT.md`. It is stored encrypted, because
//! the sites you use and the tabs you have open are a browsing record.
//!
//! Ids are 1 to 15 ASCII letters or digits. They end up in webview labels (`tab-<id>`,
//! `pane-iso-<id>`) and, for sessions, in the name of the engine profile that holds the session's
//! logins, so an id from disk that does not look like that is dropped, never trusted.

use crate::{
    address::{self, Kind, SearchEngine},
    ids,
    settings::{validate_url, Isolation},
    Error, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Not a limit a person meets (tabs that are not on screen cost little): only a guard against a
/// damaged file.
pub const MAX_TABS: usize = 5000;
pub const MAX_PROFILES: usize = 8;
/// Sessions in ONE profile (the contract's limit; the old total of 12 is gone).
pub const MAX_SESSIONS_PER_PROFILE: usize = 12;
pub const MAX_PANES: usize = 6;
/// Weight key for the active tab's page in `weights`.
pub const TAB_KEY: &str = "tab";
pub const INTERNAL_PREFIX: &str = "threadix://";
/// Pages drawn by the interface itself, which have no webview.
pub const INTERNAL_PAGES: &[&str] = &[
    "newtab",
    "settings",
    "downloads",
    "history",
    "extensions",
    "overview",
];
pub const NEWTAB: &str = "threadix://newtab";
const MAX_NAME: usize = 40;
const WORKSPACE_VERSION: u32 = 2;

pub fn is_internal(url: &str) -> bool {
    url.strip_prefix(INTERNAL_PREFIX)
        .is_some_and(|p| INTERNAL_PAGES.contains(&p))
}

/// What an id may look like: it is part of webview labels and engine profile names.
pub fn valid_id(id: &str) -> bool {
    (1..=15).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A private tab is known by its id alone, so every layer can tell without asking.
pub fn is_private_id(id: &str) -> bool {
    id.starts_with('p')
}

/// Private tabs are never written to disk.
fn saved_tabs<S: serde::Serializer>(tabs: &[Tab], out: S) -> std::result::Result<S::Ok, S::Error> {
    out.collect_seq(tabs.iter().filter(|t| !is_private_id(&t.id)))
}

/// A fresh id: one letter for the kind plus 12 hex characters.
fn fresh_id(prefix: char, taken: &dyn Fn(&str) -> bool) -> Result<String> {
    for _ in 0..8 {
        let id = format!("{prefix}{}", &ids::new_token()?[..12]);
        if !taken(&id) {
            return Ok(id);
        }
    }
    Err(Error::Random)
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

fn clean_name(t: &str) -> String {
    t.trim().chars().take(MAX_NAME).collect()
}

/// `#rrggbb` or nothing.
fn clean_color(c: &str) -> Option<String> {
    let c = c.trim();
    (c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| c.to_ascii_lowercase())
}

/// What the address bar text means for a new tab: nothing (a blank tab), one of our pages, a web
/// address, or a search.
pub fn resolve_tab_input(input: &str, engine: SearchEngine) -> Result<String> {
    let t = input.trim();
    if t.is_empty() {
        return Ok(NEWTAB.to_string());
    }
    if is_internal(t) {
        return Ok(t.to_string());
    }
    Ok(address::resolve(t, engine)?.url)
}

/// An isolated session needs a real web address: a search is refused.
pub fn resolve_session_input(input: &str, engine: SearchEngine) -> Result<String> {
    let r = address::resolve(input, engine)?;
    if r.kind != Kind::Navigate {
        return Err(Error::InvalidInput("Enter a web address such as claude.ai"));
    }
    Ok(r.url)
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IsolatedSession {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub color: Option<String>,
    /// The profile (group) this session belongs to. Saved workspaces from before profiles existed
    /// have none: they are moved into the first profile when loaded.
    #[serde(default, alias = "profile_id")]
    pub profile_id: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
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
#[serde(default, rename_all = "camelCase")]
pub struct Workspace {
    pub version: u32,
    /// Every profile's sessions.
    pub isolated: Vec<IsolatedSession>,
    #[serde(serialize_with = "saved_tabs")]
    pub tabs: Vec<Tab>,
    #[serde(alias = "active_tab")]
    pub active_tab: Option<String>,
    /// The last one shown that was not private, so that quitting on a private tab comes back to it.
    pub last_tab: Option<String>,
    /// Groups of isolated sessions. At least one; one is shown on the toolbar at a time.
    pub profiles: Vec<Profile>,
    #[serde(alias = "active_profile")]
    pub active_profile: String,
    /// Open sessions of the active profile, left to right after the tab's page.
    pub panes: Vec<String>,
    /// Relative widths keyed by `TAB_KEY` or a session id. Only ratios matter.
    pub weights: BTreeMap<String, f32>,
    /// Tabs and sessions of the older interface were already brought in (see `from_*_json`).
    #[serde(alias = "legacy_imported")]
    pub legacy_imported: bool,
}

// Addresses and titles are private; show only counts.
impl std::fmt::Debug for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspace")
            .field("tabs", &self.tabs.len())
            .field("profiles", &self.profiles.len())
            .field("isolated", &self.isolated.len())
            .field("panes", &self.panes.len())
            .finish()
    }
}

impl Default for Workspace {
    /// A fresh workspace is one empty "new tab", one profile and no sessions.
    fn default() -> Self {
        let mut w = Self {
            version: WORKSPACE_VERSION,
            isolated: Vec::new(),
            tabs: Vec::new(),
            active_tab: None,
            profiles: Vec::new(),
            active_profile: String::new(),
            panes: Vec::new(),
            weights: BTreeMap::new(),
            legacy_imported: false,
            last_tab: None,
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
    /// Opens a tab at the end, or right after `after` (a link or popup next to its opener).
    /// Showing a tab closes the sessions: `activate` empties `panes`.
    /// Turns a tab that was just opened into a private one, and returns its new id.
    pub fn make_private(&mut self, id: &str) -> Result<String> {
        let fresh = fresh_id('p', &|id| self.tabs.iter().any(|t| t.id == id))?;
        for tab in self.tabs.iter_mut().filter(|t| t.id == id) {
            tab.id.clone_from(&fresh);
        }
        if self.active_tab.as_deref() == Some(id) {
            self.active_tab = Some(fresh.clone());
        }
        Ok(fresh)
    }

    pub fn open_tab(&mut self, url: &str, activate: bool, after: Option<&str>) -> Result<Tab> {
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
            id: fresh_id('t', &|id| self.tabs.iter().any(|t| t.id == id))?,
            url,
            title,
        };
        let at = after
            .and_then(|a| self.tabs.iter().position(|t| t.id == a))
            .map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, tab.clone());
        if activate || self.active_tab.is_none() {
            self.active_tab = Some(tab.id.clone());
        }
        if activate {
            self.panes.clear();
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

    /// Shows a tab (and so closes the sessions). Returns whether anything changed.
    pub fn activate_tab(&mut self, id: &str) -> bool {
        if !self.tabs.iter().any(|t| t.id == id) {
            return false;
        }
        let changed = self.active_tab.as_deref() != Some(id) || !self.panes.is_empty();
        self.active_tab = Some(id.to_string());
        self.panes.clear();
        changed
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

    // ---- profiles
    pub fn session(&self, id: &str) -> Option<&IsolatedSession> {
        self.isolated.iter().find(|s| s.id == id)
    }

    pub fn sessions_in<'a>(
        &'a self,
        profile: &'a str,
    ) -> impl Iterator<Item = &'a IsolatedSession> + 'a {
        self.isolated
            .iter()
            .filter(move |s| s.profile_id == profile)
    }

    /// Adds a profile and switches to it. A profile always starts with its sessions closed.
    pub fn add_profile(&mut self, name: &str) -> Result<Profile> {
        if self.profiles.len() >= MAX_PROFILES {
            return Err(Error::InvalidInput("At most 8 profiles"));
        }
        let name = match clean_name(name) {
            n if n.is_empty() => format!("Profile {}", self.profiles.len() + 1),
            n => n,
        };
        let p = Profile {
            id: fresh_id('p', &|id| self.profiles.iter().any(|p| p.id == id))?,
            name,
        };
        self.profiles.push(p.clone());
        self.active_profile = p.id.clone();
        self.panes.clear();
        Ok(p)
    }

    pub fn rename_profile(&mut self, id: &str, name: &str) -> bool {
        let name = clean_name(name);
        match self.profiles.iter_mut().find(|p| p.id == id) {
            Some(p) if !name.is_empty() && p.name != name => {
                p.name = name;
                true
            }
            _ => false,
        }
    }

    /// Removes a profile and all its sessions; returns the ids of the removed sessions (their
    /// logins and engine data must go too). The last profile cannot be removed.
    pub fn remove_profile(&mut self, id: &str) -> Result<Vec<String>> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Ok(Vec::new());
        }
        if self.profiles.len() < 2 {
            return Err(Error::InvalidInput("The last profile cannot be deleted"));
        }
        self.profiles.retain(|p| p.id != id);
        let gone: Vec<String> = self
            .isolated
            .iter()
            .filter(|s| s.profile_id == id)
            .map(|s| s.id.clone())
            .collect();
        self.isolated.retain(|s| s.profile_id != id);
        if self.active_profile == id {
            self.panes.clear();
        }
        self.sanitize();
        Ok(gone)
    }

    /// Shows another profile; its sessions start closed. Returns whether anything changed.
    pub fn switch_profile(&mut self, id: &str) -> bool {
        if self.active_profile == id || !self.profiles.iter().any(|p| p.id == id) {
            return false;
        }
        self.active_profile = id.to_string();
        self.panes.clear();
        true
    }

    // ---- isolated sessions
    /// Adds a session to the shown profile.
    pub fn add_isolated(
        &mut self,
        name: &str,
        url: &str,
        color: Option<&str>,
    ) -> Result<IsolatedSession> {
        if self.sessions_in(&self.active_profile).count() >= MAX_SESSIONS_PER_PROFILE {
            return Err(Error::InvalidInput("This profile is full (12 sessions)"));
        }
        let url = validate_url(url)?;
        let name = if name.trim().is_empty() {
            host_of(&url)
        } else {
            clean_title(name)
        };
        let s = IsolatedSession {
            id: fresh_id('s', &|id| self.isolated.iter().any(|s| s.id == id))?,
            name,
            url,
            color: color.and_then(clean_color),
            profile_id: self.active_profile.clone(),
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

    /// `to` counts among the sessions of the same profile, as shown on the toolbar.
    pub fn move_isolated(&mut self, id: &str, to: usize) -> bool {
        let Some(at) = self.isolated.iter().position(|s| s.id == id) else {
            return false;
        };
        let profile = self.isolated[at].profile_id.clone();
        let slots: Vec<usize> = (0..self.isolated.len())
            .filter(|&i| self.isolated[i].profile_id == profile)
            .collect();
        let from = slots.iter().position(|&i| i == at).unwrap_or(0);
        let to = to.min(slots.len() - 1);
        if from == to {
            return false;
        }
        let mut group: Vec<IsolatedSession> =
            slots.iter().map(|&i| self.isolated[i].clone()).collect();
        let item = group.remove(from);
        group.insert(to, item);
        for (slot, s) in slots.into_iter().zip(group) {
            self.isolated[slot] = s;
        }
        true
    }

    // ---- panes
    /// Toggles a session of the shown profile as a pane. Returns whether it is open now.
    pub fn toggle_pane(&mut self, id: &str) -> Result<bool> {
        let Some(s) = self.session(id) else {
            return Err(Error::InvalidInput("That session no longer exists"));
        };
        if s.profile_id != self.active_profile {
            return Err(Error::InvalidInput("That session is in another profile"));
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

    /// Makes any data (loaded from disk, or from a misbehaving UI) obey the rules. Things with an
    /// id that is not safe to use in a label or a profile name are dropped.
    pub fn sanitize(&mut self) {
        self.version = WORKSPACE_VERSION;

        // profiles: at least one, at most 8, unique safe ids
        let mut seen = HashSet::new();
        self.profiles
            .retain(|p| valid_id(&p.id) && seen.insert(p.id.clone()));
        self.profiles.truncate(MAX_PROFILES);
        for (i, p) in self.profiles.iter_mut().enumerate() {
            p.name = match clean_name(&p.name) {
                n if n.is_empty() => format!("Profile {}", i + 1),
                n => n,
            };
        }
        if self.profiles.is_empty() {
            let id = fresh_id('p', &|_| false).unwrap_or_else(|_| "pfallback".into());
            self.profiles.push(Profile {
                id,
                name: "Profile 1".into(),
            });
        }
        let first = self.profiles[0].id.clone();
        if !self.profiles.iter().any(|p| p.id == self.active_profile) {
            self.active_profile = first.clone();
        }

        // sessions: safe unique ids, a known profile (older data has none: the first), at most 12 each
        let known: HashSet<String> = self.profiles.iter().map(|p| p.id.clone()).collect();
        let mut seen = HashSet::new();
        let mut per_profile: HashMap<String, usize> = HashMap::new();
        self.isolated.retain_mut(|s| {
            let Ok(u) = validate_url(&s.url) else {
                return false;
            };
            s.url = u;
            s.name = match clean_title(&s.name) {
                n if n.is_empty() => host_of(&s.url),
                n => n,
            };
            s.color = s.color.as_deref().and_then(clean_color);
            if !known.contains(&s.profile_id) {
                s.profile_id = first.clone();
            }
            if !valid_id(&s.id) || !seen.insert(s.id.clone()) {
                return false;
            }
            let n = per_profile.entry(s.profile_id.clone()).or_insert(0);
            *n += 1;
            *n <= MAX_SESSIONS_PER_PROFILE
        });

        // tabs
        let mut seen = HashSet::new();
        self.tabs.retain_mut(|t| match tab_url(&t.url) {
            Ok(u) => {
                t.url = u;
                t.title = clean_title(&t.title);
                valid_id(&t.id) && seen.insert(t.id.clone())
            }
            Err(_) => false,
        });
        self.tabs.truncate(MAX_TABS);
        if self.tabs.is_empty() {
            let id = fresh_id('t', &|_| false).unwrap_or_else(|_| "tfallback".into());
            self.tabs.push(Tab {
                id,
                url: NEWTAB.into(),
                title: "New tab".into(),
            });
        }
        if !self
            .active_tab
            .as_ref()
            .is_some_and(|a| self.tabs.iter().any(|t| &t.id == a))
        {
            let last = self.last_tab.take();
            self.active_tab = last
                .filter(|l| self.tabs.iter().any(|t| &t.id == l))
                .or_else(|| self.tabs.first().map(|t| t.id.clone()));
        }
        if let Some(id) = self.active_tab.as_ref().filter(|a| !is_private_id(a)) {
            self.last_tab = Some(id.clone());
        }

        // panes: unique sessions of the shown profile, at most 6
        let open: HashSet<&str> = self
            .isolated
            .iter()
            .filter(|s| s.profile_id == self.active_profile)
            .map(|s| s.id.as_str())
            .collect();
        let mut seen = HashSet::new();
        self.panes
            .retain(|p| open.contains(p.as_str()) && seen.insert(p.clone()));
        self.panes.truncate(MAX_PANES);

        let isolated_ids: HashSet<&str> = self.isolated.iter().map(|s| s.id.as_str()).collect();
        self.weights
            .retain(|k, w| (k == TAB_KEY || isolated_ids.contains(k.as_str())) && w.is_finite());
        for w in self.weights.values_mut() {
            *w = w.clamp(0.05, 100.0);
        }
    }

    // ---- bringing in what the older interface kept
    /// The workspace the interface's stand-in saved under kv key `workspace` (T3). `None` if it is
    /// not JSON or holds nothing worth keeping (no web tab, no session).
    pub fn from_interface_json(raw: &str) -> Option<Workspace> {
        let mut w: Workspace = serde_json::from_str(raw).ok()?;
        w.sanitize();
        let has_web_tab = w.tabs.iter().any(|t| !is_internal(&t.url));
        (has_web_tab || !w.isolated.is_empty()).then(|| {
            w.legacy_imported = true;
            w
        })
    }

    /// The tabs of the first interface (M1, kv key `app`): its web tabs, the active one, and each AI
    /// provider that a workstation tab used becomes an isolated session of the first profile.
    pub fn from_m1_json(raw: &str) -> Option<Workspace> {
        let v: Value = serde_json::from_str(raw).ok()?;
        let saved_tabs = v.get("tabs")?.as_array()?;
        let active = v.get("activeId").and_then(Value::as_str);
        let mut w = Workspace {
            tabs: Vec::new(),
            ..Workspace::default()
        };
        w.tabs.clear();
        let mut active_idx = None;
        let mut providers: Vec<&str> = Vec::new();
        for t in saved_tabs {
            match t.get("kind").and_then(Value::as_str) {
                Some("web") => {
                    let Some(url) = t.get("url").and_then(Value::as_str) else {
                        continue;
                    };
                    let Ok(url) = validate_url(url) else {
                        continue;
                    };
                    if w.tabs.len() >= MAX_TABS {
                        continue;
                    }
                    if t.get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|i| Some(i) == active)
                    {
                        active_idx = Some(w.tabs.len());
                    }
                    let title = t.get("title").and_then(Value::as_str).unwrap_or("");
                    let Ok(id) = fresh_id('t', &|id| w.tabs.iter().any(|x| x.id == id)) else {
                        continue;
                    };
                    w.tabs.push(Tab {
                        id,
                        url,
                        title: clean_title(title),
                    });
                }
                Some("workstation") => {
                    for p in t
                        .pointer("/ws/panes")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(id) = p.get("provider").and_then(Value::as_str) {
                            if !providers.contains(&id) {
                                providers.push(id);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for id in providers {
            if let Some((_, name, url, color)) = PROVIDERS.iter().find(|p| p.0 == id) {
                if w.sessions_in(&w.active_profile).count() >= MAX_SESSIONS_PER_PROFILE {
                    break;
                }
                let _ = w.add_isolated(name, url, Some(color));
            }
        }
        if w.tabs.is_empty() && w.isolated.is_empty() {
            return None;
        }
        w.active_tab = active_idx.and_then(|i| w.tabs.get(i)).map(|t| t.id.clone());
        w.sanitize();
        w.legacy_imported = true;
        Some(w)
    }
}

/// The AI sites the first interface offered: `(id, name, address, colour)`.
const PROVIDERS: &[(&str, &str, &str, &str)] = &[
    ("claude", "Claude", "https://claude.ai/new", "#d4a27f"),
    ("chatgpt", "ChatGPT", "https://chatgpt.com/", "#7fd1b0"),
    (
        "gemini",
        "Gemini",
        "https://gemini.google.com/app",
        "#9aa8ff",
    ),
    (
        "perplexity",
        "Perplexity",
        "https://www.perplexity.ai/",
        "#6fc3d6",
    ),
    (
        "mistral",
        "Le Chat",
        "https://chat.mistral.ai/chat",
        "#f0a45c",
    ),
    (
        "deepseek",
        "DeepSeek",
        "https://chat.deepseek.com/",
        "#7aa6e0",
    ),
    ("grok", "Grok", "https://grok.com/", "#c9c9d1"),
    (
        "copilot",
        "Copilot",
        "https://copilot.microsoft.com/",
        "#e6a1c0",
    ),
];

fn internal_title(url: &str) -> String {
    match url.strip_prefix(INTERNAL_PREFIX).unwrap_or("") {
        "newtab" => "New tab",
        "settings" => "Settings",
        "downloads" => "Downloads",
        "history" => "History",
        "extensions" => "Extensions",
        "overview" => "Overview",
        _ => "",
    }
    .to_string()
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split(['/', '?', '#']).next())
        // Drop `user:password@`, which must not end up as a name on screen.
        .and_then(|authority| authority.rsplit('@').next())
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

    fn tab_ids(w: &Workspace) -> Vec<String> {
        w.tabs.iter().map(|t| t.id.clone()).collect()
    }
    fn add(w: &mut Workspace, name: &str) -> String {
        w.add_isolated(name, "https://a.com", None).unwrap().id
    }

    #[test]
    fn a_fresh_workspace_has_one_new_tab_and_one_profile() {
        let w = Workspace::default();
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.tabs[0].url, "threadix://newtab");
        assert_eq!(w.active_tab.as_deref(), Some(w.tabs[0].id.as_str()));
        assert_eq!(w.profiles.len(), 1);
        assert_eq!(w.profiles[0].name, "Profile 1");
        assert_eq!(w.active_profile, w.profiles[0].id);
        assert!(
            w.view(&w.tabs[0].id).is_none(),
            "internal pages have no webview"
        );
    }

    #[test]
    fn ids_are_safe_for_labels_and_profile_names() {
        let mut w = Workspace::default();
        let t = w.open_tab("https://a.com", true, None).unwrap();
        let s = w.add_isolated("a", "https://a.com", None).unwrap();
        let p = w.add_profile("x").unwrap();
        for id in [&t.id, &s.id, &p.id, &w.tabs[0].id] {
            assert!(valid_id(id), "{id}");
        }
        assert!(!valid_id("") && !valid_id("s-abc") && !valid_id("a/b") && !valid_id("..\\x"));
        assert!(!valid_id("abcdefghijklmnop"), "16 characters is too long");
        assert!(valid_id("abcdefghijklmno"));
    }

    #[test]
    fn opening_tabs_and_activation() {
        let mut w = Workspace::default();
        let a = w.open_tab("https://a.com", true, None).unwrap();
        let b = w.open_tab("https://b.com", false, None).unwrap();
        assert_eq!(w.active_tab.as_deref(), Some(a.id.as_str()));
        assert_eq!(w.view(&b.id).unwrap().isolation, Isolation::Shared);
        assert!(w.open_tab("javascript:alert(1)", true, None).is_err());
        assert!(w.open_tab("threadix://secrets", true, None).is_err());
        assert!(w.activate_tab(&b.id) && !w.activate_tab(&b.id) && !w.activate_tab("nope"));
    }

    #[test]
    fn a_tab_can_open_right_after_its_opener() {
        let mut w = Workspace::default();
        let a = w.open_tab("https://a.com", false, None).unwrap();
        let b = w.open_tab("https://b.com", false, None).unwrap();
        let c = w.open_tab("https://c.com", false, Some(&a.id)).unwrap();
        assert_eq!(tab_ids(&w)[1..], [a.id.clone(), c.id.clone(), b.id.clone()]);
        let d = w.open_tab("https://d.com", false, Some("gone")).unwrap();
        assert_eq!(
            tab_ids(&w).last(),
            Some(&d.id),
            "an unknown opener means the end"
        );
    }

    #[test]
    fn showing_a_tab_closes_the_sessions() {
        let mut w = Workspace::default();
        let s = add(&mut w, "a");
        w.toggle_pane(&s).unwrap();
        let first = w.tabs[0].id.clone();
        assert!(
            w.activate_tab(&first),
            "same tab, but the panes closed: that is a change"
        );
        assert!(w.panes.is_empty());
        w.toggle_pane(&s).unwrap();
        w.open_tab("https://b.com", false, None).unwrap();
        assert_eq!(w.panes.len(), 1, "a background tab changes nothing");
        w.open_tab("https://c.com", true, None).unwrap();
        assert!(w.panes.is_empty());
    }

    #[test]
    fn closing_the_active_tab_picks_a_neighbour_and_never_leaves_zero() {
        let mut w = Workspace::default();
        let first = w.tabs[0].id.clone();
        let a = w.open_tab("https://a.com", true, None).unwrap();
        let b = w.open_tab("https://b.com", false, None).unwrap();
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
            w.open_tab("https://a.com", false, None).unwrap();
        }
        assert!(w.open_tab("https://a.com", false, None).is_err());
        let last = tab_ids(&w).pop().unwrap();
        assert!(w.move_tab(&last, 0));
        assert_eq!(tab_ids(&w)[0], last);
        assert!(!w.move_tab(&last, 0));
    }

    #[test]
    fn pages_update_their_tab_but_only_with_valid_data() {
        let mut w = Workspace::default();
        let t = w.open_tab("https://a.com", true, None).unwrap();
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
            (c.name.as_str(), c.color.as_deref(), c.profile_id.as_str()),
            ("claude.ai", Some("#d97757"), w.active_profile.as_str())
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
        let bad = IsolatedEdit {
            url: Some("nonsense".into()),
            ..Default::default()
        };
        assert!(w.edit_isolated(&c.id, &bad).is_err());
        assert!(w.remove_isolated(&c.id) && !w.remove_isolated(&c.id));
    }

    #[test]
    fn twelve_sessions_per_profile_not_twelve_in_total() {
        let mut w = Workspace::default();
        for i in 0..MAX_SESSIONS_PER_PROFILE {
            w.add_isolated(&format!("s{i}"), "https://a.com", None)
                .unwrap();
        }
        let err = w
            .add_isolated("one more", "https://a.com", None)
            .err()
            .expect("full");
        assert!(err.to_string().contains("full"), "{err}");
        // another profile has room again
        w.add_profile("Second").unwrap();
        for i in 0..MAX_SESSIONS_PER_PROFILE {
            w.add_isolated(&format!("t{i}"), "https://b.com", None)
                .unwrap();
        }
        assert!(w.add_isolated("x", "https://b.com", None).is_err());
        assert_eq!(w.isolated.len(), 2 * MAX_SESSIONS_PER_PROFILE);
        // removing one frees one place
        let victim = w.isolated.last().unwrap().id.clone();
        assert!(w.remove_isolated(&victim));
        assert!(w.add_isolated("x", "https://b.com", None).is_ok());
    }

    #[test]
    fn eight_profiles_at_most() {
        let mut w = Workspace::default();
        for _ in 1..MAX_PROFILES {
            w.add_profile("").unwrap();
        }
        assert_eq!(w.profiles.len(), MAX_PROFILES);
        assert_eq!(
            w.profiles[7].name, "Profile 8",
            "an empty name gets a numbered one"
        );
        assert!(w.add_profile("ninth").is_err());
        assert_eq!(w.profiles.len(), MAX_PROFILES);
    }

    #[test]
    fn a_new_profile_is_shown_with_its_sessions_closed() {
        let mut w = Workspace::default();
        let s = add(&mut w, "a");
        w.toggle_pane(&s).unwrap();
        let first = w.active_profile.clone();
        let p = w.add_profile("Work").unwrap();
        assert_eq!(
            (w.active_profile.as_str(), p.name.as_str()),
            (p.id.as_str(), "Work")
        );
        assert!(w.panes.is_empty());
        let t = add(&mut w, "b");
        assert_eq!(
            w.session(&t).unwrap().profile_id,
            p.id,
            "added to the shown profile"
        );
        assert!(
            w.toggle_pane(&s).is_err(),
            "a session of another profile cannot be opened"
        );
        assert!(w.switch_profile(&first));
        assert!(!w.switch_profile(&first) && !w.switch_profile("nope"));
        assert!(w.panes.is_empty(), "switching closes the sessions again");
        assert!(w.toggle_pane(&s).unwrap());
    }

    #[test]
    fn profiles_are_renamed_and_removed_with_their_sessions() {
        let mut w = Workspace::default();
        let keep = add(&mut w, "keep");
        let first = w.active_profile.clone();
        let p = w.add_profile("Work").unwrap();
        let (a, b) = (add(&mut w, "a"), add(&mut w, "b"));
        w.toggle_pane(&a).unwrap();
        assert!(w.rename_profile(&p.id, "  Client  ") && !w.rename_profile(&p.id, "Client"));
        assert!(!w.rename_profile(&p.id, "   ") && !w.rename_profile("nope", "x"));
        assert_eq!(w.profiles[1].name, "Client");

        let mut gone = w.remove_profile(&p.id).unwrap();
        gone.sort();
        let mut want = vec![a.clone(), b.clone()];
        want.sort();
        assert_eq!(gone, want, "the caller learns which sessions to wipe");
        assert_eq!(
            w.active_profile, first,
            "the shown profile was removed: the first takes over"
        );
        assert!(w.panes.is_empty());
        assert_eq!(w.isolated.len(), 1);
        assert!(w.session(&keep).is_some() && w.session(&a).is_none());
        assert!(w.remove_profile("nope").unwrap().is_empty());
        assert!(w.remove_profile(&first).is_err(), "the last profile stays");
        assert_eq!(w.profiles.len(), 1);
    }

    #[test]
    fn removing_a_profile_that_is_not_shown_keeps_the_open_panes() {
        let mut w = Workspace::default();
        let s = add(&mut w, "a");
        let first = w.active_profile.clone();
        let p = w.add_profile("Other").unwrap();
        w.switch_profile(&first);
        w.toggle_pane(&s).unwrap();
        w.remove_profile(&p.id).unwrap();
        assert_eq!(w.panes, vec![s]);
    }

    #[test]
    fn sessions_move_among_their_own_profile() {
        let mut w = Workspace::default();
        let a = add(&mut w, "a");
        let first = w.active_profile.clone();
        w.add_profile("two").unwrap();
        let (x, y, z) = (add(&mut w, "x"), add(&mut w, "y"), add(&mut w, "z"));
        w.switch_profile(&first);
        let b = add(&mut w, "b");
        // storage order is a, x, y, z, b; the second profile shows x y z
        assert!(w.move_isolated(&z, 0));
        let order: Vec<_> = w.isolated.iter().map(|s| s.id.clone()).collect();
        assert_eq!(
            order,
            vec![a.clone(), z.clone(), x.clone(), y.clone(), b.clone()]
        );
        assert!(!w.move_isolated(&z, 0), "no change");
        assert!(w.move_isolated(&z, 99), "clamped to the end of the group");
        let order: Vec<_> = w.isolated.iter().map(|s| s.id.clone()).collect();
        assert_eq!(
            order,
            vec![a, x, y, z, b],
            "the other profile's sessions did not move"
        );
        assert!(!w.move_isolated("nope", 0));
    }

    #[test]
    fn panes_toggle_and_are_capped() {
        let mut w = Workspace::default();
        let made: Vec<_> = (0..MAX_SESSIONS_PER_PROFILE)
            .map(|i| add(&mut w, &format!("s{i}")))
            .collect();
        assert!(w.toggle_pane(&made[0]).unwrap());
        assert!(!w.toggle_pane(&made[0]).unwrap());
        for id in made.iter().take(MAX_PANES) {
            assert!(w.toggle_pane(id).unwrap());
        }
        let err = w.toggle_pane(&made[MAX_PANES]).unwrap_err();
        assert!(err.to_string().contains("At most 6"), "{err}");
        assert!(w.toggle_pane("nope").is_err());
        assert_eq!(w.panes.len(), MAX_PANES);
        assert!(
            !w.toggle_pane(&made[0]).unwrap(),
            "an open pane can always be closed"
        );
    }

    #[test]
    fn removing_an_isolated_session_closes_its_pane_and_weight() {
        let mut w = Workspace::default();
        let s = add(&mut w, "a");
        w.toggle_pane(&s).unwrap();
        w.set_weights(BTreeMap::from([(TAB_KEY.into(), 2.0), (s.clone(), 1.0)]));
        assert!(w.remove_isolated(&s));
        assert!(w.panes.is_empty());
        assert_eq!(w.weights.keys().collect::<Vec<_>>(), vec![TAB_KEY]);
    }

    #[test]
    fn weights_are_cleaned() {
        let mut w = Workspace::default();
        let s = add(&mut w, "a");
        assert!(w.set_weights(BTreeMap::from([
            (TAB_KEY.into(), f32::NAN),
            (s.clone(), 0.0),
            ("ghost".into(), 1.0),
        ])));
        assert_eq!(w.weights.len(), 1, "NaN and unknown keys are dropped");
        assert_eq!(
            w.weights[&s], 0.05,
            "tiny weights are lifted so a pane never vanishes"
        );
        assert!(!w.set_weights(w.weights.clone()), "no change");
    }

    #[test]
    fn an_old_workspace_without_profiles_moves_into_profile_1() {
        // the shape saved before profiles existed (snake_case keys, no profile fields)
        let json = r##"{"isolated":[{"id":"a","name":"","url":"https://a.com"},{"id":"a","name":"dup","url":"https://b.com"},{"id":"b","name":"bad","url":"ftp://x"},{"id":"c","name":"C","url":"https://c.com","color":"#112233"}],
                       "tabs":[{"id":"t1","url":"javascript:x","title":""}],
                       "active_tab":"gone","panes":["a","a","zzz","c"]}"##;
        let mut w: Workspace = serde_json::from_str(json).unwrap();
        w.sanitize();
        assert_eq!(w.profiles.len(), 1);
        assert_eq!(w.profiles[0].name, "Profile 1");
        assert_eq!(w.active_profile, w.profiles[0].id);
        assert_eq!(
            w.isolated.len(),
            2,
            "the duplicate and the bad address are gone"
        );
        assert!(w.isolated.iter().all(|s| s.profile_id == w.active_profile));
        assert_eq!(w.isolated[0].name, "a.com");
        assert_eq!(w.tabs.len(), 1, "the bad tab was replaced by a new tab");
        assert!(w.tabs[0].url.ends_with("newtab"));
        assert_eq!(w.active_tab, Some(w.tabs[0].id.clone()));
        assert_eq!(w.panes, vec!["a".to_string(), "c".to_string()]);
        assert_eq!(w.version, 2);
    }

    #[test]
    fn loaded_data_that_breaks_the_limits_is_cut_back() {
        let sessions: Vec<_> = (0..20)
            .map(|i| {
                format!(r#"{{"id":"s{i}","name":"n","url":"https://a.com","profileId":"p1"}}"#)
            })
            .collect();
        let json = format!(
            r#"{{"profiles":[{{"id":"p1","name":"One"}},{{"id":"p1","name":"dup"}}],"activeProfile":"p1","isolated":[{}],
                 "panes":["s0","s1","s2","s3","s4","s5","s6","s7"]}}"#,
            sessions.join(",")
        );
        let mut w: Workspace = serde_json::from_str(&json).unwrap();
        w.sanitize();
        assert_eq!(w.profiles.len(), 1);
        assert_eq!(w.isolated.len(), MAX_SESSIONS_PER_PROFILE);
        assert_eq!(w.panes.len(), MAX_PANES);
        let many: Vec<_> = (0..12)
            .map(|i| format!(r#"{{"id":"p{i}","name":"x"}}"#))
            .collect();
        let mut w: Workspace =
            serde_json::from_str(&format!(r#"{{"profiles":[{}]}}"#, many.join(","))).unwrap();
        w.sanitize();
        assert_eq!(w.profiles.len(), MAX_PROFILES);
    }

    #[test]
    fn panes_of_another_profile_and_unsafe_ids_do_not_survive_loading() {
        let json = r#"{"profiles":[{"id":"p1","name":"One"},{"id":"p2","name":"Two"}],"activeProfile":"p2",
            "isolated":[{"id":"a","name":"A","url":"https://a.com","profileId":"p1"},
                        {"id":"b","name":"B","url":"https://b.com","profileId":"p2"},
                        {"id":"../evil","name":"E","url":"https://e.com","profileId":"p2"},
                        {"id":"c","name":"C","url":"https://c.com","profileId":"nope"}],
            "tabs":[{"id":"bad id","url":"https://x.com","title":""},{"id":"t1","url":"https://y.com","title":""}],
            "panes":["a","b","c"],"weights":{"a":1,"b":3}}"#;
        let mut w: Workspace = serde_json::from_str(json).unwrap();
        w.sanitize();
        let ids: Vec<_> = w.isolated.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"], "the unsafe id is dropped");
        assert_eq!(
            w.session("c").unwrap().profile_id,
            "p1",
            "an unknown profile becomes the first"
        );
        assert_eq!(
            w.panes,
            vec!["b".to_string()],
            "only sessions of the shown profile can be open"
        );
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.tabs[0].id, "t1");
    }

    #[test]
    fn the_saved_form_round_trips_and_reads_snake_case() {
        let mut w = Workspace::default();
        add(&mut w, "a");
        w.add_profile("Two").unwrap();
        let json = serde_json::to_string(&w).unwrap();
        assert!(
            json.contains("\"activeTab\"")
                && json.contains("\"profileId\"")
                && json.contains("\"activeProfile\"")
        );
        let back: Workspace = serde_json::from_str(&json).unwrap();
        assert!(back == w);
        let old: Workspace =
            serde_json::from_str(r#"{"active_tab":"x","active_profile":"y"}"#).unwrap();
        assert_eq!(
            (old.active_tab.as_deref(), old.active_profile.as_str()),
            (Some("x"), "y")
        );
    }

    #[test]
    fn debug_hides_addresses() {
        let mut w = Workspace::default();
        w.open_tab("https://very-private.example", true, None)
            .unwrap();
        w.add_isolated("secret-name", "https://very-private.example", None)
            .unwrap();
        let shown = format!("{w:?}");
        assert!(
            !shown.contains("private") && !shown.contains("secret"),
            "{shown}"
        );
    }

    #[test]
    fn view_specs_know_their_cookie_jar() {
        let mut w = Workspace::default();
        let t = w.open_tab("https://a.com", true, None).unwrap();
        let s = add(&mut w, "a");
        assert_eq!(w.view(&t.id).unwrap().cookie_key(), "@shared");
        assert_eq!(w.view(&s).unwrap().cookie_key(), s);
        assert!(w.view("missing").is_none());
    }

    #[test]
    fn two_sessions_never_share_an_id_or_a_jar() {
        let mut w = Workspace::default();
        let ids: HashSet<String> = (0..MAX_SESSIONS_PER_PROFILE)
            .map(|i| add(&mut w, &format!("s{i}")))
            .collect();
        assert_eq!(ids.len(), MAX_SESSIONS_PER_PROFILE);
        assert!(!ids.contains("@shared"));
    }

    #[test]
    fn address_bar_text_becomes_a_tab_address() {
        let e = SearchEngine::DuckDuckGo;
        assert_eq!(resolve_tab_input("  ", e).unwrap(), NEWTAB);
        assert_eq!(
            resolve_tab_input("threadix://settings", e).unwrap(),
            "threadix://settings"
        );
        assert_eq!(
            resolve_tab_input("example.com", e).unwrap(),
            "https://example.com"
        );
        assert!(resolve_tab_input("two words", e)
            .unwrap()
            .starts_with("https://duckduckgo.com/?q=two+words"));
        assert!(resolve_tab_input("javascript:alert(1)", e).is_err());
    }

    #[test]
    fn a_session_needs_an_address_not_a_search() {
        let e = SearchEngine::Google;
        assert_eq!(
            resolve_session_input("claude.ai", e).unwrap(),
            "https://claude.ai"
        );
        assert!(resolve_session_input("best pizza", e).is_err());
        assert!(resolve_session_input("", e).is_err());
        assert!(resolve_session_input("file:///c:/x", e).is_err());
    }

    #[test]
    fn the_interface_workspace_is_imported_and_junk_is_not() {
        let mut mine = Workspace::default();
        mine.open_tab("https://a.com", true, None).unwrap();
        let s = add(&mut mine, "Claude");
        mine.toggle_pane(&s).unwrap();
        let raw = serde_json::to_string(&mine).unwrap();
        let got = Workspace::from_interface_json(&raw).unwrap();
        assert!(got.legacy_imported);
        assert_eq!(
            (got.tabs.len(), got.isolated.len(), got.panes.len()),
            (2, 1, 1)
        );
        assert!(Workspace::from_interface_json("not json").is_none());
        assert!(Workspace::from_interface_json(
            &serde_json::to_string(&Workspace::default()).unwrap()
        )
        .is_none());
        // what the stand-in in the interface really wrote: 8-character base-36 ids
        let real = r#"{"tabs":[{"id":"k3j9x0ab","url":"https://a.com/","title":"A"}],"activeTab":"k3j9x0ab",
            "isolated":[{"id":"q1w2e3r4","name":"Claude","url":"https://claude.ai/new","color":null,"profileId":"zz11"}],
            "profiles":[{"id":"zz11","name":"Profile 1"}],"activeProfile":"zz11","panes":["q1w2e3r4"],"weights":{"q1w2e3r4":1}}"#;
        let got = Workspace::from_interface_json(real).unwrap();
        assert_eq!(got.panes, vec!["q1w2e3r4".to_string()]);
        assert_eq!(got.session("q1w2e3r4").unwrap().profile_id, "zz11");
    }

    #[test]
    fn m1_tabs_and_providers_are_imported() {
        let raw = r#"{"tabs":[
            {"id":"n1","kind":"newtab","url":"","title":"New Tab"},
            {"id":"p1","kind":"web","url":"https://board.example.com/p/12","title":"Board"},
            {"id":"p2","kind":"web","url":"javascript:alert(1)","title":"bad"},
            {"id":"p3","kind":"web","url":"https://notes.example.com","title":"Notes"},
            {"id":"w1","kind":"workstation","ws":{"panes":[{"provider":"claude"},{"provider":"chatgpt"},{"provider":"nope"}]}},
            {"id":"w2","kind":"workstation","ws":{"panes":[{"provider":"claude"}]}}],
            "activeId":"p3"}"#;
        let w = Workspace::from_m1_json(raw).unwrap();
        assert!(w.legacy_imported);
        let urls: Vec<_> = w.tabs.iter().map(|t| t.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://board.example.com/p/12",
                "https://notes.example.com"
            ]
        );
        assert_eq!(w.active_tab.as_deref(), Some(w.tabs[1].id.as_str()));
        let names: Vec<_> = w.isolated.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["Claude", "ChatGPT"],
            "each known provider once, unknown ones skipped"
        );
        assert!(w.isolated.iter().all(|s| s.profile_id == w.active_profile));
        assert!(w.panes.is_empty());
    }

    #[test]
    fn m1_with_nothing_worth_keeping_imports_nothing() {
        assert!(Workspace::from_m1_json("{}").is_none());
        assert!(Workspace::from_m1_json("nope").is_none());
        assert!(
            Workspace::from_m1_json(r#"{"tabs":[{"kind":"newtab"},{"kind":"settings"}]}"#)
                .is_none()
        );
        let only_chips = Workspace::from_m1_json(
            r#"{"tabs":[{"kind":"workstation","ws":{"panes":[{"provider":"grok"}]}}]}"#,
        )
        .unwrap();
        assert_eq!(
            only_chips.tabs.len(),
            1,
            "a blank tab is added so there is always one"
        );
        assert!(only_chips.tabs[0].url.ends_with("newtab"));
        assert_eq!(only_chips.isolated.len(), 1);
    }

    #[test]
    fn a_session_named_after_its_address_never_shows_a_password() {
        let mut w = Workspace::default();
        let s = w
            .add_isolated("", "https://me:hunter2@example.com/x", None)
            .unwrap();
        assert_eq!(s.name, "example.com");
    }
}

#[cfg(test)]
mod private_tab_tests {
    use super::*;

    #[test]
    fn a_private_tab_is_never_saved() {
        let mut w = Workspace::default();
        let tab = w.open_tab("https://secret.example", true, None).unwrap();
        let id = w.make_private(&tab.id).unwrap();
        assert!(is_private_id(&id));
        assert_eq!(w.active_tab.as_deref(), Some(id.as_str()));
        assert!(w.tabs.iter().any(|t| t.id == id));
        let saved = serde_json::to_value(&w).unwrap();
        assert!(!saved["tabs"].to_string().contains("secret.example"));
    }

    #[test]
    fn quitting_on_a_private_tab_comes_back_to_the_last_normal_one() {
        let mut w = Workspace::default();
        w.sanitize();
        let normal = w.open_tab("https://a.example", true, None).unwrap();
        w.sanitize();
        let tab = w.open_tab("https://secret.example", true, None).unwrap();
        w.make_private(&tab.id).unwrap();
        w.sanitize();
        let saved = serde_json::to_string(&w).unwrap();
        let mut back: Workspace = serde_json::from_str(&saved).unwrap();
        back.sanitize();
        assert_eq!(back.active_tab, Some(normal.id));
    }
}
