//! T02: the PIN or passphrase lock.
//!
//! * `security/lock.rs` is the lock itself (Argon2id key wrap and lockout from `threadix-security`).
//! * `security/gate.rs` says what may run while locked and remembers which page views were showing.
//! * This file connects them to Tauri: the five `security_*` commands, the invoke gate that makes
//!   every other command fail with `"locked"`, and hiding the page views while locked.
//!
//! The files in the data folder are encrypted with a key that only an unlock provides (see
//! `persist.rs` and `vault.rs`); locking drops it.
//!
//! For other threads: `lock(app, Reason::Idle)` locks (T7 auto-lock), `Security::on_lock` runs a
//! callback just before the key is dropped, and `Security::with_key` lends the vault key (T5).

mod gate;
mod lock;

pub use lock::Status;

use serde::Serialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::Duration,
};
use tauri::{
    ipc::{Invoke, InvokeBody},
    AppHandle, Manager, Runtime,
};
use threadix_security::{
    keystore::{random_secret, VaultKey},
    secret::KdfParams,
};
use threadix_storage::fsutil::atomic_write;
use zeroize::Zeroizing;

use crate::{overlay, util};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    User,
    Idle,
}

/// With no password the secret is 256 random bits kept beside the data, so a slow derivation
/// would protect nothing and only delay the start.
const LIGHT: KdfParams = KdfParams {
    m_cost_kib: 1024,
    t_cost: 1,
    p_cost: 1,
};

/// Holds that random secret. It exists only while no password is set: the data is then NOT
/// protected from anyone who can read the folder.
const OPEN_KEY: &str = "open.key";

/// The lock file. Without it the data cannot be opened.
pub const CONFIG: &str = "config.json";

type Hook = Box<dyn Fn(Reason) + Send + Sync>;
type UnlockHook = Box<dyn Fn() + Send + Sync>;

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not turn the lock screen into a second failure.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Security {
    /// `Err` means the lock file is damaged: the app stays locked and the file is never rewritten.
    lock: Mutex<Result<lock::Lock, String>>,
    /// Mirror of "a key is held", readable by the gate without waiting for a slow unlock.
    unlocked: AtomicBool,
    open_key: PathBuf,
    /// The derivation cost for a password the person chooses.
    strong: KdfParams,
    views: Mutex<gate::Views>,
    hooks: Mutex<Vec<Hook>>,
    unlock_hooks: Mutex<Vec<UnlockHook>>,
    /// Held for the whole of a lock or unlock, so one can never land in the middle of the other.
    transition: Mutex<()>,
}

impl Security {
    /// Reads `config.json` in `dir`. Always starts locked.
    pub fn open(dir: &Path) -> Self {
        let lock = if crate::vault::left_unguarded() {
            Err(
                "The lock file (config.json) is missing, and the sign-ins it guarded could not be \
                 removed. Close other programs or restart the computer, then open Threadix again."
                    .to_string(),
            )
        } else {
            lock::Lock::open(dir.join(CONFIG))
        };
        Self::from(lock, dir, KdfParams::default())
    }

    fn from(lock: Result<lock::Lock, String>, dir: &Path, strong: KdfParams) -> Self {
        Self {
            open_key: dir.join(OPEN_KEY),
            strong,
            lock: Mutex::new(lock),
            unlocked: AtomicBool::new(false),
            views: Mutex::default(),
            hooks: Mutex::default(),
            unlock_hooks: Mutex::default(),
            transition: Mutex::default(),
        }
    }

    pub fn is_unlocked(&self) -> bool {
        self.unlocked.load(Ordering::Acquire)
    }

    pub fn status(&self) -> Result<Status, String> {
        let mut status = guard(&self.lock)
            .as_ref()
            .map(|l| l.status(lock::now_secs()))
            .map_err(Clone::clone)?;
        status.protected &= !self.open_key.exists();
        Ok(status)
    }

    pub fn has_password(&self) -> bool {
        self.status().is_ok_and(|s| s.protected)
    }

    fn set_kdf(&self, kdf: KdfParams) {
        if let Ok(l) = guard(&self.lock).as_mut() {
            l.set_kdf(kdf);
        }
    }

    fn write_open_key(&self) -> Result<String, String> {
        let secret = random_secret().map_err(|e| e.to_string())?;
        atomic_write(&self.open_key, secret.as_bytes()).map_err(|e| e.to_string())?;
        Ok(secret)
    }

    /// At start: with no password set (a first run included), opens the app by itself.
    pub fn open_without_password(&self) -> Result<(), String> {
        let configured = self.status()?.configured;
        if !configured {
            let secret = Zeroizing::new(self.write_open_key()?);
            self.set_kdf(LIGHT);
            let done = self.setup(&secret);
            self.set_kdf(self.strong);
            return done.map(|_| ());
        }
        let secret = match std::fs::read_to_string(&self.open_key) {
            Ok(s) => Zeroizing::new(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        // Only a key that is known to open nothing makes way for the password: one left over from an
        // interrupted change of password. Any other failure keeps it, as it may be the only key. It
        // is moved, not deleted, for the same reason.
        if !self.with(|l| l.open_with_random(secret.trim()))? {
            let _ = std::fs::rename(&self.open_key, self.open_key.with_extension("key.stale"));
        }
        Ok(())
    }

    fn with<T>(&self, f: impl FnOnce(&mut lock::Lock) -> Result<T, String>) -> Result<T, String> {
        let _turn = guard(&self.transition);
        let was_unlocked = self.is_unlocked();
        let out = {
            let mut g = guard(&self.lock);
            let l = g.as_mut().map_err(|e| e.clone())?;
            let out = f(l)?;
            self.unlocked.store(l.is_unlocked(), Ordering::Release);
            out
        };
        if !was_unlocked && self.is_unlocked() {
            for hook in guard(&self.unlock_hooks).iter() {
                hook();
            }
        }
        Ok(out)
    }

    pub fn setup(&self, secret: &str) -> Result<Status, String> {
        self.with(|l| l.setup(secret, lock::now_secs()))
    }

    pub fn unlock(&self, secret: &str) -> Result<Status, String> {
        self.with(|l| l.unlock(secret, lock::now_secs()))
    }

    fn rewrap(&self, old: &str, new: &str) -> Result<(), String> {
        self.with(|l| l.change_secret(old, new, lock::now_secs()))
    }

    /// Changes the password. An empty `old` sets the first one, an empty `new` removes it.
    /// The key file is written before the data is re-wrapped to it, and removed after the data
    /// is re-wrapped away from it, so an interruption never leaves the data unopenable.
    pub fn change_secret(&self, old: &str, new: &str) -> Result<(), String> {
        let protected = self.has_password();
        if new.is_empty() {
            if !protected {
                return Ok(());
            }
            let random = Zeroizing::new(self.write_open_key()?);
            self.set_kdf(LIGHT);
            let done = self.rewrap(old, &random);
            self.set_kdf(self.strong);
            if done.is_err() {
                let _ = std::fs::remove_file(&self.open_key);
            }
            return done;
        }
        if protected {
            return self.rewrap(old, new);
        }
        let random =
            Zeroizing::new(std::fs::read_to_string(&self.open_key).map_err(|e| e.to_string())?);
        self.rewrap(random.trim(), new)?;
        std::fs::remove_file(&self.open_key).map_err(|e| e.to_string())
    }

    /// Closes the gate, runs the `on_lock` callbacks while the key is still held, then drops the
    /// key. Returns false if it was already locked.
    pub fn lock(&self, reason: Reason) -> bool {
        let _turn = guard(&self.transition);
        if !self.unlocked.swap(false, Ordering::AcqRel) {
            return false;
        }
        for hook in guard(&self.hooks).iter() {
            hook(reason);
        }
        if let Ok(l) = guard(&self.lock).as_mut() {
            l.lock();
        }
        true
    }

    /// For T5 and T7. Runs before the key is dropped; `with_key` still works inside it.
    pub fn on_lock(&self, hook: impl Fn(Reason) + Send + Sync + 'static) {
        guard(&self.hooks).push(Box::new(hook));
    }

    /// Runs `hook` each time the app goes from locked to unlocked (first setup included).
    /// The hook holds up the unlock, so it hands slow work to another thread, and it must not
    /// call `setup`, `unlock`, `lock` or `change_secret`.
    pub fn on_unlock(&self, hook: impl Fn() + Send + Sync + 'static) {
        guard(&self.unlock_hooks).push(Box::new(hook));
    }

    /// Lends the vault key. `None` while locked. Don't call this from inside `with_key`.
    pub fn with_key<T>(&self, f: impl FnOnce(&VaultKey) -> T) -> Option<T> {
        guard(&self.lock).as_ref().ok().and_then(|l| l.key().map(f))
    }

    fn observe(&self, command: &str, payload: &serde_json::Value) {
        guard(&self.views).observe(command, payload);
    }

    /// Every page view the interface has told us about, and whether it is meant to be on screen.
    pub fn view_states(&self) -> Vec<(String, bool)> {
        guard(&self.views).states()
    }

    /// For a page closed by the backend, so an unlock does not try to show it.
    pub fn forget_view(&self, label: &str) {
        guard(&self.views).remove(label);
    }

    fn views_to_restore(&self) -> Vec<String> {
        guard(&self.views).visible()
    }
}

// ---- windows ------------------------------------------------------------------------------

/// Hide the popout and every page view. Native views paint above the interface, so this is what
/// makes the lock screen visible at all.
fn hide_everything(app: &AppHandle) {
    overlay::hide(app, false);
    crate::extension_window::close_all(app);
    crate::views::lock_cleanup(app); // developer tools and sign-in popups (T08)
    for (label, wv) in app.webviews() {
        if util::is_content_label(&label) {
            wv.close_devtools(); // no-op on Windows, see HANDOFF
            let _ = wv.hide();
        }
    }
}

fn show_again(app: &AppHandle) {
    let Some(sec) = app.try_state::<Security>() else {
        return;
    };
    crate::views::silence(app, false);
    for label in sec.views_to_restore() {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.show();
        }
    }
    if let Some(ui) = app.get_webview("ui") {
        let _ = ui.set_focus();
    }
}

/// Lock now. Safe to call from any thread, any number of times.
pub fn lock(app: &AppHandle, reason: Reason) -> Result<(), String> {
    let sec = app.try_state::<Security>().ok_or("security is not ready")?;
    sec.lock(reason);
    if sec.is_unlocked() {
        // Someone unlocked again while the lock hooks were finishing.
        return Ok(());
    }
    hide_everything(app);
    util::emit_ui(app, "security://locked", json!({ "reason": reason }));
    // A page view that was still being created when the lock happened appears a moment later.
    // Hiding is cheap, so sweep a few times; stop as soon as someone unlocks.
    let app = app.clone();
    std::thread::spawn(move || {
        for ms in [150u64, 500, 1500] {
            std::thread::sleep(Duration::from_millis(ms));
            match app.try_state::<Security>() {
                Some(s) if !s.is_unlocked() => hide_everything(&app),
                _ => return,
            }
        }
    });
    Ok(())
}

// ---- the gate -----------------------------------------------------------------------------

/// Wrap the app's invoke handler. While locked (and before the lock state exists) every command
/// except the contract's exceptions is rejected with `"locked"`. Fails closed.
pub fn gate<R: Runtime>(
    inner: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke: Invoke<R>| {
        let app = invoke.message.webview_ref().app_handle().clone();
        let sec = app.try_state::<Security>();
        if sec.as_ref().is_some_and(|s| s.is_unlocked()) {
            if let (Some(s), InvokeBody::Json(v)) = (sec, invoke.message.payload()) {
                s.observe(invoke.message.command(), v);
            }
        } else if !gate::allowed_while_locked(invoke.message.command()) {
            invoke.resolver.reject("locked");
            return true;
        }
        inner(invoke)
    }
}

// ---- commands -----------------------------------------------------------------------------

fn state(app: &AppHandle) -> Result<tauri::State<'_, Security>, String> {
    app.try_state::<Security>()
        .ok_or_else(|| "security is not ready".to_string())
}

/// Key derivation takes a moment by design, so it never runs on the async threads.
async fn blocking<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&Security) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<T, String> {
        let s = state(&app)?;
        f(&s)
    })
    .await
    .map_err(|_| "internal error".to_string())?
}

#[tauri::command]
pub async fn security_status(app: AppHandle) -> Result<Status, String> {
    state(&app)?.status()
}

#[tauri::command]
pub async fn security_setup(app: AppHandle, secret: String) -> Result<Status, String> {
    let secret = Zeroizing::new(secret);
    let status = blocking(&app, move |s| s.setup(&secret)).await?;
    show_again(&app);
    Ok(status)
}

#[tauri::command]
pub async fn security_unlock(app: AppHandle, secret: String) -> Result<Status, String> {
    let secret = Zeroizing::new(secret);
    let status = blocking(&app, move |s| s.unlock(&secret)).await?;
    show_again(&app);
    Ok(status)
}

#[tauri::command]
pub async fn security_lock(app: AppHandle) -> Result<(), String> {
    if !state(&app)?.has_password() {
        return Err("No PIN or passphrase has been set up yet.".into());
    }
    lock(&app, Reason::User)
}

#[tauri::command]
pub async fn security_change_secret(
    app: AppHandle,
    old: String,
    new: String,
) -> Result<(), String> {
    let (old, new) = (Zeroizing::new(old), Zeroizing::new(new));
    blocking(&app, move |s| {
        if !s.is_unlocked() {
            return Err("locked".into());
        }
        s.change_secret(&old, &new)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, Arc};
    use threadix_security::secret::KdfParams;

    fn fast() -> KdfParams {
        KdfParams {
            m_cost_kib: 64,
            t_cost: 1,
            p_cost: 1,
        }
    }
    fn open(dir: &Path) -> Security {
        Security::from(
            lock::Lock::open_with(dir.join("config.json"), fast()),
            dir,
            fast(),
        )
    }

    #[test]
    fn a_passing_problem_does_not_throw_the_only_key_away() {
        let d = tempfile::tempdir().unwrap();
        open(d.path()).open_without_password().unwrap();
        let key = d.path().join("open.key");
        let secret = std::fs::read_to_string(&key).unwrap();

        // the lock file cannot be written (a full disk, a virus scanner): it opens all the same
        let blocker = d.path().join("config.json.tmp");
        std::fs::create_dir(&blocker).unwrap();
        let s = open(d.path());
        s.open_without_password().unwrap();
        assert!(s.is_unlocked());
        assert_eq!(std::fs::read_to_string(&key).unwrap(), secret);
        std::fs::remove_dir(&blocker).unwrap();

        // a key that opens nothing makes way for the password, but is kept
        std::fs::write(&key, "left over").unwrap();
        let s = open(d.path());
        s.open_without_password().unwrap();
        assert!(!s.is_unlocked());
        assert!(!key.exists());
        assert!(d.path().join("open.key.stale").exists());
    }

    #[test]
    fn the_gate_flag_follows_setup_lock_and_unlock() {
        let d = tempfile::tempdir().unwrap();
        let s = open(d.path());
        assert!(!s.is_unlocked(), "closed until someone sets a secret");
        s.setup("123456").unwrap();
        assert!(s.is_unlocked());
        assert!(s.lock(Reason::User));
        assert!(!s.is_unlocked());
        assert!(!s.lock(Reason::User), "already locked");
        assert!(s.unlock("000000").is_err());
        assert!(!s.is_unlocked(), "a wrong secret opens nothing");
        s.unlock("123456").unwrap();
        assert!(s.is_unlocked());
    }

    #[test]
    fn a_restart_is_locked_and_keeps_the_delay() {
        let d = tempfile::tempdir().unwrap();
        {
            let s = open(d.path());
            s.setup("123456").unwrap();
            s.lock(Reason::User);
            for _ in 0..5 {
                let _ = s.unlock("000000");
            }
        }
        let s = open(d.path());
        assert!(!s.is_unlocked());
        let st = s.status().unwrap();
        assert_eq!(st.failed_attempts, 5);
        assert!(st.retry_after_secs.is_some_and(|n| n > 0 && n <= 30));
        assert!(s.unlock("123456").unwrap_err().starts_with("Too many"));
        assert!(!s.is_unlocked());
    }

    #[test]
    fn changing_the_secret_needs_the_app_unlocked() {
        let d = tempfile::tempdir().unwrap();
        let s = open(d.path());
        s.setup("123456").unwrap();
        s.change_secret("123456", "654321").unwrap();
        s.lock(Reason::User);
        assert!(s.change_secret("654321", "111111").is_err());
        s.unlock("654321").unwrap();
    }

    #[test]
    fn hooks_run_once_per_lock_with_the_key_still_available() {
        let d = tempfile::tempdir().unwrap();
        let s = Arc::new(open(d.path()));
        s.setup("123456").unwrap();
        let seen = Arc::new(AtomicUsize::new(0));
        let (s2, seen2) = (s.clone(), seen.clone());
        s.on_lock(move |reason| {
            assert_eq!(reason, Reason::Idle);
            assert!(
                s2.with_key(|k| k.as_bytes().len()).is_some(),
                "key still held"
            );
            seen2.fetch_add(1, Ordering::SeqCst);
        });
        assert!(s.with_key(|k| k.as_bytes().len()).is_some());
        s.lock(Reason::Idle);
        s.lock(Reason::Idle);
        assert_eq!(seen.load(Ordering::SeqCst), 1);
        assert!(s.with_key(|_| ()).is_none(), "no key while locked");
    }

    #[test]
    fn an_unlock_during_a_lock_cannot_leave_the_gate_open_without_a_key() {
        let d = tempfile::tempdir().unwrap();
        let s = Arc::new(open(d.path()));
        s.setup("123456").unwrap();
        let (started, locking_has_started) = std::sync::mpsc::channel();
        s.on_lock(move |_| {
            let _ = started.send(());
            std::thread::sleep(Duration::from_millis(200));
        });
        let other = s.clone();
        let locking = std::thread::spawn(move || other.lock(Reason::Idle));
        locking_has_started.recv().unwrap();
        s.unlock("123456").unwrap();
        locking.join().unwrap();
        assert_eq!(
            s.is_unlocked(),
            s.with_key(|_| ()).is_some(),
            "the gate and the key must agree"
        );
    }

    #[test]
    fn unlock_hooks_run_only_when_the_app_goes_from_locked_to_unlocked() {
        let d = tempfile::tempdir().unwrap();
        let s = Arc::new(open(d.path()));
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = runs.clone();
        s.on_unlock(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        s.setup("123456").unwrap();
        assert_eq!(runs.load(Ordering::SeqCst), 1, "first setup");
        s.unlock("123456").unwrap();
        s.change_secret("123456", "654321").unwrap();
        assert_eq!(runs.load(Ordering::SeqCst), 1, "already unlocked");
        s.lock(Reason::User);
        assert!(s.unlock("000000").is_err() || !s.is_unlocked());
        assert_eq!(runs.load(Ordering::SeqCst), 1, "a wrong secret");
        s.unlock("654321").unwrap();
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_damaged_lock_file_keeps_everything_shut() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.json");
        std::fs::write(&p, b"{ nope").unwrap();
        let s = Security::open(d.path());
        assert!(s.status().unwrap_err().contains("damaged"));
        assert!(s.setup("123456").unwrap_err().contains("damaged"));
        assert!(s.unlock("123456").is_err());
        assert!(!s.is_unlocked());
        assert_eq!(std::fs::read(&p).unwrap(), b"{ nope", "never overwritten");
    }

    #[test]
    fn the_password_is_optional_and_can_be_added_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let key = {
            let s = open(d.path());
            s.open_without_password().unwrap();
            assert!(s.is_unlocked() && !s.has_password());
            s.with_key(|k| k.as_bytes().to_vec()).unwrap()
        };
        let same = |s: &Security| s.with_key(|k| k.as_bytes().to_vec()).unwrap() == key;

        // the next start opens by itself, with the same key
        let s = open(d.path());
        s.open_without_password().unwrap();
        assert!(same(&s));

        s.change_secret("", "123456").unwrap();
        assert!(s.has_password() && !d.path().join(OPEN_KEY).exists());
        let s = open(d.path());
        s.open_without_password().unwrap();
        assert!(!s.is_unlocked(), "a password keeps it shut");
        s.unlock("123456").unwrap();
        assert!(same(&s));

        assert!(s.change_secret("000000", "").is_err());
        assert!(s.has_password(), "a wrong password removes nothing");
        s.change_secret("123456", "").unwrap();
        assert!(!s.has_password());
        let s = open(d.path());
        s.open_without_password().unwrap();
        assert!(same(&s));
    }

    #[test]
    fn a_stale_key_file_does_not_open_a_password() {
        let d = tempfile::tempdir().unwrap();
        open(d.path()).setup("123456").unwrap();
        std::fs::write(d.path().join(OPEN_KEY), "left over").unwrap();
        let s = open(d.path());
        s.open_without_password().unwrap();
        assert!(!s.is_unlocked() && s.has_password());
        assert!(!d.path().join(OPEN_KEY).exists());
    }

    #[test]
    fn restores_only_views_that_were_showing() {
        let d = tempfile::tempdir().unwrap();
        let s = open(d.path());
        s.observe(
            "view_create",
            &json!({"args": {"label": "tab-a", "visible": true}}),
        );
        s.observe(
            "view_layout",
            &json!({"items": [{"label": "tab-a", "visible": false}, {"label": "tab-b", "visible": true}]}),
        );
        assert_eq!(s.views_to_restore(), ["tab-b"]);
    }

    #[test]
    fn status_serialises_as_the_contract_says() {
        let d = tempfile::tempdir().unwrap();
        let s = open(d.path());
        assert_eq!(
            serde_json::to_value(s.status().unwrap()).unwrap(),
            json!({"configured": false, "unlocked": false, "kind": null,
                   "failedAttempts": 0, "retryAfterSecs": null, "protected": false})
        );
        s.setup("correct horse battery").unwrap();
        let v = serde_json::to_value(s.status().unwrap()).unwrap();
        assert_eq!(
            (v["kind"].as_str(), v["unlocked"].as_bool()),
            (Some("passphrase"), Some(true))
        );
        assert_eq!(serde_json::to_value(Reason::Idle).unwrap(), json!("idle"));
    }
}
