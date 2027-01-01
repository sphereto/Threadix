//! Browser extensions (an ad blocker, a password manager), as unpacked folders in the data folder.
//!
//! `extensions/<name>` runs. `extensions-off/<name>` is kept but does not run.
//! `extensions-next/<name>` was downloaded and takes its place at the next start.
//! `extensions.json` holds what was asked for: which are off, and which are to go.
//!
//! Every change waits for the next start. The engine holds on to the files of what is running, and
//! every view must be told the same thing (extensions on or off), so both are settled once, in
//! `init`, before the first view. With nothing there, the engine runs exactly as without this.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Condvar, LazyLock, Mutex, OnceLock},
    time::Duration,
};
use tauri::{webview::WebviewBuilder, AppHandle, Manager, Webview, Wry};

use crate::crx;

/// What was asked for. Names are folder names.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Plan {
    off: BTreeSet<String>,
    remove: BTreeSet<String>,
}

pub struct Extensions {
    data: PathBuf,
    /// The folders the engine was given at the start of this run.
    running: BTreeSet<String>,
    /// Held while anything here changes on disk.
    busy: Mutex<()>,
}

static STATE: OnceLock<Extensions> = OnceLock::new();

/// The folder names in `folder` that are extensions, and the first entry that is not one.
fn scan(folder: &Path) -> (BTreeSet<String>, Option<String>) {
    let (mut found, mut stray) = (BTreeSet::new(), None);
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().join("manifest.json").is_file() {
            found.insert(name);
        } else {
            stray.get_or_insert(name);
        }
    }
    (found, stray)
}

fn remove_dir(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A folder name from the interface: one plain name, so it can't point anywhere else.
fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.')
}

/// `__MSG_name__` in a manifest stands for a text in the extension's default language.
fn message(dir: &Path, manifest: &Value, text: &str) -> String {
    let Some(key) = text
        .strip_prefix("__MSG_")
        .and_then(|t| t.strip_suffix("__"))
    else {
        return text.to_string();
    };
    let locale = manifest["default_locale"].as_str().unwrap_or("en");
    if !valid_name(locale) {
        return key.to_string();
    }
    crx::read_json(&dir.join("_locales").join(locale).join("messages.json"))
        .and_then(|m| {
            let (_, v) = m
                .as_object()?
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))?;
            Some(v["message"].as_str()?.to_string())
        })
        .unwrap_or_else(|| key.to_string())
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
        .take(60)
        .map(str::to_owned)
        .collect()
}

/// The icon nearest 48 pixels, small enough to send to the interface.
fn icon(dir: &Path, manifest: &Value) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let (_, path) = manifest["icons"]
        .as_object()?
        .iter()
        .filter_map(|(size, p)| Some((size.parse::<i32>().ok()?, p.as_str()?)))
        .min_by_key(|(size, _)| (size - 48).abs())?;
    let root = dir.canonicalize().ok()?;
    let file = root
        .join(path.trim_start_matches('/'))
        .canonicalize()
        .ok()?;
    if !file.starts_with(&root) || std::fs::metadata(&file).ok()?.len() > 200_000 {
        return None;
    }
    let kind = match file.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "webp" => "webp",
        "svg" => "svg+xml",
        _ => return None,
    };
    let data = STANDARD.encode(std::fs::read(&file).ok()?);
    Some(format!("data:image/{kind};base64,{data}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// The folder's name, which every command takes.
    name: String,
    title: String,
    version: String,
    description: String,
    icon: Option<String>,
    /// What it may do, and the sites it may do it on.
    permissions: Vec<String>,
    sites: Vec<String>,
    /// Its page behind a toolbar button, and its settings page. Only for one that is running.
    popup: bool,
    options: bool,
    /// Came from the store, so it can be downloaded again.
    from_store: bool,
    /// What was asked for, and what is true until the next start.
    on: bool,
    running: bool,
    /// Something about it changes at the next start.
    waiting: bool,
}

#[derive(Serialize)]
pub struct Info {
    folder: String,
    items: Vec<Item>,
    /// Something in the folder is not an extension, which keeps all of them from running.
    stray: Option<String>,
    /// A change waits for the next start.
    waiting: bool,
}

impl Extensions {
    fn on_dir(&self) -> PathBuf {
        self.data.join("extensions")
    }
    fn off_dir(&self) -> PathBuf {
        self.data.join("extensions-off")
    }
    fn next_dir(&self) -> PathBuf {
        self.data.join("extensions-next")
    }

    fn plan(&self) -> Plan {
        crx::read_json(&self.data.join("extensions.json"))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    fn save(&self, plan: &Plan) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(plan).map_err(|e| e.to_string())?;
        // whole or not at all: a half-written plan would turn on what was turned off
        let (to, part) = (
            self.data.join("extensions.json"),
            self.data.join("extensions.json.part"),
        );
        std::fs::write(&part, text)
            .and_then(|()| std::fs::rename(&part, &to))
            .map_err(|e| e.to_string())
    }

    /// Carries out the plan. Only at the start, while no engine runs. A step that fails is left
    /// for the next start; what runs is read from disk afterwards, so it is never misreported.
    fn start(data: &Path) -> Extensions {
        let mut this = Extensions {
            data: data.to_path_buf(),
            running: BTreeSet::new(),
            busy: Mutex::new(()),
        };
        let (on, off, next) = (this.on_dir(), this.off_dir(), this.next_dir());
        let mut plan = this.plan();
        let _ = remove_dir(&data.join("extensions-part")); // an interrupted download

        let before = plan.remove.len();
        plan.remove.retain(|name| {
            let gone = [&on, &off, &next]
                .iter()
                .all(|d| remove_dir(&d.join(name)).is_ok());
            !gone
        });
        for name in scan(&next).0 {
            if plan.remove.contains(&name) {
                continue;
            }
            let home = if plan.off.contains(&name) { &off } else { &on };
            let cleared = remove_dir(&on.join(&name)).and_then(|()| remove_dir(&off.join(&name)));
            if cleared.is_ok() && std::fs::create_dir_all(home).is_ok() {
                let _ = std::fs::rename(next.join(&name), home.join(&name));
            }
        }
        for name in scan(&on).0.iter().filter(|n| plan.off.contains(*n)) {
            // one with the same name may be there already: the one that ran is the newer
            if std::fs::create_dir_all(&off).is_ok() && remove_dir(&off.join(name)).is_ok() {
                let _ = std::fs::rename(on.join(name), off.join(name));
            }
        }
        for name in scan(&off).0.iter().filter(|n| !plan.off.contains(*n)) {
            if std::fs::create_dir_all(&on).is_ok() && !on.join(name).exists() {
                let _ = std::fs::rename(off.join(name), on.join(name));
            }
        }

        let known = plan.off.len();
        let kept = scan(&off).0;
        plan.off.retain(|n| kept.contains(n) || on.join(n).exists());
        if plan.off.len() != known || plan.remove.len() != before {
            let _ = this.save(&plan);
        }
        let (found, stray) = scan(&on);
        // The engine wrapper hands the engine every entry, and a stray file stops pages opening.
        if stray.is_none() {
            for name in &found {
                let _ = wire_background(&on.join(name)); // as it was, if that fails
            }
            this.running = found;
        }
        this
    }

    /// The newest copy of `name`, which is what the interface describes.
    fn newest(&self, name: &str) -> Option<PathBuf> {
        [self.next_dir(), self.on_dir(), self.off_dir()]
            .into_iter()
            .map(|d| d.join(name))
            .find(|d| d.join("manifest.json").is_file())
    }

    fn item(&self, name: String, plan: &Plan) -> Option<Item> {
        let dir = self.newest(&name)?;
        let m = crx::read_json(&dir.join("manifest.json")).unwrap_or(Value::Null);
        let text = |key: &str, max: usize| -> String {
            let t = m[key].as_str().unwrap_or("");
            message(&dir, &m, t).chars().take(max).collect()
        };
        let mut sites = strings(&m["host_permissions"]);
        for script in m["content_scripts"].as_array().into_iter().flatten() {
            sites.extend(strings(&script["matches"]));
        }
        sites.sort();
        sites.dedup();
        let title = text("name", 80);
        let running = self.running.contains(&name);
        let on = !plan.off.contains(&name);
        Some(Item {
            title: if title.is_empty() {
                name.clone()
            } else {
                title
            },
            version: text("version", 40),
            description: text("description", 300),
            icon: icon(&dir, &m),
            permissions: strings(&m["permissions"]),
            sites,
            popup: self.page(&name, "popup").is_some(),
            options: self.page(&name, "options").is_some(),
            from_store: crx::valid_id(&name),
            waiting: on != running || self.next_dir().join(&name).exists(),
            on,
            running,
            name,
        })
    }

    fn info(&self) -> Info {
        let plan = self.plan();
        let (mut names, stray) = scan(&self.on_dir());
        names.extend(scan(&self.off_dir()).0);
        names.extend(scan(&self.next_dir()).0);
        let mut items: Vec<Item> = names
            .into_iter()
            .filter(|n| !plan.remove.contains(n))
            .filter_map(|n| self.item(n, &plan))
            .collect();
        items.sort_by_key(|i| i.title.to_lowercase());
        let leaving = plan.remove.iter().any(|n| self.running.contains(n));
        Info {
            folder: self.on_dir().display().to_string(),
            waiting: leaving || items.iter().any(|i| i.waiting && (i.on || i.running)),
            items,
            stray,
        }
    }

    /// The address of a running extension's own page.
    fn page(&self, name: &str, which: &str) -> Option<url::Url> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        if !self.running.contains(name) {
            return None;
        }
        let m = crx::read_json(&self.on_dir().join(name).join("manifest.json"))?;
        // Without a key the engine makes the id up from the folder's address.
        let id = crx::id_of_key(&STANDARD.decode(m["key"].as_str()?).ok()?);
        let path = match which {
            "popup" => m["action"]["default_popup"].as_str(),
            "options" => m["options_ui"]["page"]
                .as_str()
                .or_else(|| m["options_page"].as_str()),
            _ => None,
        }?;
        let base = url::Url::parse(&format!("chrome-extension://{id}/")).ok()?;
        let page = base.join(path).ok()?;
        (page.scheme() == base.scheme() && page.host_str() == base.host_str()).then_some(page)
    }

    /// Puts a downloaded package in line for the next start. A new one arrives turned off, so what
    /// it may do can be read before it does anything.
    fn add(&self, package: &[u8], id: &str) -> Result<(), String> {
        let _one = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        let (part, next) = (self.data.join("extensions-part"), self.next_dir().join(id));
        let step = || -> Result<(), String> {
            remove_dir(&part).map_err(|e| e.to_string())?;
            crx::unpack(package, id, &part)?;
            let mut plan = self.plan();
            let known = self.newest(id).is_some() && !plan.remove.contains(id);
            plan.remove.remove(id);
            if !known {
                plan.off.insert(id.to_string());
            }
            self.save(&plan)?;
            std::fs::create_dir_all(self.next_dir()).map_err(|e| e.to_string())?;
            remove_dir(&next).map_err(|e| e.to_string())?;
            std::fs::rename(&part, &next).map_err(|e| e.to_string())
        };
        let done = step();
        if done.is_err() {
            let _ = remove_dir(&part);
        }
        done
    }

    fn change(&self, name: &str, edit: impl FnOnce(&mut Plan)) -> Result<Info, String> {
        if !valid_name(name) || self.newest(name).is_none() {
            return Err("That extension is not there any more".into());
        }
        {
            let _one = self.busy.lock().unwrap_or_else(|e| e.into_inner());
            let mut plan = self.plan();
            edit(&mut plan);
            self.save(&plan)?;
        }
        Ok(self.info())
    }
}

const SHIM: &str = "threadix-tabs.js";
const WORKER: &str = "threadix-worker.js";

/// An extension's background part has no window of ours to run a script in, so its folder gets one:
/// a worker that runs scripts/extension.js and then the extension's own. It lies beside the original,
/// which finds its other files from there. A new version from the store replaces the whole folder.
fn wire_background(dir: &Path) -> Option<()> {
    let manifest = dir.join("manifest.json");
    let mut m = crx::read_json(&manifest)?;
    let worker = m["background"]["service_worker"].as_str()?.to_string();
    let shim = format!(
        "({})({{ background: true }});\n",
        include_str!("../scripts/extension.js").trim_end()
    );
    let write =
        |to: &Path, text: &str| threadix_storage::fsutil::atomic_write(to, text.as_bytes()).ok();
    let path = worker.trim_start_matches("./").trim_start_matches('/');
    let (folder, file) = match path.rsplit_once('/') {
        Some((folder, file)) => (format!("{folder}/"), file),
        None => (String::new(), path),
    };
    if file == WORKER {
        return write(&dir.join(SHIM), &shim); // done before; the script may be newer
    }
    if path.split('/').any(|p| p == "..") || !dir.join(path).is_file() {
        return None;
    }
    let own = Value::from(format!("./{file}"));
    let text = if m["background"]["type"] == "module" {
        format!("import \"/{SHIM}\";\nimport {own};\n")
    } else {
        format!("importScripts(\"/{SHIM}\");\nimportScripts({own});\n")
    };
    write(&dir.join(SHIM), &shim)?;
    write(&dir.join(format!("{folder}{WORKER}")), &text)?;
    m["background"]["service_worker"] = Value::from(format!("{folder}{WORKER}"));
    write(&manifest, &serde_json::to_string_pretty(&m).ok()?)
}

/// Call before any page view exists.
pub fn init(data: &Path) {
    let _ = STATE.set(Extensions::start(data));
}

/// Every view must agree on whether there are extensions, whichever profile it is in.
pub fn apply(builder: WebviewBuilder<Wry>) -> WebviewBuilder<Wry> {
    builder.browser_extensions_enabled(any())
}

fn any() -> bool {
    STATE.get().is_some_and(|s| !s.running.is_empty())
}

// ---- into the engine -----------------------------------------------------------------------------

/// How long a page waits for them. They load in a fraction of this; a page without them beats none.
const PATIENCE: Duration = Duration::from_secs(5);

/// How many are still loading, by profile. A profile that is listed is never given them again:
/// adding one that is there reloads it, which cuts it off from every page that is open.
#[derive(Default)]
struct Loading {
    left: Mutex<HashMap<String, usize>>,
    done: Condvar,
}

static LOADING: LazyLock<Loading> = LazyLock::new(Loading::default);

impl Loading {
    /// True for the first caller, who then has to load `count`.
    fn claim(&self, profile: &str, count: usize) -> bool {
        let mut left = self.left.lock().unwrap_or_else(|e| e.into_inner());
        if left.contains_key(profile) {
            return false;
        }
        left.insert(profile.into(), count);
        true
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    fn one_done(&self, profile: &str) {
        let mut left = self.left.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = left.get_mut(profile) {
            *n = n.saturating_sub(1);
        }
        self.done.notify_all();
    }
    fn wait(&self, profile: &str, patience: Duration) {
        let left = self.left.lock().unwrap_or_else(|e| e.into_inner());
        drop(
            self.done
                .wait_timeout_while(left, patience, |l| l.get(profile).is_some_and(|n| *n > 0)),
        );
    }
}

/// Is there anything to load into `profile` before its first page?
pub fn wanted(profile: &str) -> bool {
    any()
        && !LOADING
            .left
            .lock()
            .is_ok_and(|left| left.contains_key(profile))
}

/// Loads them into the profile `host` is in, once, and waits until they are there, so that the page
/// that comes next has them from its first moment. Not on the main thread: it does the loading.
pub async fn ready(host: Webview, profile: String) {
    let Some(s) = STATE.get().filter(|_| any()) else {
        return;
    };
    let folders: Vec<PathBuf> = s.running.iter().map(|n| s.on_dir().join(n)).collect();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if LOADING.claim(&profile, folders.len()) {
            engine::add(&host, folders, &profile);
        }
        LOADING.wait(&profile, PATIENCE);
    })
    .await;
}

/// The profile every ordinary tab shares. The interface is in it too, so it can take them before
/// there is a tab.
pub async fn ready_for_tabs(app: &AppHandle) {
    if let Some(ui) = app.get_webview("ui") {
        ready(ui, "tabs".into()).await;
    }
}

/// The private profile is gone when its last page closes, so the next one starts over.
pub fn forget_private(app: &AppHandle, but: &str) {
    if !app
        .webviews()
        .keys()
        .any(|l| l.starts_with("tab-p") && l != but)
    {
        if let Ok(mut left) = LOADING.left.lock() {
            left.remove("private");
        }
    }
}

#[cfg(windows)]
mod engine {
    #![allow(unsafe_code)]
    use super::{PathBuf, Webview, LOADING};
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile7, ICoreWebView2_13},
        ProfileAddBrowserExtensionCompletedHandler,
    };
    use windows_core::{Interface, HSTRING};

    pub(super) fn add(host: &Webview, folders: Vec<PathBuf>, profile: &str) {
        let (count, name) = (folders.len(), profile.to_string());
        let sent = host.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller; every call
            // is on objects the engine hands us.
            let profile = unsafe {
                platform
                    .controller()
                    .CoreWebView2()
                    .and_then(|c| c.cast::<ICoreWebView2_13>())
                    .and_then(|c| c.Profile())
                    .and_then(|p| p.cast::<ICoreWebView2Profile7>())
            };
            for folder in folders {
                let of = name.clone();
                let handler =
                    ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |_, _| {
                        LOADING.one_done(&of);
                        Ok(())
                    }));
                let path = HSTRING::from(folder.as_path());
                // SAFETY: as above; both arguments outlive the call.
                let asked = profile
                    .as_ref()
                    .is_ok_and(|p| unsafe { p.AddBrowserExtension(&path, &handler) }.is_ok());
                if !asked {
                    LOADING.one_done(&name); // nothing will answer
                }
            }
        });
        if sent.is_err() {
            (0..count).for_each(|_| LOADING.one_done(profile));
        }
    }
}

#[cfg(not(windows))]
mod engine {
    use super::{PathBuf, Webview, LOADING};
    pub(super) fn add(_: &Webview, folders: Vec<PathBuf>, profile: &str) {
        folders.iter().for_each(|_| LOADING.one_done(profile));
    }
}

fn state() -> Result<&'static Extensions, String> {
    STATE.get().ok_or_else(|| "Not ready".to_string())
}

/// A running extension's own page, for its window.
pub fn page(name: &str, which: &str) -> Option<url::Url> {
    STATE.get()?.page(name, which)
}

#[cfg(windows)]
fn download(id: &str) -> Result<Vec<u8>, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .https_only(true)
        .tls_config(tls)
        .build()
        .into();
    let engine = tauri::webview_version().unwrap_or_default();
    let version = if engine.is_empty() {
        "140.0.0.0"
    } else {
        &engine
    };
    let mut reply = agent
        .get("https://clients2.google.com/service/update2/crx")
        .query("response", "redirect")
        .query("acceptformat", "crx3")
        .query("prodversion", version)
        .query("x", format!("id={id}&uc"))
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(404) => "The store has no such extension".to_string(),
            _ => "Could not reach the Chrome Web Store. Check your connection.".to_string(),
        })?;
    if reply.status().as_u16() == 204 {
        return Err("The store does not offer that extension for this browser".into());
    }
    reply
        .body_mut()
        .with_config()
        .limit(crx::MAX_PACKAGE)
        .read_to_vec()
        .map_err(|_| "The download stopped before it was finished".to_string())
}

#[cfg(not(windows))]
fn download(_id: &str) -> Result<Vec<u8>, String> {
    let _ = crx::MAX_PACKAGE;
    Err("Extensions can only be added on Windows".into())
}

#[tauri::command]
pub async fn extensions_info() -> Result<Info, String> {
    Ok(state()?.info())
}

/// `from`: the address of its page in the store, or its id.
#[tauri::command]
pub async fn extension_add(from: String) -> Result<Info, String> {
    let id = crx::id_from(&from).ok_or("Paste the address of an extension's page in the store")?;
    let s = state()?;
    tauri::async_runtime::spawn_blocking(move || {
        s.add(&download(&id)?, &id)?;
        Ok(s.info())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn extension_set(name: String, on: bool) -> Result<Info, String> {
    state()?.change(&name, |plan| {
        if on {
            plan.off.remove(&name);
        } else {
            plan.off.insert(name.clone());
        }
    })
}

#[tauri::command]
pub async fn extension_remove(name: String) -> Result<Info, String> {
    state()?.change(&name, |plan| {
        plan.off.remove(&name);
        plan.remove.insert(name.clone());
    })
}

#[tauri::command]
pub fn extensions_open_folder() -> Result<(), String> {
    let folder = state()?.on_dir();
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    tauri_plugin_opener::open_path(folder, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crx::tests::{package, KEY};

    fn put(data: &Path, folder: &str, name: &str, manifest: &str) {
        let d = data.join(folder).join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("manifest.json"), manifest).unwrap();
    }
    fn names(s: &Extensions) -> Vec<&str> {
        s.running.iter().map(String::as_str).collect()
    }
    const M: &str = r#"{"manifest_version":3,"name":"n","version":"1"}"#;

    #[test]
    fn a_stray_file_turns_them_all_off_and_is_named() {
        let d = tempfile::tempdir().unwrap();
        assert!(names(&Extensions::start(d.path())).is_empty());
        put(d.path(), "extensions", "a", M);
        assert_eq!(names(&Extensions::start(d.path())), ["a"]);
        std::fs::write(d.path().join("extensions/notes.txt"), "x").unwrap();
        let s = Extensions::start(d.path());
        assert!(names(&s).is_empty());
        assert_eq!(s.info().stray.as_deref(), Some("notes.txt"));
    }

    #[test]
    fn off_on_and_remove_wait_for_the_next_start() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "extensions", "a", M);
        put(d.path(), "extensions", "b", M);
        let s = Extensions::start(d.path());
        let info = s
            .change("a", |p| {
                p.off.insert("a".into());
            })
            .unwrap();
        assert!(info.waiting && info.items[0].running && !info.items[0].on);
        assert_eq!(names(&s), ["a", "b"]);

        let s = Extensions::start(d.path());
        assert_eq!(names(&s), ["b"]);
        assert!(
            !s.info().waiting,
            "an extension that is simply off needs nothing"
        );
        s.change("a", |p| {
            p.off.remove("a");
        })
        .unwrap();
        let info = s
            .change("b", |p| {
                p.remove.insert("b".into());
            })
            .unwrap();
        assert!(info.waiting);
        assert_eq!(info.items.len(), 1);

        let s = Extensions::start(d.path());
        assert_eq!(names(&s), ["a"]);
        assert!(s.plan().remove.is_empty() && s.plan().off.is_empty());
        assert!(s.change("b", |_| ()).is_err());
        assert!(s.change("../a", |_| ()).is_err());
    }

    #[test]
    fn the_background_part_gets_our_script_first_and_only_once() {
        let d = tempfile::tempdir().unwrap();
        let read = |p: &str| std::fs::read_to_string(d.path().join(p)).unwrap();
        let set = |background: &str| {
            let m = format!(r#"{{"manifest_version":3,"name":"n","version":"1"{background}}}"#);
            std::fs::write(d.path().join("manifest.json"), m).unwrap();
        };
        std::fs::create_dir(d.path().join("js")).unwrap();
        std::fs::write(d.path().join("js/sw.js"), "own").unwrap();

        set(r#","background":{"service_worker":"/js/sw.js"}"#);
        wire_background(d.path()).unwrap();
        let first = (read("manifest.json"), read("js/threadix-worker.js"));
        assert!(first.0.contains("js/threadix-worker.js"));
        assert_eq!(
            first.1,
            "importScripts(\"/threadix-tabs.js\");\nimportScripts(\"./sw.js\");\n"
        );
        assert!(read(SHIM).ends_with("({ background: true });\n"));
        wire_background(d.path()).unwrap();
        assert_eq!(
            first,
            (read("manifest.json"), read("js/threadix-worker.js"))
        );
        assert_eq!(read("js/sw.js"), "own");

        set(r#","background":{"service_worker":"js/sw.js","type":"module"}"#);
        wire_background(d.path()).unwrap();
        assert!(read("js/threadix-worker.js").ends_with("import \"./sw.js\";\n"));

        for odd in [
            "",
            r#","background":{"service_worker":"gone.js"}"#,
            r#","background":{"service_worker":"../x/sw.js"}"#,
        ] {
            set(odd);
            let before = read("manifest.json");
            assert!(wire_background(d.path()).is_none());
            assert_eq!(read("manifest.json"), before);
        }
    }

    #[test]
    fn a_profile_loads_them_once_and_a_page_waits_for_that() {
        let l = Loading::default();
        let soon = Duration::from_millis(20);
        l.wait("tabs", soon); // nothing is loading
        assert!(l.claim("tabs", 2) && !l.claim("tabs", 2) && l.claim("session a", 1));
        l.one_done("tabs");
        let t = std::time::Instant::now();
        l.wait("tabs", soon);
        assert!(t.elapsed() >= soon, "one is still on its way");
        std::thread::scope(|s| {
            s.spawn(|| l.one_done("tabs"));
            l.wait("tabs", Duration::from_secs(20));
        });
        assert!(t.elapsed() < Duration::from_secs(10));
        l.one_done("tabs"); // an answer too many is harmless
        assert!(!l.claim("tabs", 2));
    }

    #[test]
    fn a_download_arrives_off_and_an_update_keeps_its_choice() {
        let d = tempfile::tempdir().unwrap();
        let id = crx::id_of_key(KEY);
        let make = |v: &str| {
            let m = format!(
                r#"{{"manifest_version":3,"name":"__MSG_Title__","version":"{v}","default_locale":"en",
                "action":{{"default_popup":"p/popup.html"}},"options_page":"https://evil.example/",
                "permissions":["storage"],"content_scripts":[{{"matches":["<all_urls>"]}}]}}"#
            );
            package(&[
                ("manifest.json", &m),
                (
                    "_locales/en/messages.json",
                    r#"{"title":{"message":"Hello"}}"#,
                ),
            ])
        };
        let s = Extensions::start(d.path());
        s.add(&make("1"), &id).unwrap();
        let info = s.info();
        assert_eq!(info.items[0].title, "Hello");
        assert_eq!(info.items[0].sites, ["<all_urls>"]);
        assert!(!info.items[0].on && !info.waiting);
        assert!(names(&Extensions::start(d.path())).is_empty());

        let s = Extensions::start(d.path());
        assert!(s.page(&id, "popup").is_none(), "not running yet");
        assert!(
            s.change(&id, |p| {
                p.off.remove(&id);
            })
            .unwrap()
            .waiting
        );
        let s = Extensions::start(d.path());
        assert_eq!(names(&s), [id.as_str()]);
        assert_eq!(
            s.page(&id, "popup").unwrap().as_str(),
            format!("chrome-extension://{id}/p/popup.html")
        );
        assert!(s.page(&id, "options").is_none(), "only its own pages");

        s.add(&make("2"), &id).unwrap();
        assert!(s.info().items[0].on && s.info().waiting);
        let s = Extensions::start(d.path());
        assert_eq!(
            (names(&s), s.info().items[0].version.as_str()),
            (vec![id.as_str()], "2")
        );

        // removed, then added again before the restart: it is new, so it is off
        s.change(&id, |p| {
            p.remove.insert(id.clone());
        })
        .unwrap();
        s.add(&make("3"), &id).unwrap();
        assert!(!s.info().items[0].on);
        let s = Extensions::start(d.path());
        assert!(names(&s).is_empty());
        assert_eq!(s.info().items[0].version, "3");

        assert!(s.add(b"nonsense", &id).is_err());
        assert!(!d.path().join("extensions-part").exists());
        assert_eq!(
            s.info().items[0].version,
            "3",
            "a bad download changes nothing"
        );
    }

    #[test]
    fn a_damaged_manifest_is_listed_by_its_folder() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "extensions", "broken", "{");
        let info = Extensions::start(d.path()).info();
        assert_eq!(info.items[0].title, "broken");
        assert!(!info.items[0].popup);
    }
}
