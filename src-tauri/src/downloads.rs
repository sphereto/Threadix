//! Real downloads. The webview performs the transfer; we choose the destination,
//! sample the growing file for progress/speed, and keep a persistent history.
//! (Webview engines expose no pause/cancel hook, so the UI doesn't offer them.)
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{webview::DownloadEvent, AppHandle, Manager, State};

use crate::{
    store::{write_atomic, Store},
    util::{self, now_ms},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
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
}

pub struct Downloads {
    list: Mutex<Vec<Download>>,
    file: PathBuf,
    seq: AtomicU64,
}

impl Downloads {
    pub fn load(store: &Store) -> Self {
        let file = store.dir.join("downloads.json");
        let mut list: Vec<Download> = fs::read_to_string(&file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // Anything still "in progress" at launch was interrupted by the last exit.
        for d in list.iter_mut().filter(|d| d.state == "progress") {
            d.state = "failed".into();
            d.error = Some("Interrupted when Threadix closed".into());
        }
        let seq = list.len() as u64;
        Self {
            list: Mutex::new(list),
            file,
            seq: AtomicU64::new(seq),
        }
    }

    fn persist(&self) {
        let list = self.list.lock().unwrap();
        if let Ok(json) = serde_json::to_string(&*list) {
            let _ = write_atomic(&self.file, &json);
        }
    }
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    trimmed.chars().take(180).collect()
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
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
        .find(|c| !c.exists())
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
pub fn handle(app: &AppHandle, event: DownloadEvent<'_>) -> bool {
    let state = app.state::<Downloads>();
    match event {
        DownloadEvent::Requested { url, destination } => {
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
            let target = unique_path(&download_dir(app), &name);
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
            };
            state.list.lock().unwrap().insert(0, d.clone());
            broadcast(app, &d);
            spawn_poller(app.clone(), d.id.clone(), target);
            true
        }
        DownloadEvent::Finished { url, path, success } => {
            let finished = {
                let mut list = state.list.lock().unwrap();
                let hit = list.iter_mut().find(|d| {
                    d.state == "progress"
                        && match &path {
                            Some(p) => Path::new(&d.path) == p.as_path(),
                            None => d.url == url.as_str(), // macOS never reports the path
                        }
                });
                hit.map(|d| {
                    d.bytes = fs::metadata(&d.path).map(|m| m.len()).unwrap_or(d.bytes);
                    d.total = success.then_some(d.bytes);
                    d.speed = 0.0;
                    d.finished = Some(now_ms());
                    if success {
                        d.state = "done".into();
                    } else {
                        d.state = "failed".into();
                        d.error = Some("The download didn't complete".into());
                    }
                    d.clone()
                })
            };
            if let Some(d) = finished {
                broadcast(app, &d);
                state.persist();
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
        let mut last = 0u64;
        let mut smooth = 0.0f64;
        for _ in 0..(6 * 3600 * 2) {
            std::thread::sleep(Duration::from_millis(500));
            let state = app.state::<Downloads>();
            let snapshot = {
                let mut list = state.list.lock().unwrap();
                let Some(d) = list.iter_mut().find(|d| d.id == id) else {
                    return;
                };
                if d.state != "progress" {
                    return;
                }
                let len = written_len(&path).max(last);
                let inst = len.saturating_sub(last) as f64 / 0.5;
                smooth = if smooth == 0.0 {
                    inst
                } else {
                    smooth * 0.7 + inst * 0.3
                };
                last = len;
                d.bytes = len;
                d.speed = smooth;
                d.clone()
            };
            broadcast(&app, &snapshot);
        }
    });
}

#[tauri::command]
pub async fn downloads_list(state: State<'_, Downloads>) -> Result<Vec<Download>, String> {
    Ok(state.list.lock().unwrap().clone())
}

fn find(state: &Downloads, id: &str) -> Result<Download, String> {
    state
        .list
        .lock()
        .unwrap()
        .iter()
        .find(|d| d.id == id)
        .cloned()
        .ok_or_else(|| "download not found".into())
}

#[tauri::command]
pub async fn download_open(state: State<'_, Downloads>, id: String) -> Result<(), String> {
    let d = find(&state, &id)?;
    if !Path::new(&d.path).exists() {
        return Err("The file has been moved or deleted".into());
    }
    tauri_plugin_opener::open_path(d.path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_reveal(state: State<'_, Downloads>, id: String) -> Result<(), String> {
    let d = find(&state, &id)?;
    tauri_plugin_opener::reveal_item_in_dir(&d.path).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_remove(
    app: AppHandle,
    state: State<'_, Downloads>,
    id: String,
    delete_file: bool,
) -> Result<(), String> {
    let removed = {
        let mut list = state.list.lock().unwrap();
        list.iter().position(|d| d.id == id).map(|i| list.remove(i))
    };
    if let Some(d) = removed {
        if delete_file && d.state == "done" {
            let _ = fs::remove_file(&d.path);
        }
        state.persist();
        util::emit_ui(&app, "download://removed", json_id(&d.id));
    }
    Ok(())
}

fn json_id(id: &str) -> serde_json::Value {
    serde_json::json!({ "id": id })
}

/// Remove every finished/failed entry from the list (files stay on disk).
#[tauri::command]
pub async fn downloads_clear(app: AppHandle, state: State<'_, Downloads>) -> Result<(), String> {
    let ids: Vec<String> = {
        let mut list = state.list.lock().unwrap();
        let ids = list
            .iter()
            .filter(|d| d.state != "progress")
            .map(|d| d.id.clone())
            .collect();
        list.retain(|d| d.state == "progress");
        ids
    };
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
