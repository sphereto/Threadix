//! Real downloads. The webview performs the transfer; we choose the destination,
//! sample the growing file for progress/speed, and keep a persistent history.
//! Size, pause, resume and cancel come from the engine itself (`download_engine.rs`).
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{webview::DownloadEvent, AppHandle, Manager, State};
use threadix_security::{
    keystore::VaultKey,
    sealed::{Source, TypedFile},
};

use crate::{
    download_engine::{self, Action},
    persist::{guard, Imported, Persisted},
    store::{keep_encrypted, Store},
    util::{self, now_ms},
};

/// The most entries kept in the list.
const MAX_ITEMS: usize = 500;
const INTERRUPTED: &str = "Interrupted when Threadix closed";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub name: String,
    pub path: String,
    pub url: String,
    pub host: String,
    /// "progress" | "done" | "failed"
    pub state: String,
    pub bytes: u64,
    pub total: Option<u64>,
    pub speed: f64,
    pub started: i64,
    pub finished: Option<i64>,
    pub error: Option<String>,
    #[serde(default)]
    pub paused: bool,
    /// The file is no longer there. Looked up for the interface each time, never saved as true.
    #[serde(skip_deserializing, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
}

/// What is saved: the list, encrypted, in `downloads.bin`.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct DownloadDoc {
    pub version: u32,
    pub items: Vec<Download>,
}

/// A transfer that ended while the app was locked, so it could not be recorded then.
struct Ended {
    url: String,
    path: Option<PathBuf>,
    success: bool,
}

pub struct Downloads {
    list: Persisted<DownloadDoc>,
    seq: AtomicU64,
    /// Transfers this run is still watching. A "progress" entry that is not one of these was
    /// interrupted by an exit or a crash.
    active: Arc<Mutex<HashSet<String>>>,
    ended_while_locked: Arc<Mutex<Vec<Ended>>>,
}

/// Marks the entry that `url` (and `path`, if the engine reported it) belongs to as finished.
fn finish_in(
    items: &mut [Download],
    url: &str,
    path: Option<&Path>,
    success: bool,
) -> Option<Download> {
    // Pausing makes the engine report the transfer as ended without success. It has not.
    if !success && path.is_none() && items.iter().any(|d| d.paused && d.url == url) {
        return None;
    }
    let d = items.iter_mut().find(|d| {
        d.state == "progress"
            && match path {
                Some(p) => Path::new(&d.path) == p,
                None => d.url == url, // macOS never reports the path
            }
    })?;
    d.bytes = fs::metadata(&d.path).map(|m| m.len()).unwrap_or(d.bytes);
    d.total = success.then_some(d.bytes);
    d.speed = 0.0;
    d.paused = false;
    d.finished = Some(now_ms());
    if success {
        d.state = "done".into();
    } else {
        d.state = "failed".into();
        d.error = Some("The download didn't complete".into());
    }
    Some(d.clone())
}

impl Downloads {
    /// Is a transfer still running?
    pub fn busy(&self) -> bool {
        self.active.lock().is_ok_and(|a| !a.is_empty())
    }

    /// Nothing is read here: the list opens on the first use after an unlock. The old plain
    /// `downloads.json` is imported then and deleted.
    pub fn load(store: &Store) -> Self {
        let dir = store.dir.clone();
        let active: Arc<Mutex<HashSet<String>>> = Arc::default();
        let ended: Arc<Mutex<Vec<Ended>>> = Arc::default();
        let list = Persisted::new(
            TypedFile::new(
                dir.join("downloads.bin"),
                dir.join("downloads.bak"),
                b"threadix/downloads/v2",
                "downloads list",
            ),
            "downloads list",
            store.keys(),
        )
        .with_status(store.status())
        .after_load({
            let (active, ended) = (active.clone(), ended.clone());
            Box::new(move |doc: &mut DownloadDoc, source: Source, key: &VaultKey| {
                let mut out = Imported::default();
                let plain = dir.join("downloads.json");
                if let Ok(raw) = fs::read(&plain) {
                    let remove = {
                        let (plain, dir) = (plain.clone(), dir.clone());
                        move || {
                            let _ = fs::remove_file(&plain);
                            let _ = fs::remove_file(dir.join("downloads.tmp"));
                        }
                    };
                    if source != Source::Fresh {
                        out.cleanup = Some(Box::new(remove));
                    } else if let Ok(list) = serde_json::from_slice::<Vec<Download>>(&raw) {
                        doc.items = list;
                        out.changed = true;
                        out.cleanup = Some(Box::new(remove));
                    } else if keep_encrypted(&raw, &dir.join("downloads.json.damaged.bin"), key) {
                        out.cleanup = Some(Box::new(remove));
                        out.notes.push("Your old downloads list was damaged, so it starts empty. A protected copy was kept as downloads.json.damaged.bin.".into());
                    }
                }
                // Transfers that ended while we were locked.
                for e in guard(&ended).drain(..) {
                    out.changed |= finish_in(&mut doc.items, &e.url, e.path.as_deref(), e.success)
                        .is_some();
                }
                // Anything still "in progress" that nobody is watching was interrupted.
                let watching = guard(&active);
                for d in doc
                    .items
                    .iter_mut()
                    .filter(|d| d.state == "progress" && !watching.contains(&d.id))
                {
                    d.state = "failed".into();
                    d.error = Some(INTERRUPTED.into());
                    out.changed = true;
                }
                out
            })
        });
        Self {
            list,
            seq: AtomicU64::new(0),
            active,
            ended_while_locked: ended,
        }
    }

    fn persist(&self) {
        let _ = self.list.save();
    }

    /// Opens the list now, so an old plain `downloads.json` is imported and deleted at the
    /// first unlock and not whenever the Downloads page happens to be opened.
    pub fn open_now(&self) {
        let _ = self.list.read(|_| ());
    }

    /// The lock: save what is unsaved, then empty memory.
    /// True if a failed save meant changes were lost.
    pub fn flush_and_forget(&self) -> bool {
        self.list.flush_and_forget()
    }

    pub fn saves_failing(&self) -> bool {
        self.list.failing()
    }

    /// Writes what an earlier failed save left behind.
    pub fn retry_save(&self) {
        let _ = self.list.save();
    }

    pub fn take_notes(&self) -> Vec<String> {
        self.list.take_notes()
    }
}

/// Characters Windows refuses in a file name become `_`; names that are only dots or spaces
/// vanish; device names (`CON`, `nul`, `com1.txt`...) get a leading `_`; characters that turn the
/// reading direction around go (they make `exe.pdf` of `fdp.exe`); and a long name is cut to 180
/// units, as Windows counts them, *without* losing its extension.
fn sanitize(name: &str) -> String {
    const MAX: usize = 180;
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let units = |s: &str| s.encode_utf16().count();
    let cut = |s: &str, max: usize| -> String {
        let mut left = max;
        s.chars()
            .take_while(|c| {
                let fits = c.len_utf16() <= left;
                left = left.saturating_sub(c.len_utf16());
                fits
            })
            .collect()
    };
    let cleaned: String = name
        .chars()
        .filter(|c| !turns(*c))
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let edge = |c: char| c == '.' || c.is_whitespace();
    let mut out = cleaned.trim_matches(edge).to_string();
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem.ends_with(|c: char| ('1'..='9').contains(&c)));
    if reserved {
        out.insert(0, '_');
    }
    if units(&out) > MAX {
        out = match out.rfind('.') {
            Some(dot) if dot > 0 && units(&out[dot..]) <= 20 => {
                let ext = &out[dot..];
                let stem = cut(&out[..dot], MAX - units(ext));
                format!("{}{ext}", stem.trim_end_matches(edge))
            }
            _ => cut(&out, MAX).trim_end_matches(edge).to_string(),
        };
    }
    out
}

/// A free path for `name`. `taken` holds the targets of downloads still running, whose files may
/// not be on disk yet. Compared without case, as Windows would.
fn unique_path(dir: &Path, name: &str, taken: &[String]) -> PathBuf {
    let free = |p: &Path| {
        !p.exists()
            && !taken
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&p.to_string_lossy()))
    };
    let first = dir.join(name);
    if free(&first) {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    (1..10_000)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|c| free(c))
        .unwrap_or(first)
}

fn download_dir(app: &AppHandle) -> PathBuf {
    let dir = app
        .state::<Store>()
        .string("downloadDir")
        .map(PathBuf::from)
        .or_else(|| app.path().download_dir().ok())
        .unwrap_or_else(std::env::temp_dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn broadcast(app: &AppHandle, d: &Download) {
    util::emit_ui(app, "download://update", d);
}

/// Hooked into every web view's `on_download`. Return value: allow the download.
/// While locked there is nowhere to record it, so it is refused.
pub fn handle(app: &AppHandle, event: DownloadEvent<'_>) -> bool {
    let state = app.state::<Downloads>();
    match event {
        DownloadEvent::Requested { url, destination } => {
            if !app.state::<Store>().keys().unlocked() {
                return false;
            }
            let suggested = destination
                .file_name()
                .and_then(|n| n.to_str())
                .map(sanitize)
                .filter(|n| !n.is_empty());
            let name = suggested
                .or_else(|| {
                    url.path_segments()
                        .and_then(|mut s| s.next_back())
                        .map(sanitize)
                        .filter(|n| !n.is_empty())
                })
                .unwrap_or_else(|| "download".into());
            let running = state.list.read(|doc| {
                doc.items
                    .iter()
                    .filter(|d| d.state == "progress")
                    .map(|d| d.path.clone())
                    .collect::<Vec<_>>()
            });
            let target = unique_path(&download_dir(app), &name, &running.unwrap_or_default());
            *destination = target.clone();

            let n = state.seq.fetch_add(1, Ordering::SeqCst) + 1;
            let d = Download {
                id: format!("d{}-{}", now_ms(), n),
                name: target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&name)
                    .to_string(),
                path: target.to_string_lossy().into_owned(),
                url: url.to_string(),
                host: url
                    .host_str()
                    .unwrap_or("")
                    .trim_start_matches("www.")
                    .to_string(),
                state: "progress".into(),
                bytes: 0,
                total: None,
                speed: 0.0,
                started: now_ms(),
                finished: None,
                error: None,
                paused: false,
                missing: false,
            };
            guard(&state.active).insert(d.id.clone());
            let recorded = state.list.edit(|doc| {
                doc.version = 1;
                doc.items.insert(0, d.clone());
                doc.items.truncate(MAX_ITEMS);
            });
            if recorded.is_none() {
                guard(&state.active).remove(&d.id);
                return false;
            }
            state.persist();
            broadcast(app, &d);
            spawn_poller(app.clone(), d.id.clone(), target);
            true
        }
        DownloadEvent::Finished { url, path, success } => {
            let ended = state
                .list
                .edit(|doc| finish_in(&mut doc.items, url.as_str(), path.as_deref(), success));
            match ended {
                Some(Some(d)) => {
                    broadcast(app, &d);
                    state.persist();
                }
                Some(None) => {}
                // Locked: it is recorded at the next unlock.
                None => guard(&state.ended_while_locked).push(Ended {
                    url: url.to_string(),
                    path,
                    success,
                }),
            }
            true
        }
        _ => true,
    }
}

/// Size of the file so far. Engines download into a temp name and rename on completion
/// (WebKit: `.wkdownload`, Chromium: `.crdownload` / `.partial`), so the final name can be empty for ages.
fn written_len(path: &Path) -> u64 {
    let mut best = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    for ext in ["wkdownload", "crdownload", "partial", "download", "part"] {
        let mut p = path.as_os_str().to_owned();
        p.push(".");
        p.push(ext);
        if let Ok(m) = fs::metadata(PathBuf::from(p)) {
            best = best.max(m.len());
        }
    }
    best
}

fn spawn_poller(app: AppHandle, id: String, path: PathBuf) {
    std::thread::spawn(move || {
        enum Poll {
            Gone,
            Tick(Box<Download>),
        }
        let mut last = 0u64;
        let mut smooth = 0.0f64;
        // until it ends: a paused download may wait for hours
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let state = app.state::<Downloads>();
            let known = download_engine::progress(&path.to_string_lossy());
            let len = known.map_or_else(|| written_len(&path), |k| k.0).max(last);
            let inst = len.saturating_sub(last) as f64 / 0.5;
            let polled = state.list.edit(|doc| {
                let Some(d) = doc
                    .items
                    .iter_mut()
                    .find(|d| d.id == id && d.state == "progress")
                else {
                    return Poll::Gone;
                };
                smooth = if smooth == 0.0 {
                    inst
                } else {
                    smooth * 0.7 + inst * 0.3
                };
                last = len;
                d.bytes = len;
                d.total = known.and_then(|k| k.1);
                d.speed = if d.paused { 0.0 } else { smooth };
                Poll::Tick(Box::new(d.clone()))
            });
            match polled {
                Some(Poll::Tick(d)) => broadcast(&app, &d),
                Some(Poll::Gone) => break,
                None => {} // locked: nothing to update until the next unlock
            }
        }
        guard(&app.state::<Downloads>().active).remove(&id);
    });
}

/// Pause, resume or cancel a running download.
#[tauri::command]
pub async fn download_control(
    app: AppHandle,
    state: State<'_, Downloads>,
    id: String,
    action: String,
) -> Result<(), String> {
    let action = Action::parse(&action).ok_or("unknown action")?;
    let before = find(&state, &id)?;
    if before.state != "progress" {
        return Err("That download has already ended".into());
    }
    let set = |change: &dyn Fn(&mut Download)| {
        let changed = state.list.edit(|doc| {
            doc.items.iter_mut().find(|d| d.id == id).map(|d| {
                change(d);
                d.clone()
            })
        });
        if let Some(Some(d)) = changed {
            broadcast(&app, &d);
            state.persist();
        }
    };
    // Recorded first: the engine reports the change while it is being made.
    match action {
        Action::Pause => set(&|d| (d.paused, d.speed) = (true, 0.0)),
        Action::Resume => {}
        Action::Cancel => set(&|d| {
            d.state = "failed".into();
            d.error = Some("Cancelled".into());
            (d.paused, d.speed, d.finished) = (false, 0.0, Some(now_ms()));
        }),
    }
    if !download_engine::control(&app, &before.path, action) {
        set(&|d| *d = before.clone());
        return Err("This download can't be changed now".into());
    }
    if action == Action::Resume {
        set(&|d| d.paused = false);
    }
    Ok(())
}

#[tauri::command]
pub async fn downloads_list(state: State<'_, Downloads>) -> Result<Vec<Download>, String> {
    let mut items = state
        .list
        .read(|d| d.items.clone())
        .ok_or_else(|| String::from("locked"))?;
    for d in &mut items {
        d.missing = d.state == "done" && !Path::new(&d.path).exists();
    }
    Ok(items)
}

fn find(state: &Downloads, id: &str) -> Result<Download, String> {
    state
        .list
        .read(|d| d.items.iter().find(|d| d.id == id).cloned())
        .ok_or("locked")?
        .ok_or_else(|| "download not found".into())
}

/// Programs are never launched from the browser; "Show in folder" still finds them.
fn openable(path: &str) -> Result<(), String> {
    let name = Path::new(path).file_name().and_then(|n| n.to_str());
    if name.is_none_or(threadix_storage::downloads::is_risky) {
        return Err("Programs are not opened from Threadix. Use Show in folder.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn download_open(state: State<'_, Downloads>, id: String) -> Result<(), String> {
    let d = find(&state, &id)?;
    if !Path::new(&d.path).exists() {
        return Err("The file has been moved or deleted".into());
    }
    openable(&d.path)?;
    tauri_plugin_opener::open_path(d.path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_reveal(state: State<'_, Downloads>, id: String) -> Result<(), String> {
    let d = find(&state, &id)?;
    if !Path::new(&d.path).exists() {
        return Err("The file has been moved or deleted".into());
    }
    tauri_plugin_opener::reveal_item_in_dir(&d.path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_remove(
    app: AppHandle,
    state: State<'_, Downloads>,
    id: String,
    delete_file: bool,
) -> Result<(), String> {
    if delete_file {
        delete_download(&find(&state, &id)?)?;
    }
    let removed = state
        .list
        .edit(|doc| {
            doc.items
                .iter()
                .position(|d| d.id == id)
                .map(|i| doc.items.remove(i))
        })
        .ok_or("locked")?;
    if let Some(d) = removed {
        state.persist();
        util::emit_ui(&app, "download://removed", json_id(&d.id));
    }
    Ok(())
}

/// Deletes the file of a finished download. On failure the entry stays, so you can try again.
fn delete_download(d: &Download) -> Result<(), String> {
    if d.state != "done" {
        return Err("This download has not finished".into());
    }
    match fs::remove_file(&d.path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err("The file could not be deleted. It may be open in another program.".into())
        }
        _ => Ok(()),
    }
}

fn json_id(id: &str) -> serde_json::Value {
    serde_json::json!({ "id": id })
}

/// Remove every finished/failed entry from the list (files stay on disk).
#[tauri::command]
pub async fn downloads_clear(app: AppHandle, state: State<'_, Downloads>) -> Result<(), String> {
    let ids: Vec<String> = state
        .list
        .edit(|doc| {
            let ids = doc
                .items
                .iter()
                .filter(|d| d.state != "progress")
                .map(|d| d.id.clone())
                .collect();
            doc.items.retain(|d| d.state == "progress");
            ids
        })
        .ok_or("locked")?;
    state.persist();
    for id in ids {
        util::emit_ui(&app, "download://removed", json_id(&id));
    }
    Ok(())
}

#[tauri::command]
pub async fn downloads_open_folder(app: AppHandle) -> Result<(), String> {
    tauri_plugin_opener::open_path(
        download_dir(&app).to_string_lossy().into_owned(),
        None::<&str>,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "downloads_tests.rs"]
mod downloads_tests;
