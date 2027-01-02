//! Keeps an installed copy up to date from this project's own GitHub releases.
//!
//! The interface asks for a check; a newer installer is downloaded in the background, its signature
//! checked, and put in `updates/` in the data folder. It is installed at the NEXT start, before
//! anything is open: an installer closes a running Threadix at once, which would cut off the saving
//! of sign-ins (see `vault::on_run_event`). "Restart to update" is only a quit and a start.
//!
//! Nothing is run unless it carries a signature by the key this copy was built with, over both the
//! file and its version number. So neither the download nor the list it is named in has to be trusted,
//! and an old release can't be passed off as a new one.
//!
//! An installer is tried once. If Threadix is still the old version afterwards, it starts as usual
//! and says so, instead of trying for ever.

use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
};
use tauri::{AppHandle, Manager, RunEvent};

use crate::{crx, portable, single, util};

/// The public half of the signing key, in the form `tauri signer generate` writes it. Given to the
/// build by CI (see docs/RELEASING.md). A copy built without it never updates itself.
const KEY: Option<&str> = option_env!("THREADIX_UPDATE_KEY");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const MAX_INSTALLER: u64 = 300 * 1024 * 1024;

fn key() -> Option<&'static str> {
    KEY.map(str::trim).filter(|k| !k.is_empty())
}

fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo only accepts valid versions")
}

/// `latest.json`, a file of the newest release. Written by scripts/update-manifest.mjs.
#[derive(Deserialize)]
struct Latest {
    version: Version,
    file: String,
    signature: String,
}

/// `updates/update.json`: what lies next to it in `setup.exe`.
#[derive(Serialize, Deserialize, Clone)]
struct Pending {
    version: Version,
    signature: String,
    /// The installer was started. Set before starting it.
    #[serde(default)]
    tried: bool,
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Step {
    /// Nothing asked yet.
    Idle,
    Checking,
    Downloading,
    /// Installed at the next start.
    Ready,
    /// There is a newer one, to be installed by hand.
    Available,
    /// This is the newest.
    Current,
    Failed,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    step: Step,
    /// The newer version, once one is known.
    version: Option<String>,
    percent: u8,
    message: Option<String>,
    /// Where to read about it and download it by hand.
    page: String,
    /// This copy can install an update itself: it was installed, and built with the key.
    automatic: bool,
    /// This start is the first of a version that was installed by an update.
    updated: bool,
}

static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);
static UPDATED: AtomicBool = AtomicBool::new(false);
static RESTART: AtomicBool = AtomicBool::new(false);

fn status() -> std::sync::MutexGuard<'static, Status> {
    STATUS
        .get_or_init(|| {
            Mutex::new(Status {
                step: Step::Idle,
                version: UPDATED
                    .load(Ordering::SeqCst)
                    .then(|| current().to_string()),
                percent: 0,
                message: None,
                page: format!("{REPOSITORY}/releases/latest"),
                automatic: installed() && key().is_some(),
                updated: UPDATED.load(Ordering::SeqCst),
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn tell(app: &AppHandle, change: impl FnOnce(&mut Status)) {
    let now = {
        let mut s = status();
        change(&mut s);
        s.clone()
    };
    util::emit_ui(app, "update://state", now);
}

/// Put there by our installer, which is the only thing an update can replace.
fn installed() -> bool {
    cfg!(windows)
        && !portable::is_portable()
        && std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join("uninstall.exe").is_file()))
            .unwrap_or(false)
}

fn folder(data: &Path) -> PathBuf {
    data.join("updates")
}

/// Is `file` the installer of `version`, signed by the owner of `key`?
fn genuine(key: &str, file: &[u8], signature: &str, version: &Version) -> bool {
    let text = |b64: &str| {
        STANDARD
            .decode(b64.trim())
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    };
    let Some(key) = text(key).and_then(|t| PublicKey::decode(&t).ok()) else {
        return false;
    };
    let Some(signature) = text(signature).and_then(|t| Signature::decode(&t).ok()) else {
        return false;
    };
    // The comment is signed too, which is what ties the file to its version.
    key.verify(file, &signature, false).is_ok()
        && signature
            .trusted_comment()
            .split('\t')
            .any(|part| part.strip_prefix("version:") == Some(version.to_string().as_str()))
}

/// The address of the installer. Everything but the version and the file's name is fixed.
fn address(latest: &Latest) -> Option<String> {
    let plain = latest
        .file
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b));
    (plain && latest.file.ends_with("-setup.exe")).then(|| {
        format!(
            "{REPOSITORY}/releases/download/v{}/{}",
            latest.version, latest.file
        )
    })
}

// ---- on disk ------------------------------------------------------------------------------------

fn pending(dir: &Path) -> Option<Pending> {
    crx::read_json(&dir.join("update.json")).and_then(|v| serde_json::from_value(v).ok())
}

fn write_pending(dir: &Path, p: &Pending) -> Result<(), String> {
    let text = serde_json::to_vec(p).map_err(|e| e.to_string())?;
    threadix_storage::fsutil::atomic_write(&dir.join("update.json"), &text)
        .map_err(|e| e.to_string())
}

/// The installer first, then the note that it is there: one without the other is never used.
fn keep(dir: &Path, file: &[u8], latest: &Latest) -> Result<(), String> {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("setup.exe"), file).map_err(|e| e.to_string())?;
    write_pending(
        dir,
        &Pending {
            version: latest.version.clone(),
            signature: latest.signature.clone(),
            tried: false,
        },
    )
}

#[derive(Debug, PartialEq)]
enum AtStart {
    Nothing,
    /// The last start installed this version.
    JustUpdated,
    Install(PathBuf),
}

/// Empties the folder. The note goes first, so that what is left without it is never used or told
/// about again. False: the installer is still there, as Windows keeps a program that is running.
fn clean_up(dir: &Path) -> bool {
    let _ = fs::remove_file(dir.join("update.json"));
    let _ = fs::remove_dir_all(dir);
    !dir.exists()
}

/// The installer starts Threadix as the last thing it does, so it is still running at that moment.
fn clean_up_later(dir: PathBuf) {
    std::thread::spawn(move || {
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            // a note: a newer one was downloaded in the meantime
            if pending(&dir).is_some() || clean_up(&dir) {
                return;
            }
        }
    });
}

fn at_start(dir: &Path, key: &str, current: &Version) -> AtStart {
    let Some(mut p) = pending(dir) else {
        clean_up(dir); // left from before
        return AtStart::Nothing;
    };
    if p.version <= *current {
        clean_up(dir);
        return if p.tried && p.version == *current {
            AtStart::JustUpdated
        } else {
            AtStart::Nothing
        };
    }
    let setup = dir.join("setup.exe");
    if p.tried {
        // It did not work. The note stays, so the same one is not downloaded again.
        let _ = fs::remove_file(setup);
        return AtStart::Nothing;
    }
    // checked again: it has been lying on the disk since
    if !fs::read(&setup).is_ok_and(|file| genuine(key, &file, &p.signature, &p.version)) {
        let _ = fs::remove_dir_all(dir);
        return AtStart::Nothing;
    }
    p.tried = true;
    if write_pending(dir, &p).is_err() {
        return AtStart::Nothing; // it could be tried for ever
    }
    AtStart::Install(setup)
}

/// Call once this copy has the data folder to itself, before anything is opened. True: an installer
/// is running and will start Threadix again, so quit at once.
pub fn install_waiting() -> bool {
    let (Some(key), Some(data)) = (key(), single::data_dir()) else {
        return false;
    };
    if !installed() {
        return false;
    }
    // A link was clicked somewhere: open it now, update another time.
    if single::has_links() {
        return false;
    }
    let dir = folder(&data);
    let found = at_start(&dir, key, &current());
    if dir.exists() && pending(&dir).is_none() {
        clean_up_later(dir);
    }
    match found {
        AtStart::Nothing => false,
        AtStart::JustUpdated => {
            UPDATED.store(true, Ordering::SeqCst);
            false
        }
        // /P: only a progress bar. /R: start Threadix afterwards.
        AtStart::Install(setup) => std::process::Command::new(setup)
            .args(["/P", "/UPDATE", "/R"])
            .spawn()
            .is_ok(),
    }
}

// ---- over the network ---------------------------------------------------------------------------

const UNREACHABLE: &str = "Could not reach GitHub to look for updates";

/// None: there is no such file. `progress` is given whole percents.
#[cfg(windows)]
fn fetch(url: &str, most: u64, mut progress: impl FnMut(u8)) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_global(Some(std::time::Duration::from_secs(30 * 60)))
        .https_only(true)
        .tls_config(tls)
        .build()
        .into();
    let mut reply = match agent.get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(_) => return Err(UNREACHABLE.into()),
    };
    let total = reply.body().content_length().unwrap_or(0);
    let mut from = reply.body_mut().with_config().limit(most).reader();
    let (mut file, mut part, mut shown) = (Vec::new(), vec![0u8; 64 * 1024], 0u8);
    loop {
        match from.read(&mut part) {
            Ok(0) => break,
            Ok(n) => file.extend_from_slice(&part[..n]),
            Err(_) => return Err("The download stopped before it was finished".into()),
        }
        let now = (file.len() as u64 * 100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100) as u8;
        if now != shown {
            shown = now;
            progress(now);
        }
    }
    Ok(Some(file))
}

#[cfg(not(windows))]
fn fetch(_url: &str, _most: u64, _progress: impl FnMut(u8)) -> Result<Option<Vec<u8>>, String> {
    Err(UNREACHABLE.into())
}

/// What to do about the newest release.
#[derive(Debug, PartialEq)]
enum Next {
    Current,
    /// Downloaded and checked already.
    Ready,
    /// Not for this copy to install; and why, if it was tried.
    ByHand(Option<String>),
    Download,
}

fn next(latest: &Latest, current: &Version, automatic: bool, waiting: Option<&Pending>) -> Next {
    if latest.version <= *current {
        return Next::Current;
    }
    if !automatic {
        return Next::ByHand(None);
    }
    match waiting {
        Some(p) if p.version == latest.version && p.tried => Next::ByHand(Some(format!(
            "Threadix {} could not be installed by itself",
            p.version
        ))),
        Some(p) if p.version == latest.version => Next::Ready,
        _ => Next::Download,
    }
}

fn look(app: &AppHandle) -> Result<(), String> {
    let list = format!("{REPOSITORY}/releases/latest/download/latest.json");
    // no release yet, or one from before there were updates
    let Some(text) = fetch(&list, 64 * 1024, |_| {})? else {
        tell(app, |s| (s.step, s.version) = (Step::Current, None));
        return Ok(());
    };
    let latest: Latest =
        serde_json::from_slice(&text).map_err(|_| "The list of updates is damaged".to_string())?;
    let dir = single::data_dir()
        .map(|d| folder(&d))
        .ok_or("no data folder")?;
    let automatic = status().automatic;
    let version = latest.version.to_string();
    match next(&latest, &current(), automatic, pending(&dir).as_ref()) {
        Next::Current => tell(app, |s| (s.step, s.version) = (Step::Current, None)),
        Next::Ready => tell(app, |s| {
            (s.step, s.version) = (Step::Ready, Some(version));
        }),
        Next::ByHand(why) => tell(app, |s| {
            (s.step, s.version, s.message) = (Step::Available, Some(version), why);
        }),
        Next::Download => {
            let (key, url) = key()
                .zip(address(&latest))
                .ok_or("The list of updates is damaged")?;
            tell(app, |s| {
                (s.step, s.version, s.percent) = (Step::Downloading, Some(version), 0);
            });
            let file = fetch(&url, MAX_INSTALLER, |p| tell(app, |s| s.percent = p))?
                .ok_or("The update is missing from its release")?;
            if !genuine(key, &file, &latest.signature, &latest.version) {
                return Err("The update was not signed by Threadix, so it was thrown away".into());
            }
            keep(&dir, &file, &latest)
                .map_err(|e| format!("The update could not be saved: {e}"))?;
            tell(app, |s| s.step = Step::Ready);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn update_status() -> Status {
    status().clone()
}

/// Looks for a newer version and, where this copy can install it, downloads it. Answers at once;
/// what happens is told with `update://state`. Asking again while it runs changes nothing.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<(), String> {
    if status().step == Step::Ready || BUSY.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    tell(&app, |s| (s.step, s.message) = (Step::Checking, None));
    std::thread::spawn(move || {
        if let Err(e) = look(&app) {
            tell(&app, |s| (s.step, s.message) = (Step::Failed, Some(e)));
        }
        BUSY.store(false, Ordering::SeqCst);
    });
    Ok(())
}

/// Quits, saving everything as usual, and starts again, which installs the update.
#[tauri::command]
pub async fn update_restart(app: AppHandle) -> Result<(), String> {
    if status().step != Step::Ready {
        return Err("There is no update to install".into());
    }
    RESTART.store(true, Ordering::SeqCst);
    if let Some(w) = app.get_window("main") {
        let _ = w.hide();
    }
    app.exit(0);
    Ok(())
}

/// Last of all: the new copy waits for this one to let go of the data folder (see `single`).
pub fn on_run_event(event: &RunEvent) {
    if matches!(event, RunEvent::Exit) && RESTART.swap(false, Ordering::SeqCst) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
