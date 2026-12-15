//! Site data (T10): localStorage and IndexedDB kept across a lock, listed and cleared.
//!
//! WebView2 has no call that exports storage, lists the sites that have some, or clears one site in
//! a time range. So:
//!
//! * **Save:** while unlocked, each live page is asked for *its own* storage (DevTools
//!   `Runtime.evaluate`, started by the app; the page gets no new command). Every 10 s for
//!   localStorage, every 60 s and at the lock for IndexedDB too. Sealed into `sitedata.bin`.
//! * **Restore:** after an unlock a hidden page in the right engine profile is sent to each saved
//!   origin. Every request it makes is answered by the app with an empty page, so nothing reaches
//!   the network. A script then writes back what is missing; it never overwrites.
//! * **Clear:** removes the snapshot, the saved cookies and the live data of the chosen origins.
//!
//! An origin that has not been restored yet is never captured, so an empty engine cannot replace a
//! good snapshot. Cache is never saved. Nothing here may run on the main thread.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    webview::WebviewBuilder, AppHandle, LogicalPosition, LogicalSize, Manager, RunEvent, Webview,
    WebviewUrl,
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
const MAX_ENTRY_BYTES: usize = 8 << 20;
const MAX_TOTAL_BYTES: usize = 64 << 20;
const MAX_ENTRIES: usize = 500;
/// How long an unlock waits for the storage to be put back; the rest carries on behind it.
const UNLOCK_WAIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_secs(10);

/// Returns `{local, dbs, skipped}` as a string, or null if the page is not at `origin`. A database
/// that holds anything that cannot be copied exactly (files, blobs, crypto keys) is left out whole.
const CAPTURE_JS: &str = r#"async (origin, withDbs) => {
  if (location.origin !== origin) return null;
  const local = [];
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      local.push([k, localStorage.getItem(k)]);
    }
  } catch (e) { return null; }
  const out = { local, dbs: null, skipped: [] };
  if (!withDbs) return JSON.stringify(out);
  const wait = (r) => new Promise((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
  const b64 = (u) => {
    let s = '';
    for (let i = 0; i < u.length; i += 32768) s += String.fromCharCode(...u.subarray(i, i + 32768));
    return btoa(s);
  };
  const encoder = () => {
    const seen = new Set();
    const enc = (v) => {
      const t = typeof v;
      if (v === null || t === 'string' || t === 'boolean') return v;
      if (t === 'number') return Object.is(v, -0) ? ['n', '-0'] : Number.isFinite(v) ? v : ['n', String(v)];
      if (t === 'undefined') return ['u'];
      if (t === 'bigint') return ['b', String(v)];
      if (t !== 'object' || seen.has(v)) throw new Error('unsupported');
      seen.add(v);
      const kind = Object.prototype.toString.call(v).slice(8, -1);
      if (kind === 'Array') {
        if (Object.keys(v).length !== v.length) throw new Error('unsupported');
        return ['a', Array.from(v, enc)];
      }
      if (kind === 'Object') return ['o', Object.keys(v).map((k) => [k, enc(v[k])])];
      if (kind === 'Date') return ['d', v.getTime()];
      if (kind === 'Map') return ['m', Array.from(v, ([k, x]) => [enc(k), enc(x)])];
      if (kind === 'Set') return ['s', Array.from(v, enc)];
      if (kind === 'ArrayBuffer') return ['ab', b64(new Uint8Array(v))];
      if (ArrayBuffer.isView(v)) return ['ta', kind, b64(new Uint8Array(v.buffer, v.byteOffset, v.byteLength))];
      throw new Error('unsupported');
    };
    return enc;
  };
  out.dbs = [];
  let total = 0;
  for (const { name } of await indexedDB.databases()) {
    let db;
    try {
      db = await wait(indexedDB.open(name));
      db.onversionchange = () => db.close();
      const names = Array.from(db.objectStoreNames);
      const stores = [];
      if (names.length) {
        const tx = db.transaction(names, 'readonly');
        const jobs = names.map((n) => {
          const s = tx.objectStore(n);
          const indexes = Array.from(s.indexNames, (i) => {
            const x = s.index(i);
            return [x.name, x.keyPath, x.unique, x.multiEntry];
          });
          return { meta: { name: n, keyPath: s.keyPath, auto: s.autoIncrement, indexes },
            all: Promise.all([wait(s.getAllKeys()), wait(s.getAll())]) };
        });
        for (const job of jobs) {
          const [keys, values] = await job.all;
          stores.push({ ...job.meta, rows: keys.map((k, i) => [encoder()(k), encoder()(values[i])]) });
        }
      }
      const saved = { name, version: db.version, stores };
      total += JSON.stringify(saved).length;
      if (total > 4 * 1024 * 1024) throw new Error('too large');
      out.dbs.push(saved);
    } catch (e) {
      out.skipped.push(name);
    } finally {
      if (db) db.close();
    }
  }
  return JSON.stringify(out);
}"#;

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

// ---- the document ----------------------------------------------------------------------------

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
    fn bytes(&self) -> usize {
        let local: usize = self.local.iter().map(|(k, v)| k.len() + v.len()).sum();
        local + self.dbs.iter().map(|d| d.to_string().len()).sum::<usize>()
    }
    fn has_data(&self) -> bool {
        !self.local.is_empty() || !self.dbs.is_empty()
    }
}

/// What a page answered. `dbs` is `None` when the databases were not asked for.
#[derive(Deserialize, Default)]
pub struct Captured {
    local: Vec<(String, String)>,
    dbs: Option<Vec<Value>>,
    #[serde(default)]
    skipped: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct SiteDoc {
    entries: Vec<Entry>,
}

impl SiteDoc {
    fn record(&mut self, jar: &str, origin: &str, cap: Captured, cookie_fp: u64, now: i64) {
        let at = self
            .entries
            .iter()
            .position(|e| e.jar == jar && e.origin == origin);
        let old = at.map(|i| self.entries[i].clone()).unwrap_or_default();
        let mut local = cap.local;
        local.sort();
        let asked = cap.dbs.is_some();
        let mut new = Entry {
            jar: jar.into(),
            origin: origin.into(),
            local,
            dbs: cap.dbs.unwrap_or_else(|| old.dbs.clone()),
            skipped: if asked {
                cap.skipped
            } else {
                old.skipped.clone()
            },
            updated: old.updated,
            cookie_fp,
        };
        // Too large to keep: drop it, rather than bring back an older copy later.
        if new.bytes() > MAX_ENTRY_BYTES {
            new.local.clear();
            new.dbs.clear();
            new.skipped = vec!["too large".into()];
        }
        if at.is_some() && new == old {
            return;
        }
        new.updated = now;
        match at {
            Some(i) => self.entries[i] = new,
            None => self.entries.push(new),
        }
        self.trim();
    }

    /// Keeps the most recently changed entries within the limits.
    fn trim(&mut self) {
        let mut total: usize = self.entries.iter().map(Entry::bytes).sum();
        while total > MAX_TOTAL_BYTES || self.entries.len() > MAX_ENTRIES {
            let Some(i) = (0..self.entries.len()).min_by_key(|&i| self.entries[i].updated) else {
                return;
            };
            total -= self.entries.remove(i).bytes();
        }
    }

    /// `(jar, origin)` of everything changed since `since`, of one origin or of all.
    fn matching(&self, origin: Option<&str>, since: i64) -> Vec<(String, String)> {
        self.entries
            .iter()
            .filter(|e| e.updated >= since && origin.is_none_or(|o| e.origin == o))
            .map(|e| (e.jar.clone(), e.origin.clone()))
            .collect()
    }

    fn remove(&mut self, jar: &str, origin: &str) {
        self.entries
            .retain(|e| !(e.jar == jar && e.origin == origin));
    }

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

/// Saves so that neither the file nor its backup still holds what was just removed. (An ordinary
/// save keeps the previous version as the backup.)
fn purge_backup(doc: &Persisted<SiteDoc>) -> Result<(), String> {
    let keep = doc.read(SiteDoc::clone).ok_or("locked")?;
    doc.delete_files();
    doc.edit(|d| *d = keep);
    doc.save()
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

/// Changes when the site's cookies do (FNV-1a, order independent).
fn fingerprint<'a>(cookies: impl Iterator<Item = (&'a str, &'a str)>) -> u64 {
    cookies.fold(0, |all, (name, value)| {
        let one = name
            .bytes()
            .chain([0])
            .chain(value.bytes())
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        all ^ one
    })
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
    /// False from a lock until the next unlock has listed what still has to be put back.
    ready: AtomicBool,
    /// Counts locks, so a restore that is under way stops.
    locks: AtomicU64,
    pending: Mutex<HashSet<(String, String)>>,
    /// Lock order: `restoring`, then `ops`.
    restoring: Mutex<()>,
    ops: Mutex<()>,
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
            ready: AtomicBool::new(false),
            locks: AtomicU64::new(0),
            pending: Mutex::default(),
            restoring: Mutex::default(),
            ops: Mutex::default(),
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
    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(blank)).focused(false);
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

// ---- save and restore ------------------------------------------------------------------------

/// Reads the storage of every live page. Pages that do not answer in time keep their last copy.
fn capture(app: &AppHandle, with_dbs: bool, wait: Duration) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    let _op = guard(&st.ops);
    if !st.ready.load(Ordering::SeqCst) {
        return;
    }
    let mut seen = HashSet::new();
    let mut asked = Vec::new();
    for (jar, wv) in pages(app) {
        let Some(origin) = wv.url().ok().and_then(|u| origin_of(u.as_str())) else {
            continue;
        };
        let key = (jar, origin);
        if guard(&st.pending).contains(&key) || !seen.insert(key.clone()) {
            continue;
        }
        let call = format!("({CAPTURE_JS})({}, {with_dbs})", json!(key.1));
        let reply = engine::evaluate(&wv, call);
        asked.push((key, wv, reply));
    }
    let end = Instant::now() + wait;
    for ((jar, origin), wv, reply) in asked {
        let left = end.saturating_duration_since(Instant::now());
        let Some(cap) = reply
            .recv_timeout(left)
            .ok()
            .and_then(|r| evaluated(&r))
            .and_then(|s| serde_json::from_str::<Captured>(&s).ok())
        else {
            continue;
        };
        let host = host_of(&origin);
        let cookies = wv.cookies().unwrap_or_default();
        let fp = fingerprint(
            cookies
                .iter()
                .filter(|c| cookie_matches(c.domain(), &host))
                .map(|c| (c.name(), c.value())),
        );
        st.doc.edit(|d| d.record(&jar, &origin, cap, fp, now_ms()));
    }
    let _ = st.doc.save();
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

fn restore(app: &AppHandle, entries: Vec<Entry>, locks: u64) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    let _restoring = guard(&st.restoring);
    let stop = || st.locks.load(Ordering::SeqCst) != locks;
    let mut left = entries;
    // A second pass for what did not work the first time. What still fails stays "pending", so
    // its saved copy is not replaced during this unlock.
    for _ in 0..2 {
        left.retain(|entry| {
            if stop() || !prime(app, entry, &stop) {
                return true;
            }
            guard(&st.pending).remove(&(entry.jar.clone(), entry.origin.clone()));
            false
        });
    }
    // Locked while the last one was written: the lock's wipe may have run first.
    if stop() {
        for (label, wv) in app.webviews() {
            if label.starts_with("sitedata-") {
                let _ = wv.clear_all_browsing_data();
            }
        }
    }
    // The shared profile is the interface's own, so its helper page is not needed afterwards.
    if let Some(wv) = app.get_webview(&primer_label(SHARED_KEY)) {
        let _ = wv.close();
    }
}

fn on_unlock(app: &AppHandle) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    let locks = st.locks.load(Ordering::SeqCst);
    let Some(entries) = st.doc.read(SiteDoc::restorable) else {
        return;
    };
    *guard(&st.pending) = entries
        .iter()
        .map(|e| (e.jar.clone(), e.origin.clone()))
        .collect();
    st.ready.store(true, Ordering::SeqCst);
    let (done, wait) = mpsc::channel();
    let app = app.clone();
    std::thread::spawn(move || {
        restore(&app, entries, locks);
        let _ = done.send(());
    });
    // Held briefly so pages are not shown before their storage is back.
    let _ = wait.recv_timeout(UNLOCK_WAIT);
}

fn forgetting(app: &AppHandle) -> bool {
    app.try_state::<Store>()
        .is_some_and(|s| s.forget_logins_on_exit())
}

/// Runs from `Security::lock`, before the vault's hook clears the engine.
fn on_lock(app: &AppHandle) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    st.locks.fetch_add(1, Ordering::SeqCst);
    let _restoring = guard(&st.restoring);
    let forget = vault::exiting() && forgetting(app);
    if !forget {
        capture(app, true, Duration::from_secs(3));
    }
    let _op = guard(&st.ops);
    st.ready.store(false, Ordering::SeqCst);
    if forget {
        st.doc.delete_files();
        st.doc.flush_and_forget();
    } else if st.doc.flush_and_forget() {
        crate::diag::lost_on_lock();
    }
}

/// "Forget saved logins on exit" when the app is quit while already locked.
pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if matches!(event, RunEvent::ExitRequested { .. }) && forgetting(app) {
        if let Some(st) = app.try_state::<SiteData>() {
            st.ready.store(false, Ordering::SeqCst);
            st.doc.delete_files();
        }
    }
}

fn tick(app: &AppHandle, with_dbs: bool) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    capture(app, with_dbs, Duration::from_secs(5));
    let _restoring = guard(&st.restoring); // so both never create the same helper page
    let _op = guard(&st.ops);
    if !st.ready.load(Ordering::SeqCst) {
        return;
    }
    let Some(mut jars) = st.doc.read(|d| {
        d.entries
            .iter()
            .map(|e| e.jar.clone())
            .collect::<BTreeSet<_>>()
    }) else {
        return;
    };
    jars.extend(pages(app).into_iter().map(|(jar, _)| jar));
    for jar in jars.iter().filter(|j| j.as_str() != SHARED_KEY) {
        let Some(exists) = app
            .try_state::<WorkspaceState>()
            .and_then(|w| w.has_session(jar).ok())
        else {
            continue;
        };
        if exists {
            // Keeps the profile "in use", so the lock wipes it even if its page is unloaded.
            primer(app, jar);
        } else {
            if let Some(wv) = app.get_webview(&primer_label(jar)) {
                let _ = wv.close();
            }
            st.doc.edit(|d| d.entries.retain(|e| &e.jar != jar));
        }
    }
    let _ = st.doc.save();
}

/// A save of the site data failed and its changes are still waiting (the idle lock waits for it,
/// like for the other documents; see `vault::saves_failing`).
pub fn saves_failing(app: &AppHandle) -> bool {
    app.try_state::<SiteData>().is_some_and(|s| s.doc.failing())
}

/// Writes what an earlier failed save left behind. Skipped while a clear or a restore is in
/// progress (they save for themselves) so this never holds up the caller.
pub fn retry_save(app: &AppHandle) {
    let Some(st) = app.try_state::<SiteData>() else {
        return;
    };
    let idle = st.ops.try_lock();
    if idle.is_ok() && st.ready.load(Ordering::SeqCst) {
        let _ = st.doc.save();
    }
}

/// What the storage layer wants the person told about this file (see `vault::take_notes`).
pub fn take_notes(app: &AppHandle) -> Vec<String> {
    app.try_state::<SiteData>()
        .map(|s| s.doc.take_notes())
        .unwrap_or_default()
}

/// Hooks lock and unlock. Call once in `setup`, after `Store` and `Security` are managed and
/// BEFORE `vault::install`, so that this lock hook reads the pages before they are cleared.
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
    let app = app.clone();
    std::thread::spawn(move || {
        let mut n = 0u64;
        loop {
            std::thread::sleep(TICK);
            n = n.wrapping_add(1);
            tick(&app, n.is_multiple_of(6));
        }
    });
}

// ---- commands (CONTRACT.md, Site data) -------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    origin: String,
    /// `@shared`, or an isolated session's id.
    jar: String,
    local_items: usize,
    databases: usize,
    skipped: Vec<String>,
    bytes: usize,
    cookies: usize,
    updated_at: i64,
}

fn list(app: &AppHandle) -> Result<Vec<Site>, String> {
    let st = app
        .try_state::<SiteData>()
        .ok_or("site data is not ready")?;
    capture(app, false, Duration::from_secs(2));
    let entries = st
        .doc
        .read(|d| d.entries.clone())
        .ok_or_else(|| "locked".to_string())?;
    let mut live: std::collections::HashMap<String, Vec<String>> = Default::default();
    let mut out = Vec::new();
    for e in entries {
        let domains = live.entry(e.jar.clone()).or_insert_with(|| {
            let found = existing_host(app, &e.jar).and_then(|wv| wv.cookies().ok());
            match found {
                Some(list) => list
                    .iter()
                    .filter_map(|c| c.domain().map(str::to_string))
                    .collect(),
                None => app
                    .try_state::<Vault>()
                    .and_then(|v| v.jar(&e.jar))
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|c| c.domain)
                    .collect(),
            }
        });
        let host = host_of(&e.origin);
        let cookies = domains
            .iter()
            .filter(|d| cookie_matches(Some(d), &host))
            .count();
        if !e.has_data() && e.skipped.is_empty() && cookies == 0 {
            continue;
        }
        out.push(Site {
            local_items: e.local.len(),
            databases: e.dbs.len(),
            bytes: e.bytes(),
            cookies,
            updated_at: e.updated,
            origin: e.origin,
            jar: e.jar,
            skipped: e.skipped,
        });
    }
    out.sort_by(|a, b| (&a.origin, &a.jar).cmp(&(&b.origin, &b.jar)));
    Ok(out)
}

/// Removes one site's live data and saved cookies from one jar. False if live data may remain.
fn clear_site(app: &AppHandle, jar: &str, origin: &str) -> bool {
    let host = host_of(origin);
    if let Some(v) = app.try_state::<Vault>() {
        if let Some(mut saved) = v.jar(jar) {
            saved.retain(|c: &StoredCookie| !cookie_matches(c.domain.as_deref(), &host));
            v.set_jar(jar, saved.clone());
            let _ = v.save();
            // Twice more, so the backup copy of the vault does not keep the old cookies.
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
    engine::clear_origin(&wv, origin)
}

fn clear(app: &AppHandle, origin: Option<String>, range: &str) -> Result<(), String> {
    let st = app
        .try_state::<SiteData>()
        .ok_or("site data is not ready")?;
    let since = cutoff(range, now_ms())?;
    let origin = match origin {
        Some(o) => Some(origin_of(&o).ok_or("not a web address")?),
        None => None,
    };
    capture(app, false, Duration::from_secs(2)); // so "last hour" includes the last few seconds
    let _restoring = guard(&st.restoring);
    let _op = guard(&st.ops);
    let targets = st
        .doc
        .read(|d| d.matching(origin.as_deref(), since))
        .ok_or_else(|| "locked".to_string())?;
    let mut complete = true;
    if origin.is_none() && range == "all" {
        // Profiles with no open page need a helper page to be cleared. "ui" covers the shared one.
        for (jar, _) in targets.iter().filter(|(j, _)| j != SHARED_KEY) {
            primer(app, jar);
        }
        for (_, wv) in app.webviews() {
            complete &= wv.clear_all_browsing_data().is_ok();
        }
        if let Some(v) = app.try_state::<Vault>() {
            v.delete_files();
        }
        st.doc.delete_files();
        guard(&st.pending).clear();
    } else {
        for (jar, o) in &targets {
            complete &= clear_site(app, jar, o);
            st.doc.edit(|d| d.remove(jar, o));
            guard(&st.pending).remove(&(jar.clone(), o.clone()));
        }
        purge_backup(&st.doc)?;
    }
    if complete {
        Ok(())
    } else {
        Err("Saved copies were removed, but some live data could not be cleared. Lock Threadix to clear it.".into())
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
        CallDevToolsProtocolMethodCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_2, ICoreWebView2_3, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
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
    pub fn block_network(_: &Webview) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persist::persist_tests::TestKeys;

    fn cap(local: &[(&str, &str)], dbs: Option<Vec<Value>>) -> Captured {
        Captured {
            local: local
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            dbs,
            skipped: Vec::new(),
        }
    }

    #[test]
    fn a_change_moves_the_time_and_no_change_does_not() {
        let mut d = SiteDoc::default();
        d.record("j", "https://a.com", cap(&[("t", "1")], None), 0, 10);
        d.record("j", "https://a.com", cap(&[("t", "1")], None), 0, 20);
        assert_eq!(d.entries[0].updated, 10);
        d.record("j", "https://a.com", cap(&[("t", "1")], None), 7, 30);
        assert_eq!(d.entries[0].updated, 30, "new cookies count as a change");
    }

    #[test]
    fn a_quick_capture_keeps_the_saved_databases_and_a_full_one_replaces_them() {
        let mut d = SiteDoc::default();
        let db = vec![json!({ "name": "auth" })];
        d.record("j", "https://a.com", cap(&[], Some(db.clone())), 0, 1);
        d.record("j", "https://a.com", cap(&[("k", "v")], None), 0, 2);
        assert_eq!(d.entries[0].dbs, db);
        d.record("j", "https://a.com", cap(&[], Some(vec![])), 0, 3);
        assert!(!d.entries[0].has_data(), "signing out is remembered");
        assert!(d.restorable().is_empty());
    }

    #[test]
    fn an_oversized_site_is_dropped_not_left_stale() {
        let mut d = SiteDoc::default();
        d.record("j", "https://a.com", cap(&[("k", "old")], None), 0, 1);
        let big = "x".repeat(MAX_ENTRY_BYTES + 1);
        d.record("j", "https://a.com", cap(&[("k", &big)], None), 0, 2);
        assert!(!d.entries[0].has_data());
    }

    #[test]
    fn the_oldest_sites_go_first_when_there_are_too_many() {
        let mut d = SiteDoc::default();
        for i in 0..=MAX_ENTRIES {
            d.record(
                "j",
                &format!("https://{i}.com"),
                cap(&[], None),
                0,
                i as i64,
            );
        }
        assert_eq!(d.entries.len(), MAX_ENTRIES);
        assert!(d.matching(Some("https://0.com"), i64::MIN).is_empty());
    }

    #[test]
    fn clearing_selects_by_origin_time_and_every_jar() {
        let mut d = SiteDoc::default();
        d.record("a", "https://x.com", cap(&[], None), 0, 100);
        d.record("b", "https://x.com", cap(&[], None), 0, 5000);
        d.record("a", "https://y.com", cap(&[], None), 0, 5000);
        assert_eq!(d.matching(Some("https://x.com"), i64::MIN).len(), 2);
        assert_eq!(d.matching(None, 1000).len(), 2);
        assert_eq!(d.matching(Some("https://x.com"), 1000).len(), 1);
        d.remove("a", "https://x.com");
        assert_eq!(d.entries.len(), 2);
    }

    #[test]
    fn ranges_origins_and_cookie_domains() {
        assert_eq!(cutoff("hour", 3_600_001), Ok(1));
        assert_eq!(cutoff("all", 0), Ok(i64::MIN));
        assert!(cutoff("year", 0).is_err());
        assert_eq!(
            origin_of("https://A.com:443/x?y").as_deref(),
            Some("https://a.com")
        );
        assert!(origin_of("file:///c:/x").is_none());
        assert!(origin_of("about:blank").is_none());
        assert!(cookie_matches(Some(".a.com"), "login.a.com"));
        assert!(cookie_matches(Some("a.com"), "a.com"));
        assert!(!cookie_matches(Some("a.com"), "evila.com"));
        assert!(!cookie_matches(Some("login.a.com"), "a.com"));
        assert!(!cookie_matches(None, "a.com"));
    }

    #[test]
    fn a_script_error_is_not_an_answer() {
        assert_eq!(
            evaluated(r#"{"result":{"value":"ok"}}"#).as_deref(),
            Some("ok")
        );
        assert!(evaluated(r#"{"result":{"value":"ok"},"exceptionDetails":{}}"#).is_none());
        assert!(evaluated(r#"{"result":{"value":null}}"#).is_none());
    }

    #[test]
    fn the_snapshot_is_encrypted_survives_a_lock_and_is_gone_after_delete() {
        let dir = tempfile::tempdir().unwrap();
        let keys = TestKeys::new(dir.path());
        let st = SiteData::new(dir.path(), keys.clone(), None);
        st.doc.edit(|d| {
            d.record(
                "j",
                "https://secret-site.example",
                cap(&[("token", "hunter2")], None),
                0,
                1,
            )
        });
        st.doc.save().unwrap();
        assert!(!st.doc.flush_and_forget());
        keys.set_open(false);
        assert!(
            st.doc.read(|_| ()).is_none(),
            "nothing is readable while locked"
        );
        let raw = std::fs::read(dir.path().join("sitedata.bin")).unwrap();
        let text = String::from_utf8_lossy(&raw);
        assert!(!text.contains("hunter2") && !text.contains("secret-site"));
        keys.set_open(true);
        assert_eq!(st.doc.read(|d| d.restorable().len()), Some(1));

        st.doc
            .edit(|d| d.record("j", "https://b.com", cap(&[("k", "v")], None), 0, 2));
        st.doc.save().unwrap();
        st.doc
            .edit(|d| d.remove("j", "https://secret-site.example"));
        purge_backup(&st.doc).unwrap();
        for name in ["sitedata.bin", "sitedata.bak"] {
            let file =
                TypedFile::<SiteDoc>::new(dir.path().join(name), dir.path().join("none"), AAD, "t");
            st.doc.read(|_| ()).unwrap();
            keys.with_key(&mut |key| {
                let left = file.load(key).unwrap();
                assert!(left
                    .matching(Some("https://secret-site.example"), i64::MIN)
                    .is_empty());
            });
        }
        st.doc.delete_files();
        assert!(!dir.path().join("sitedata.bin").exists());
        assert!(!dir.path().join("sitedata.bak").exists());
    }
}
