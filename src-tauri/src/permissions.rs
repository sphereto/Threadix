//! What sites may use: camera, microphone, location, notifications, clipboard and autoplay (T08).
//!
//! A page asks; the answer comes from, in this order, the choice remembered for that site, the
//! built-in rule, and last the person. The remembered choices are kept in the encrypted state under
//! one key, so they are readable only while unlocked and gone from the computer's plain files.
//!
//! The engine's own permission callback must answer at once, so it cannot wait for a person. On
//! Windows the engine's *deferral* is used instead (see `platform`): the request is held while the
//! interface asks, and finished when the answer arrives, when the page is left or closed, or when
//! the app locks (denied).

use crate::{persist::guard, security, store::Store, util};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::BTreeMap, sync::Mutex};
use tauri::{AppHandle, Manager, Webview};

const KEY: &str = "sitePermissions";
/// Remembered sites. More than this is refused rather than silently forgetting older choices.
const MAX_SITES: usize = 300;
/// Requests waiting for an answer at once. Further ones are denied, so a page cannot pile them up.
const MAX_WAITING: usize = 8;

// ---- what can be asked -----------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Camera,
    Microphone,
    Geolocation,
    Notifications,
    Clipboard,
    Autoplay,
    /// Asked by the engine itself, in its own words: a second download in a row, and saving into a
    /// file the person picked. Refusing those quietly only looked like a broken site.
    #[cfg_attr(not(windows), allow(dead_code))]
    Engine,
    /// Anything else the engine can ask for (sensors, MIDI, fonts...). Always denied.
    Other,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Geolocation => "geolocation",
            Self::Notifications => "notifications",
            Self::Clipboard => "clipboard",
            Self::Autoplay => "autoplay",
            Self::Engine | Self::Other => "other",
        }
    }

    /// The kinds the person can decide about. `Other` is not one of them.
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Camera,
            Self::Microphone,
            Self::Geolocation,
            Self::Notifications,
            Self::Clipboard,
            Self::Autoplay,
        ]
        .into_iter()
        .find(|k| k.name() == name)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    Allow,
    Deny,
}

impl Decision {
    fn name(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum Verdict {
    Allow,
    Deny,
    Ask,
}

/// `scheme://host[:port]` of a web address, lower case, or `None` for anything that is not a
/// plain web address (a page cannot ask from `file:` or `data:`).
pub fn origin_of(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    Some(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

/// Secure contexts: https, and this computer's own address over http (for development).
pub fn secure(origin: &str) -> bool {
    let Ok(url) = url::Url::parse(origin) else {
        return false;
    };
    url.scheme() == "https" || matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// The built-in rule, given what is remembered for the site.
///
/// - What the engine asks beyond the six kinds is always denied.
/// - Autoplay is allowed unless the person blocked the site (video sites would break otherwise).
/// - The rest need a secure site and are asked about, unless a choice is remembered.
pub fn verdict(kind: Kind, secure: bool, stored: Option<Decision>) -> Verdict {
    let from_choice = |d: Decision| match d {
        Decision::Allow => Verdict::Allow,
        Decision::Deny => Verdict::Deny,
    };
    match kind {
        Kind::Other | Kind::Engine => Verdict::Deny,
        Kind::Autoplay => stored.map_or(Verdict::Allow, from_choice),
        _ if !secure => Verdict::Deny,
        _ => stored.map_or(Verdict::Ask, from_choice),
    }
}

// ---- remembered choices ----------------------------------------------------------------------

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Entry {
    pub origin: String,
    pub kind: String,
    pub decision: String,
}

/// Site -> kind -> "allow" | "deny", as stored.
#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct Book(BTreeMap<String, BTreeMap<String, String>>);

impl Book {
    /// Reads what was stored. Anything damaged or unknown is dropped, never trusted.
    pub fn parse(text: &str) -> Self {
        let mut book: Self = serde_json::from_str(text).unwrap_or_default();
        for kinds in book.0.values_mut() {
            kinds.retain(|k, d| Kind::from_name(k).is_some() && Decision::from_name(d).is_some());
        }
        book.0
            .retain(|origin, kinds| !kinds.is_empty() && origin_of(origin).is_some());
        book
    }

    pub fn get(&self, origin: &str, kind: Kind) -> Option<Decision> {
        self.0
            .get(origin)
            .and_then(|k| k.get(kind.name()))
            .and_then(|d| Decision::from_name(d))
    }

    /// `None` forgets the choice (the site is asked about again).
    pub fn set(
        &mut self,
        origin: &str,
        kind: Kind,
        decision: Option<Decision>,
    ) -> Result<(), String> {
        if matches!(kind, Kind::Other | Kind::Engine)
            || origin_of(origin).as_deref() != Some(origin)
        {
            return Err("That is not a site or a permission that can be remembered.".into());
        }
        match decision {
            Some(d) => {
                if !self.0.contains_key(origin) && self.0.len() >= MAX_SITES {
                    return Err("Too many sites are remembered. Reset some first.".into());
                }
                self.0
                    .entry(origin.to_string())
                    .or_default()
                    .insert(kind.name().to_string(), d.name().to_string());
            }
            None => {
                if let Some(kinds) = self.0.get_mut(origin) {
                    kinds.remove(kind.name());
                    if kinds.is_empty() {
                        self.0.remove(origin);
                    }
                }
            }
        }
        Ok(())
    }

    /// One site, or every site.
    pub fn reset(&mut self, origin: Option<&str>) {
        match origin {
            Some(o) => {
                self.0.remove(o);
            }
            None => self.0.clear(),
        }
    }

    pub fn list(&self) -> Vec<Entry> {
        self.0
            .iter()
            .flat_map(|(origin, kinds)| {
                kinds.iter().map(|(kind, decision)| Entry {
                    origin: origin.clone(),
                    kind: kind.clone(),
                    decision: decision.clone(),
                })
            })
            .collect()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }
}

/// Reads and writes the book in the encrypted state. One at a time, so two changes cannot undo
/// each other.
static BOOK_BUSY: Mutex<()> = Mutex::new(());

fn read_book(store: &Store) -> Result<Book, String> {
    Ok(store
        .kv_get(KEY)?
        .map_or_else(Book::default, |t| Book::parse(&t)))
}

fn change_book(
    store: &Store,
    change: impl FnOnce(&mut Book) -> Result<(), String>,
) -> Result<(), String> {
    let _one_at_a_time = guard(&BOOK_BUSY);
    let mut book = read_book(store)?;
    change(&mut book)?;
    store.kv_set(KEY, book.to_json())
}

// ---- requests waiting for the person ---------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub id: u64,
    pub label: String,
    pub origin: String,
    pub kind: Kind,
}

#[derive(Default)]
pub struct Pending(Mutex<PendingInner>);

#[derive(Default)]
struct PendingInner {
    next: u64,
    items: Vec<Waiting>,
}

impl Pending {
    /// `None` when too many are waiting already.
    pub fn add(&self, label: &str, origin: &str, kind: Kind) -> Option<Waiting> {
        let mut inner = guard(&self.0);
        if inner.items.len() >= MAX_WAITING {
            return None;
        }
        inner.next += 1;
        let item = Waiting {
            id: inner.next,
            label: label.to_string(),
            origin: origin.to_string(),
            kind,
        };
        inner.items.push(item.clone());
        Some(item)
    }

    pub fn take(&self, id: u64) -> Option<Waiting> {
        let mut inner = guard(&self.0);
        let at = inner.items.iter().position(|w| w.id == id)?;
        Some(inner.items.remove(at))
    }

    pub fn take_label(&self, label: &str) -> Vec<Waiting> {
        let mut inner = guard(&self.0);
        let (gone, kept) = std::mem::take(&mut inner.items)
            .into_iter()
            .partition(|w| w.label == label);
        inner.items = kept;
        gone
    }

    pub fn take_all(&self) -> Vec<Waiting> {
        std::mem::take(&mut guard(&self.0).items)
    }
}

// ---- what happens when a page asks -----------------------------------------------------------

#[cfg_attr(not(windows), allow(dead_code))] // only the Windows engine reports requests
#[derive(PartialEq, Eq, Debug)]
pub enum Outcome {
    Allow,
    Deny,
    /// Held until the person answers; the number identifies the request.
    Wait(u64),
    /// Left to the engine's own question.
    Engine,
}

/// Pages that were given the camera or the microphone and are still there.
static CAPTURING: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn allowed(label: &str, kind: Kind) {
    if matches!(kind, Kind::Camera | Kind::Microphone) {
        guard(&CAPTURING).push(label.to_string());
    }
}

/// The page in this view was replaced by another, which has asked for nothing yet.
pub fn page_left(label: &str) {
    guard(&CAPTURING).retain(|l| l != label);
}

pub fn take_capturing() -> Vec<String> {
    let mut all = std::mem::take(&mut *guard(&CAPTURING));
    all.sort();
    all.dedup();
    all
}

/// The page (`label`) at `url`, or a frame inside it, asks for `kind`. As in Chrome the question and
/// the remembered choice belong to the site in the address bar, which is the one that let the frame
/// ask: otherwise an answer given once would hold wherever that frame is embedded. Called by the engine on its own thread.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn requested(app: &AppHandle, label: &str, url: &str, kind: Kind) -> Outcome {
    let (Some(origin), Some(store), Some(pending)) = (
        origin_of(url),
        app.try_state::<Store>(),
        app.try_state::<Pending>(),
    ) else {
        return Outcome::Deny;
    };
    // Locked: the book cannot be read, so nothing is allowed.
    let Ok(book) = read_book(&store) else {
        return Outcome::Deny;
    };
    if kind == Kind::Engine {
        return Outcome::Engine;
    }
    match verdict(kind, secure(&origin), book.get(&origin, kind)) {
        Verdict::Allow => {
            allowed(label, kind);
            Outcome::Allow
        }
        Verdict::Deny => Outcome::Deny,
        Verdict::Ask => {
            let Some(w) = pending.add(label, &origin, kind) else {
                return Outcome::Deny;
            };
            util::emit_ui(
                app,
                "permission://request",
                json!({ "id": w.id, "label": w.label, "origin": w.origin, "kind": kind.name() }),
            );
            Outcome::Wait(w.id)
        }
    }
}

/// A waiting request ends without the person having answered: it is denied for this time only,
/// and the interface is told to stop asking.
fn abandon(app: &AppHandle, waiting: Vec<Waiting>) {
    for w in waiting {
        platform::finish(app, w.id, false);
        util::emit_ui(app, "permission://closed", json!({ "id": w.id }));
    }
}

/// The page left, or was closed or unloaded: its waiting requests are over.
pub fn withdraw(app: &AppHandle, label: &str) {
    if let Some(pending) = app.try_state::<Pending>() {
        let gone = pending.take_label(label);
        if !gone.is_empty() {
            abandon(app, gone);
        }
    }
}

/// Denies everything waiting. Part of the lock.
pub fn deny_all(app: &AppHandle) {
    if let Some(pending) = app.try_state::<Pending>() {
        abandon(app, pending.take_all());
    }
}

/// Hooks the lock. Call once in `setup`, after `Pending` and `Security` are managed.
pub fn install(app: &AppHandle) {
    if let Some(sec) = app.try_state::<security::Security>() {
        let a = app.clone();
        sec.on_lock(move |_| deny_all(&a));
    }
}

/// Starts listening for permission requests on a page view.
pub fn attach(app: &AppHandle, wv: &Webview) {
    platform::attach(app, wv);
}

// ---- commands (the interface only) -----------------------------------------------------------

#[tauri::command]
pub async fn permission_respond(
    app: AppHandle,
    store: tauri::State<'_, Store>,
    pending: tauri::State<'_, Pending>,
    id: u64,
    decision: String,
    remember: Option<bool>,
) -> Result<(), String> {
    let decision = Decision::from_name(&decision).ok_or("The answer must be allow or deny.")?;
    let w = pending.take(id).ok_or("That question is no longer open.")?;
    if decision == Decision::Allow {
        allowed(&w.label, w.kind);
    }
    // The person's answer is followed even if it cannot be remembered.
    platform::finish(&app, w.id, decision == Decision::Allow);
    if remember.unwrap_or(false) {
        change_book(&store, |b| b.set(&w.origin, w.kind, Some(decision)))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn site_settings_get(store: tauri::State<'_, Store>) -> Result<Vec<Entry>, String> {
    Ok(read_book(&store)?.list())
}

/// `decision`: `"allow"`, `"deny"`, or `"ask"` (forget the choice).
#[tauri::command]
pub async fn site_settings_set(
    store: tauri::State<'_, Store>,
    origin: String,
    kind: String,
    decision: String,
) -> Result<(), String> {
    let kind = Kind::from_name(&kind).ok_or("That is not a permission.")?;
    let decision = match decision.as_str() {
        "ask" => None,
        other => Some(Decision::from_name(other).ok_or("The choice must be allow, deny or ask.")?),
    };
    change_book(&store, |b| b.set(&origin, kind, decision))
}

/// One site, or every site when `origin` is absent.
#[tauri::command]
pub async fn site_settings_reset(
    store: tauri::State<'_, Store>,
    origin: Option<String>,
) -> Result<(), String> {
    change_book(&store, |b| {
        b.reset(origin.as_deref());
        Ok(())
    })
}

// ---- the engine ------------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    #![allow(unsafe_code)]
    use super::{requested, Kind, Outcome};
    use std::{cell::RefCell, collections::HashMap};
    use tauri::{AppHandle, Webview};
    use webview2_com::{
        take_pwstr,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Deferral, ICoreWebView2PermissionRequestedEventArgs,
            ICoreWebView2PermissionRequestedEventArgs3, COREWEBVIEW2_PERMISSION_KIND,
            COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
            COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
            COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
            COREWEBVIEW2_PERMISSION_STATE_DENY,
        },
        PermissionRequestedEventHandler,
    };
    use windows_core::Interface;

    thread_local! {
        /// The held requests. The engine's objects belong to the thread of the view, so they stay
        /// there and are finished there (`finish` hops to that thread).
        static HELD: RefCell<HashMap<u64, (ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral)>> =
            RefCell::new(HashMap::new());
    }

    fn kind_of(raw: COREWEBVIEW2_PERMISSION_KIND) -> Kind {
        match raw {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => Kind::Camera,
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => Kind::Microphone,
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => Kind::Geolocation,
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Kind::Notifications,
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => Kind::Clipboard,
            COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => Kind::Autoplay,
            COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS
            | COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => Kind::Engine,
            _ => Kind::Other,
        }
    }

    pub fn attach(app: &AppHandle, wv: &Webview) {
        let (app, label) = (app.clone(), wv.label().to_string());
        let _ = wv.with_webview(move |platform| {
            let handler = PermissionRequestedEventHandler::create(Box::new(move |core, args| {
                let (Some(core), Some(args)) = (core, args) else {
                    return Ok(());
                };
                let mut raw = COREWEBVIEW2_PERMISSION_KIND::default();
                let mut uri = windows_core::PWSTR::null();
                // SAFETY: both are valid places for the engine to write to.
                unsafe {
                    args.PermissionKind(&mut raw)?;
                    core.Source(&mut uri)?; // the page itself, not the frame that asks
                }
                let uri = take_pwstr(uri);
                // Our own list is the only memory: the engine must not keep its own copy of an answer,
                // or a later change in the settings would have no effect until the app restarts.
                if let Ok(more) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                    // SAFETY: a plain setter on an object we hold.
                    let _ = unsafe { more.SetSavesInProfile(false) };
                }
                match requested(&app, &label, &uri, kind_of(raw)) {
                    Outcome::Engine => {}
                    Outcome::Allow => unsafe {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?
                    },
                    Outcome::Deny => unsafe { args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)? },
                    Outcome::Wait(id) => {
                        // SAFETY: the deferral keeps the engine waiting until `finish` completes it.
                        let deferral = unsafe { args.GetDeferral()? };
                        HELD.with(|held| held.borrow_mut().insert(id, (args.clone(), deferral)));
                    }
                }
                Ok(())
            }));
            // SAFETY: `with_webview` runs this on the thread that owns the controller, and the
            // engine keeps its own reference to the handler.
            unsafe {
                if let Ok(core) = platform.controller().CoreWebView2() {
                    let mut token = 0;
                    let _ = core.add_PermissionRequested(&handler, &mut token);
                }
            }
        });
    }

    /// Gives the engine its answer and lets the page go on.
    pub fn finish(app: &AppHandle, id: u64, allow: bool) {
        let _ = app.run_on_main_thread(move || {
            let held = HELD.with(|held| held.borrow_mut().remove(&id));
            if let Some((args, deferral)) = held {
                let state = if allow {
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW
                } else {
                    COREWEBVIEW2_PERMISSION_STATE_DENY
                };
                // SAFETY: the objects were made on this thread and are used once.
                unsafe {
                    let _ = args.SetState(state);
                    let _ = deferral.Complete();
                }
            }
        });
    }
}

#[cfg(not(windows))]
mod platform {
    use tauri::{AppHandle, Webview};
    pub fn attach(_: &AppHandle, _: &Webview) {}
    pub fn finish(_: &AppHandle, _: u64, _: bool) {}
}

#[cfg(test)]
#[path = "permissions_tests.rs"]
mod permissions_tests;
