//! Site data: what Settings lists and clears, and moving what older builds saved into the engine.
//!
//! The engine keeps its own storage on disk (see `vault.rs`), so nothing is copied out of pages
//! any more.
//!
//! * **List:** the sites that have cookies, per engine profile.
//! * **Clear:** one site (cookies and storage), a time range, or everything.
//! * **Upgrade:** older builds saved localStorage and IndexedDB into `sitedata.bin`. After the
//!   next unlock a hidden page in the right profile, which can reach no network, writes back what
//!   is missing. It never overwrites. The file is then renamed out of the way.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    webview::WebviewBuilder, AppHandle, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl,
};
use threadix_security::{sealed::TypedFile, vault::StoredCookie};
use threadix_storage::settings::SHARED_KEY;
use url::Url;

use crate::{
    persist::{guard, KeySource, Persisted, Status},
    security::Security,
    store::Store,
    util::{is_content_label, now_ms},
    vault::{self, Vault},
    workspace::{self, WorkspaceState},
};

const AAD: &[u8] = b"threadix/sitedata/v1";

/// Writes back what is missing. Returns "ok" only when everything is in place.
const RESTORE_JS: &str = r#"async (origin, data) => {
  if (location.origin !== origin || document.readyState === 'loading') return 'wait';
  for (const [k, v] of data.local) if (localStorage.getItem(k) === null) localStorage.setItem(k, v);
  const bytes = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  const dec = (v) => {
    if (!Array.isArray(v)) return v;
    const [t, a, b] = v;
    if (t === 'u') return undefined;
    if (t === 'n') return Number(a);
    if (t === 'b') return BigInt(a);
    if (t === 'a') return a.map(dec);
    if (t === 'o') return Object.fromEntries(a.map(([k, x]) => [k, dec(x)]));
    if (t === 'd') return new Date(a === null ? NaN : a);
    if (t === 'm') return new Map(a.map(([k, x]) => [dec(k), dec(x)]));
    if (t === 's') return new Set(a.map(dec));
    if (t === 'ab') return bytes(a).buffer;
    if (t === 'ta') return new globalThis[a](bytes(b).buffer);
    throw new Error('unknown tag');
  };
  const have = new Set((await indexedDB.databases()).map((d) => d.name));
  for (const d of data.dbs) {
    if (have.has(d.name)) continue;
    const db = await new Promise((ok, no) => {
      const r = indexedDB.open(d.name, d.version);
      r.onupgradeneeded = () => {
        for (const s of d.stores) {
          const store = r.result.createObjectStore(s.name, { keyPath: s.keyPath, autoIncrement: s.auto });
          for (const [n, path, unique, multiEntry] of s.indexes) store.createIndex(n, path, { unique, multiEntry });
          for (const [k, v] of s.rows) {
            if (s.keyPath === null) store.put(dec(v), dec(k));
            else store.put(dec(v));
          }
        }
      };
      r.onsuccess = () => ok(r.result);
      r.onerror = () => no(r.error);
    });
    db.close();
  }
  return 'ok';
}"#;

// ---- what older builds saved -----------------------------------------------------------------

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Entry {
    jar: String,
    origin: String,
    local: Vec<(String, String)>,
    dbs: Vec<Value>,
    skipped: Vec<String>,
    /// When the storage or the site's cookies last changed (ms).
    updated: i64,
    cookie_fp: u64,
}

impl Entry {
    fn has_data(&self) -> bool {
        !self.local.is_empty() || !self.dbs.is_empty()
    }
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct SiteDoc {
    entries: Vec<Entry>,
}

impl SiteDoc {
    /// What there is to put back, most recently used first.
    fn restorable(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = self
            .entries
            .iter()
            .filter(|e| e.has_data())
            .cloned()
            .collect();
        out.sort_by_key(|e| std::cmp::Reverse(e.updated));
        out
    }
}

// ---- small rules -----------------------------------------------------------------------------

pub fn cutoff(range: &str, now: i64) -> Result<i64, String> {
    const HOUR: i64 = 3_600_000;
    Ok(match range {
        "hour" => now - HOUR,
        "day" => now - 24 * HOUR,
        "week" => now - 7 * 24 * HOUR,
        "all" => i64::MIN,
        _ => return Err("unknown time range".into()),
    })
}

/// `https://host[:port]`, the form `location.origin` has. Web addresses only.
pub fn origin_of(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

/// Would a cookie of `domain` be sent to `host`?
fn cookie_matches(domain: Option<&str>, host: &str) -> bool {
    domain.is_some_and(|d| {
        let d = d.trim_start_matches('.').to_ascii_lowercase();
        !d.is_empty() && (host == d || host.ends_with(&format!(".{d}")))
    })
}

fn host_of(origin: &str) -> String {
    Url::parse(origin)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default()
}

/// The string a DevTools `Runtime.evaluate` reply carries, unless the script threw.
fn evaluated(reply: &str) -> Option<String> {
    let v: Value = serde_json::from_str(reply).ok()?;
    if v.get("exceptionDetails").is_some() {
        return None;
    }
    v["result"]["value"].as_str().map(str::to_string)
}

// ---- state -----------------------------------------------------------------------------------

pub struct SiteData {
    doc: Persisted<SiteDoc>,
    dir: PathBuf,
    /// Counts locks, so a move that is under way stops.
    locks: AtomicU64,
    moving: Mutex<()>,
}

impl SiteData {
    pub fn new(dir: &Path, keys: Arc<dyn KeySource>, status: Option<Status>) -> Self {
        let file = TypedFile::new(
            dir.join("sitedata.bin"),
            dir.join("sitedata.bak"),
            AAD,
            "site data",
        );
        Self {
            doc: Persisted::new(file, "site data", keys).with_status(status),
            dir: dir.to_path_buf(),
            locks: AtomicU64::new(0),
            moving: Mutex::default(),
        }
    }

    /// Forgets the old copy. With `keep`, it stays on disk under another name.
    fn retire(&self, keep: bool) {
        let copy = self.dir.join("sitedata.before-upgrade.bin");
        if keep && !copy.exists() {
            let _ = std::fs::copy(self.dir.join("sitedata.bin"), &copy);
        }
        self.doc.delete_files();
        if !keep {
            let _ = std::fs::remove_file(copy);
        }
    }
}

// ---- pages -----------------------------------------------------------------------------------

fn primer_label(jar: &str) -> String {
    if jar == SHARED_KEY {
        "sitedata-shared".into()
    } else {
        format!("sitedata-iso-{jar}")
    }
}

fn session_exists(app: &AppHandle, jar: &str) -> bool {
    jar == SHARED_KEY
        || app
            .try_state::<WorkspaceState>()
            .is_some_and(|w| w.has_session(jar).unwrap_or(false))
}

/// A hidden page of the app's own in a jar's engine profile. It can reach no network. Those of
/// isolated sessions stay open, so that the wipe at the lock covers their profile too.
fn primer(app: &AppHandle, jar: &str) -> Option<Webview> {
    let label = primer_label(jar);
    if let Some(wv) = app.get_webview(&label) {
        return Some(wv);
    }
    if !session_exists(app, jar) {
        return None; // never bring back the profile of a removed session
    }
    let window = app.get_window("main")?;
    let blank = Url::parse("about:blank").ok()?;
    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(blank))
        .focused(false)
        .additional_browser_args(crate::util::BROWSER_ARGS);
    builder = crate::extensions::apply(builder);
    if let Some(dir) = vault::work_dir() {
        builder = builder.data_directory(dir.to_path_buf());
    }
    if jar != SHARED_KEY {
        workspace::isolation_available().ok()?;
        builder = builder.profile_identifier(workspace::profile_bytes(jar)?);
    }
    let wv = window
        .add_child(
            builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(1.0, 1.0),
        )
        .ok()?;
    let _ = wv.hide();
    if !engine::block_network(&wv) {
        let _ = wv.close();
        return None; // fail closed: it is never sent anywhere
    }
    Some(wv)
}

/// Content pages as `(jar, page)`.
fn pages(app: &AppHandle) -> Vec<(String, Webview)> {
    app.webviews()
        .into_iter()
        .filter(|(label, _)| is_content_label(label))
        .filter_map(|(label, wv)| Some((vault::jar_for_label(&label)?, wv)))
        .collect()
}

/// A page that can act on a jar's live data without making a new one. The app's own pages come
/// first: a tab may be suspended.
fn existing_host(app: &AppHandle, jar: &str) -> Option<Webview> {
    let own = if jar == SHARED_KEY {
        app.get_webview("ui") // same engine profile as the shared tabs
    } else {
        app.get_webview(&primer_label(jar))
    };
    own.or_else(|| {
        pages(app)
            .into_iter()
            .find(|(j, _)| j == jar)
            .map(|(_, wv)| wv)
    })
}

/// Sends the jar's helper page to the site, waits for it, then runs the restore script once.
fn prime(app: &AppHandle, entry: &Entry, stop: &dyn Fn() -> bool) -> bool {
    let Some(wv) = primer(app, &entry.jar) else {
        return false;
    };
    let Ok(url) = Url::parse(&format!("{}/", entry.origin)) else {
        return false;
    };
    if wv.navigate(url).is_err() {
        return false;
    }
    let ready = format!(
        "String(location.origin === {} && document.readyState !== 'loading')",
        json!(entry.origin)
    );
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        if stop() || Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(30));
        let reply = engine::evaluate(&wv, ready.clone()).recv_timeout(Duration::from_secs(1));
        if reply.ok().and_then(|r| evaluated(&r)).as_deref() == Some("true") {
            break;
        }
    }
    let call = format!(
        "({RESTORE_JS})({}, {})",
        json!(entry.origin),
        json!({ "local": entry.local, "dbs": entry.dbs })
    );
    let reply = engine::evaluate(&wv, call).recv_timeout(Duration::from_secs(5));
    reply.ok().and_then(|r| evaluated(&r)).as_deref() == Some("ok")
}

// ---- upgrade ---------------------------------------------------------------------------------

fn move_old(app: &AppHandle, entries: Vec<Entry>, locks: u64) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    let _moving = guard(&st.moving);
    let stop = || st.locks.load(Ordering::SeqCst) != locks;
    // The unlock can come before the window exists (no password set).
    let end = Instant::now() + Duration::from_secs(30);
    while app.get_window("main").is_none() {
        if stop() || Instant::now() >= end {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut left = entries;
    for _ in 0..2 {
        left.retain(|entry| stop() || !prime(app, entry, &stop));
    }
    for (label, wv) in app.webviews() {
        if label.starts_with("sitedata-") {
            let _ = wv.close();
        }
    }
    // Stopped by a lock: the next unlock tries again.
    if !stop() {
        st.retire(true);
    }
}

fn on_unlock(app: &AppHandle) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    let locks = st.locks.load(Ordering::SeqCst);
    let entries = st.doc.read(SiteDoc::restorable).unwrap_or_default();
    if !entries.is_empty() {
        let app = app.clone();
        std::thread::spawn(move || move_old(&app, entries, locks));
    }
}

fn on_lock(app: &AppHandle) {
    if let Some(st) = app.try_state::<SiteData>() {
        st.locks.fetch_add(1, Ordering::SeqCst);
        st.doc.flush_and_forget();
    }
}

/// What the storage layer wants the person told about this file (see `vault::take_notes`).
pub fn take_notes(app: &AppHandle) -> Vec<String> {
    app.try_state::<SiteData>()
        .map(|s| s.doc.take_notes())
        .unwrap_or_default()
}

/// Hooks lock and unlock. Call once in `setup`, after `Store` and `Security` are managed.
pub fn install(app: &AppHandle) {
    let Some(store) = app.try_state::<Store>() else {
        return;
    };
    app.manage(SiteData::new(&store.dir, store.keys(), store.status()));
    if let Some(sec) = app.try_state::<Security>() {
        let a = app.clone();
        sec.on_lock(move |_| on_lock(&a));
        let a = app.clone();
        sec.on_unlock(move || on_unlock(&a));
    }
}

// ---- commands (CONTRACT.md, Site data) -------------------------------------------------------

#[derive(Serialize)]
pub struct Site {
    origin: String,
    /// `@shared`, or an isolated session's id.
    jar: String,
    cookies: usize,
}

/// One page for every engine profile, making a hidden one for a session with no page open.
fn hosts(app: &AppHandle) -> Vec<(String, Webview)> {
    let sessions = app
        .try_state::<WorkspaceState>()
        .map(|w| w.session_ids())
        .unwrap_or_default();
    std::iter::once(SHARED_KEY.to_string())
        .chain(sessions)
        .filter_map(|jar| {
            let wv = existing_host(app, &jar).or_else(|| primer(app, &jar))?;
            Some((jar, wv))
        })
        .collect()
}

fn list(app: &AppHandle) -> Result<Vec<Site>, String> {
    let mut found: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (jar, wv) in hosts(app) {
        for c in wv.cookies().unwrap_or_default() {
            if let Some(domain) = c.domain() {
                let host = domain.trim_start_matches('.').to_ascii_lowercase();
                *found.entry((host, jar.clone())).or_default() += 1;
            }
        }
    }
    Ok(found
        .into_iter()
        .map(|((host, jar), cookies)| Site {
            origin: format!("https://{host}"),
            jar,
            cookies,
        })
        .collect())
}

/// Removes one site's cookies and storage from one profile. False if some may remain.
fn clear_site(app: &AppHandle, jar: &str, origin: &str) -> bool {
    let host = host_of(origin);
    // Also from what has not been moved yet, so it cannot come back.
    if let Some(v) = app.try_state::<Vault>() {
        if let Some(mut saved) = v.jar(jar) {
            saved.retain(|c: &StoredCookie| !cookie_matches(c.domain.as_deref(), &host));
            v.drop_jar(jar);
            v.set_jar(jar, saved);
            let _ = v.save();
        }
    }
    let Some(wv) = existing_host(app, jar).or_else(|| primer(app, jar)) else {
        return !session_exists(app, jar);
    };
    for c in wv.cookies().unwrap_or_default() {
        if cookie_matches(c.domain(), &host) {
            let _ = wv.delete_cookie(c);
        }
    }
    same_site(origin)
        .iter()
        .filter(|o| !engine::clear_origin(&wv, o))
        .count()
        == 0
}

/// The addresses a listed site keeps storage under. The list is made from cookies, which say neither
/// http or https nor whether the page was on `www.`.
fn same_site(origin: &str) -> Vec<String> {
    let Ok(url) = Url::parse(origin) else {
        return Vec::new();
    };
    let (host, port) = (
        host_of(origin),
        url.port().map(|p| format!(":{p}")).unwrap_or_default(),
    );
    let bare = host.trim_start_matches("www.");
    let mut out = vec![origin.to_string()];
    for o in ["https", "http"].iter().flat_map(|s| {
        [
            format!("{s}://{bare}{port}"),
            format!("{s}://www.{bare}{port}"),
        ]
    }) {
        if !out.contains(&o) {
            out.push(o);
        }
    }
    out
}

fn clear(app: &AppHandle, origin: Option<String>, range: &str) -> Result<(), String> {
    let now = now_ms();
    let since = cutoff(range, now)?;
    let complete = if let Some(origin) = origin {
        let origin = origin_of(&origin).ok_or("not a web address")?;
        hosts(app)
            .iter()
            .filter(|(_, wv)| {
                let host = host_of(&origin);
                wv.cookies()
                    .unwrap_or_default()
                    .iter()
                    .any(|c| cookie_matches(c.domain(), &host))
            })
            .fold(true, |ok, (jar, _)| clear_site(app, jar, &origin) && ok)
    } else {
        // What an older version saved has no dates of use, so only "everything" includes it.
        if range == "all" {
            if let Some(st) = app.try_state::<SiteData>() {
                st.retire(false);
            }
            if let Some(v) = app.try_state::<Vault>() {
                v.delete_files();
            }
        }
        hosts(app).iter().fold(true, |ok, (_, wv)| {
            let done = if range == "all" {
                wv.clear_all_browsing_data().is_ok()
            } else {
                engine::clear_range(wv, since as f64 / 1000.0, now as f64 / 1000.0)
            };
            done && ok
        })
    };
    if complete {
        Ok(())
    } else {
        Err("Some data could not be cleared. Close the site's tabs and try again.".into())
    }
}

#[tauri::command]
pub async fn site_data_list(app: AppHandle) -> Result<Vec<Site>, String> {
    tauri::async_runtime::spawn_blocking(move || list(&app))
        .await
        .map_err(|_| "internal error".to_string())?
}

#[tauri::command]
pub async fn site_data_clear(
    app: AppHandle,
    origin: Option<String>,
    range: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || clear(&app, origin, &range))
        .await
        .map_err(|_| "internal error".to_string())?
}

// ---- the engine ------------------------------------------------------------------------------

// WINDOWS-ONLY: DevTools calls and request interception.
#[cfg(windows)]
mod engine {
    #![allow(unsafe_code)]
    use serde_json::json;
    use std::{sync::mpsc, time::Duration};
    use tauri::Webview;
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, ClearBrowsingDataCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Profile2, ICoreWebView2_13, ICoreWebView2_2, ICoreWebView2_3,
            COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        },
        WebResourceRequestedEventHandler,
    };
    use windows::core::{Interface, BOOL, HSTRING};

    /// The reply to a DevTools call. A suspended page is left asleep and gives none.
    fn devtools(wv: &Webview, method: &'static str, params: String) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::channel();
        let _ = wv.with_webview(move |platform| unsafe {
            let Ok(core) = platform.controller().CoreWebView2() else {
                return;
            };
            if let Ok(three) = core.cast::<ICoreWebView2_3>() {
                let mut asleep = BOOL::default();
                if three.IsSuspended(&mut asleep).is_ok() && asleep.as_bool() {
                    return;
                }
            }
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |result, reply| {
                    if result.is_ok() {
                        let _ = tx.send(reply);
                    }
                    Ok(())
                },
            ));
            let _ = core.CallDevToolsProtocolMethod(
                &HSTRING::from(method),
                &HSTRING::from(params),
                &done,
            );
        });
        rx
    }

    pub fn evaluate(wv: &Webview, expression: String) -> mpsc::Receiver<String> {
        let params =
            json!({ "expression": expression, "awaitPromise": true, "returnByValue": true });
        devtools(wv, "Runtime.evaluate", params.to_string())
    }

    pub fn clear_origin(wv: &Webview, origin: &str) -> bool {
        let params = json!({ "origin": origin, "storageTypes": "all" });
        devtools(wv, "Storage.clearDataForOrigin", params.to_string())
            .recv_timeout(Duration::from_secs(3))
            .is_ok()
    }

    /// Clears what the page's whole profile stored between two times (seconds since 1970).
    pub fn clear_range(wv: &Webview, from: f64, to: f64) -> bool {
        let (tx, rx) = mpsc::channel();
        let _ = wv.with_webview(move |platform| {
            let start = || -> windows::core::Result<()> {
                unsafe {
                    let core = platform.controller().CoreWebView2()?;
                    let profile = core.cast::<ICoreWebView2_13>()?.Profile()?;
                    let done = ClearBrowsingDataCompletedHandler::create(Box::new(move |status| {
                        let _ = tx.send(status.is_ok());
                        Ok(())
                    }));
                    profile
                        .cast::<ICoreWebView2Profile2>()?
                        .ClearBrowsingDataInTimeRange(
                            COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE
                                | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
                            from,
                            to,
                            &done,
                        )
                }
            };
            let _ = start();
        });
        rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false)
    }

    /// From now on every request of this page is answered here with an empty document.
    pub fn block_network(wv: &Webview) -> bool {
        let (tx, rx) = mpsc::channel();
        let _ = wv.with_webview(move |platform| {
            let install = || -> windows::core::Result<()> {
                unsafe {
                    let core = platform.controller().CoreWebView2()?;
                    let environment = core.cast::<ICoreWebView2_2>()?.Environment()?;
                    core.AddWebResourceRequestedFilter(
                        &HSTRING::from("*"),
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    )?;
                    let handler =
                        WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                            if let Some(args) = args {
                                let empty = environment.CreateWebResourceResponse(
                                    None,
                                    200,
                                    &HSTRING::from("OK"),
                                    &HSTRING::from("Content-Type: text/html"),
                                )?;
                                args.SetResponse(&empty)?;
                            }
                            Ok(())
                        }));
                    let mut token = 0;
                    core.add_WebResourceRequested(&handler, &mut token)
                }
            };
            let _ = tx.send(install().is_ok());
        });
        if !rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false) {
            return false;
        }
        // A site's service worker could answer the page itself, past the interception.
        let _ = devtools(wv, "Network.enable", "{}".into());
        devtools(
            wv,
            "Network.setBypassServiceWorker",
            json!({ "bypass": true }).to_string(),
        )
        .recv_timeout(Duration::from_secs(3))
        .is_ok()
    }
}

#[cfg(not(windows))]
mod engine {
    use std::sync::mpsc;
    use tauri::Webview;

    pub fn evaluate(_: &Webview, _: String) -> mpsc::Receiver<String> {
        mpsc::channel().1
    }
    pub fn clear_origin(_: &Webview, _: &str) -> bool {
        false
    }
    pub fn clear_range(_: &Webview, _: f64, _: f64) -> bool {
        false
    }
    pub fn block_network(_: &Webview) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_site_is_cleared_under_each_of_its_addresses() {
        assert_eq!(
            same_site("http://a.com"),
            [
                "http://a.com",
                "https://a.com",
                "https://www.a.com",
                "http://www.a.com"
            ]
        );
        assert!(same_site("http://127.0.0.1:8080").contains(&"https://127.0.0.1:8080".into()));
        assert!(same_site("nonsense").is_empty());
    }

    #[test]
    fn ranges_origins_and_cookie_domains() {
        assert_eq!(cutoff("hour", 3_600_001), Ok(1));
        assert!(cutoff("year", 0).is_err());
        assert_eq!(
            origin_of("https://A.com:443/x?y").as_deref(),
            Some("https://a.com")
        );
        assert!(origin_of("file:///c:/x").is_none());
        assert!(cookie_matches(Some(".a.com"), "login.a.com"));
        assert!(!cookie_matches(Some("a.com"), "evila.com"));
        assert!(!cookie_matches(None, "a.com"));
    }

    #[test]
    fn a_script_error_is_not_an_answer() {
        assert_eq!(
            evaluated(r#"{"result":{"value":"ok"}}"#).as_deref(),
            Some("ok")
        );
        assert!(evaluated(r#"{"result":{"value":"ok"},"exceptionDetails":{}}"#).is_none());
    }
}
