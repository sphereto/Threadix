//! Native web views. Every tab and every AI pane is a real child webview of the
//! main window (Tauri multiwebview), positioned over a placeholder the React UI
//! lays out. This is the only way modern sites (claude.ai, chatgpt.com, …) load —
//! they refuse to be iframed.
use serde::Deserialize;
use serde_json::json;
use std::sync::{Arc, Mutex};
use tauri::{
    webview::{PageLoadEvent, WebviewBuilder},
    window::Color,
    AppHandle, LogicalPosition, LogicalSize, Manager, Position, Rect, Size, WebviewUrl,
};
use url::Url;

use crate::watchdog;
use crate::{
    blank_window, content, diag, downloads, navigation, page_keys, permissions,
    persist::guard,
    security,
    store::Store,
    trackers,
    util::{self, is_content_label},
    vault,
    workspace::{self, Target, WorkspaceState},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewCreate {
    label: String,
    url: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    visible: bool,
    /// `"shared"` or `"isolated:<session id>"` (CONTRACT.md, Views). The label decides which
    /// profile a page gets; this only has to agree with it (see `workspace::target_for`).
    #[serde(default)]
    profile: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewRect {
    label: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    visible: bool,
}

/// Puts a page where the interface wants it, shown or hidden.
fn place(wv: &tauri::Webview, x: f64, y: f64, w: f64, h: f64, visible: bool) {
    if visible {
        let _ = wv.set_bounds(Rect {
            position: Position::Logical(LogicalPosition::new(x, y)),
            size: Size::Logical(LogicalSize::new(w.max(1.0), h.max(1.0))),
        });
        let _ = wv.show();
    } else {
        let _ = wv.hide();
    }
}

/// Hides every page. Used when the interface restarts after a crash: it has forgotten which pages
/// exist, so a page that is no longer in its layout would otherwise stay drawn on top. The
/// interface places the pages it wants again, and the others stay hidden until the idle timer
/// unloads them.
#[cfg_attr(not(windows), allow(dead_code))] // only the Windows engine reports a crashed interface
pub fn hide_all(app: &AppHandle) {
    for (label, wv) in app.webviews() {
        if is_content_label(&label) {
            let _ = wv.hide();
        }
    }
}

fn web_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|e| format!("bad url: {e}"))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        "about" if raw == "about:blank" => Ok(url),
        s => Err(format!("unsupported scheme: {s}")),
    }
}

fn page_background(app: &AppHandle) -> Color {
    match app.state::<Store>().string("theme").as_deref() {
        Some("light") => Color(244, 243, 239, 255),
        Some("dim") => Color(18, 19, 23, 255),
        _ => Color(8, 8, 10, 255),
    }
}

/// NOTE: must stay `async` — creating a webview from a sync command deadlocks on Windows.
///
/// A session's page (`pane-iso-<id>`) is created in an engine profile of its own. If that session has
/// saved logins, the page is created on `about:blank`, the logins are put into its profile, and only
/// then does it go to its address, so the very first request already carries them.
#[tauri::command]
pub async fn view_create(app: AppHandle, args: ViewCreate) -> Result<(), String> {
    if !is_content_label(&args.label) {
        return Err("invalid view label".into());
    }
    let target = workspace::target_for(&args.label, args.profile.as_deref())?;
    if let Some(existing) = app.get_webview(&args.label) {
        // The interface asks again after it restarts and believes the page is new: put it where it
        // says, shown or hidden, instead of leaving it wherever it was.
        place(&existing, args.x, args.y, args.w, args.h, args.visible);
        return Ok(());
    }
    let window = app.get_window("main").ok_or("main window missing")?;
    let url = web_url(&args.url)?;
    let label = args.label.clone();

    let mut profile = None;
    let mut priming = false;
    let asker = app.clone();
    // Matches `threadix_storage`'s private tab ids.
    let private = label.starts_with("tab-p");
    if let Target::Isolated(id) = &target {
        // Without this check an old engine would quietly put the page in the shared profile.
        workspace::isolation_available()?;
        // A removed session must not get a profile again.
        let sessions = app
            .try_state::<WorkspaceState>()
            .ok_or("the workspace is not ready")?;
        if !sessions.has_session(id)? {
            return Err("That session no longer exists".into());
        }
        profile = Some(workspace::profile_bytes(id).ok_or("invalid session id")?);
        priming = app
            .try_state::<vault::Vault>()
            .and_then(|v| v.jar(id))
            .is_some_and(|saved| !saved.is_empty());
    }
    // Extensions are in place before a page loads, so it has them from its first moment. A session's
    // profile only exists once its view does, which then starts on a blank page for them too.
    let pool = match &target {
        Target::Isolated(id) => format!("session {id}"),
        _ if private => "private".into(),
        _ => "tabs".into(),
    };
    if pool == "tabs" {
        crate::extensions::ready_for_tabs(&app).await;
    }
    if private {
        crate::extensions::forget_private(&app, &label);
    }
    let blank = priming || crate::extensions::wanted(&pool);
    let first = if blank {
        Url::parse("about:blank").map_err(|e| e.to_string())?
    } else {
        url.clone()
    };
    // The blank page the logins are put in front of is not something the interface should hear about.
    let hide_blank = Arc::new(blank);

    let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(first))
        .initialization_script(content::init_script(&app, &label))
        .background_color(page_background(&app))
        .zoom_hotkeys_enabled(true)
        .additional_browser_args(util::BROWSER_ARGS)
        // the app's own drop handler would take drops away from pages (uploads, moving cards)
        .disable_drag_drop_handler()
        .devtools(true)
        .incognito(private) // the engine's InPrivate mode
        .on_navigation({
            let (app, label, hide_blank) = (app.clone(), label.clone(), hide_blank.clone());
            move |url| match navigation::navigation(url) {
                navigation::Navigation::Allow => {
                    page_keys::set_loading(&label, true);
                    permissions::withdraw(&app, &label); // a question about the page left behind is over
                    if !(*hide_blank && url.as_str() == "about:blank") {
                        util::emit_main(
                            &app,
                            "view://navigated",
                            json!({ "label": label, "url": url.as_str() }),
                        );
                    }
                    true
                }
                // Hand app-protocol links (mailto:, tel:) to the OS, block everything else.
                navigation::Navigation::External => {
                    crate::page_dialogs::ask_external(&asker, &label, url);
                    false
                }
                navigation::Navigation::Block => false,
            }
        })
        .on_page_load({
            let (app, label, hide_blank) = (app.clone(), label.clone(), hide_blank.clone());
            move |_wv, payload| {
                if *hide_blank && payload.url().as_str() == "about:blank" {
                    return;
                }
                // its script answers a little after it appears (content_report); a failed page never does
                page_keys::set_loading(&label, matches!(payload.event(), PageLoadEvent::Started));
                if matches!(payload.event(), PageLoadEvent::Started) {
                    permissions::page_left(&label); // another page is in its place
                }
                if matches!(payload.event(), PageLoadEvent::Finished) {
                    trackers::flush(&app, &label); // the count of blocked requests so far
                }
                util::emit_main(
                    &app,
                    "view://load",
                    json!({
                        "label": label,
                        "url": payload.url().as_str(),
                        "loading": matches!(payload.event(), PageLoadEvent::Started),
                    }),
                );
            }
        })
        .on_document_title_changed({
            let (app, label, hide_blank) = (app.clone(), label.clone(), hide_blank.clone());
            move |_wv, title| {
                if *hide_blank && title == "about:blank" {
                    return;
                }
                let title: String = title.chars().take(300).collect();
                util::emit_main(
                    &app,
                    "view://title",
                    json!({ "label": label, "title": title }),
                );
            }
        })
        .on_new_window({
            let app = app.clone();
            let opener = blank_window::Opener {
                label: label.clone(),
                private,
                profile,
            };
            move |url, features| blank_window::window_for(&app, &opener, &url, features)
        })
        .on_download({
            let app = app.clone();
            // a private download is saved by the engine and not listed by the app
            move |_wv, event| private || downloads::handle(&app, event)
        });
    // Every page, the interface and the popout included, is given the engine's working folder in
    // code: an administrator run ignores the environment variable that names it, and the folders
    // `AppHandle::remove_profile` looks in are the ones given here.
    if let Some(dir) = vault::work_dir() {
        builder = builder.data_directory(dir.to_path_buf());
    }
    if let Some(bytes) = profile {
        builder = builder.profile_identifier(bytes);
    }

    builder = crate::extensions::apply(builder);
    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(args.x, args.y),
            LogicalSize::new(args.w.max(1.0), args.h.max(1.0)),
        )
        .map_err(|e| e.to_string())?;
    watchdog::watch(&app, &webview);
    // Site decisions are saved to disk, so a private page gets the engine's own prompts.
    if !private {
        permissions::attach(&app, &webview); // T08
        crate::page_dialogs::offer_to_save_passwords(&webview);
        crate::download_engine::track(&webview);
    }
    trackers::attach(&app, &webview); // T08
    page_keys::attach(&app, &webview);
    crate::context_menu::attach(&app, &webview); // UI stage 1
    crate::page_dialogs::attach(&app, &webview); // UI stage 2
    crate::load_errors::attach(&app, &webview); // UI stage 3
    crate::find::attach(&app, &webview); // UI stage 4
    close_with_page(&app, &webview);
    if !args.visible {
        let _ = webview.hide();
    }
    stay_hidden_if_locked(&app, &webview)?;
    crate::extensions::ready(webview.clone(), pool).await;
    if let Target::Isolated(id) = &target {
        // Saved logins first (off the main thread: this is an async command), then the address.
        if priming {
            vault::restore_into(&app, &webview, id);
        }
        // Removed while it was being created: do not leave a page, or its data, behind.
        if !app
            .try_state::<WorkspaceState>()
            .is_some_and(|s| s.has_session(id).unwrap_or(false))
        {
            let _ = webview.close();
            return Err("That session no longer exists".into());
        }
    }
    stay_hidden_if_locked(&app, &webview)?; // the steps above can take seconds
    if blank {
        if let Err(e) = webview.navigate(url) {
            // Left in place it would stay blank: the next attempt would find it and stop there.
            let _ = webview.close();
            return Err(e.to_string());
        }
    }
    Ok(())
}

/// The lock may have come while the page was being made, after it had closed or hidden the others.
/// The interface makes it again after the unlock.
fn stay_hidden_if_locked(app: &AppHandle, wv: &tauri::Webview) -> Result<(), String> {
    if app
        .try_state::<security::Security>()
        .is_some_and(|s| s.is_unlocked())
    {
        return Ok(());
    }
    let _ = wv.hide();
    let _ = wv.close();
    Err("locked".into())
}

/// A page that closes itself (`window.close()`, which the engine allows only where a browser would)
/// closes its tab. Without this a dead page would stay in it.
fn close_with_page(app: &AppHandle, wv: &tauri::Webview) {
    #[cfg(windows)]
    close::attach(app, wv);
    #[cfg(not(windows))]
    let _ = (app, wv);
}

#[cfg(windows)]
mod close {
    #![allow(unsafe_code)]
    use serde_json::json;
    use webview2_com::WindowCloseRequestedEventHandler;

    pub(super) fn attach(app: &tauri::AppHandle, wv: &tauri::Webview) {
        let (app, label) = (app.clone(), wv.label().to_string());
        let _ = wv.with_webview(move |platform| {
            let handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                crate::util::emit_main(&app, "view://closed", json!({ "label": label }));
                Ok(())
            }));
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                if let Ok(core) = platform.controller().CoreWebView2() {
                    let mut token = 0i64;
                    let _ = core.add_WindowCloseRequested(&handler, &mut token);
                }
            }
        });
    }
}

/// Apply a whole frame of layout changes in a single IPC round-trip.
#[tauri::command]
pub async fn view_layout(app: AppHandle, items: Vec<ViewRect>) -> Result<(), String> {
    for it in items {
        let Some(wv) = app.get_webview(&it.label) else {
            continue;
        };
        place(&wv, it.x, it.y, it.w, it.h, it.visible);
    }
    Ok(())
}

fn content_view(app: &AppHandle, label: &str) -> Result<tauri::Webview, String> {
    if !is_content_label(label) {
        return Err("invalid view label".into());
    }
    app.get_webview(label)
        .ok_or_else(|| "view not found".to_string())
}

#[tauri::command]
pub async fn view_navigate(app: AppHandle, label: String, url: String) -> Result<(), String> {
    content_view(&app, &label)?
        .navigate(web_url(&url)?)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_reload(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .reload()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_stop(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .eval("window.stop()")
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_history(app: AppHandle, label: String, delta: i32) -> Result<(), String> {
    let d = delta.clamp(-1, 1);
    content_view(&app, &label)?
        .eval(format!("history.go({d})"))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_close(app: AppHandle, label: String) -> Result<(), String> {
    if let Ok(wv) = content_view(&app, &label) {
        permissions::withdraw(&app, &label);
        let _ = wv.close();
    }
    Ok(())
}

/// Close every view whose label starts with `prefix` (all panes of a workstation tab).
#[tauri::command]
pub async fn view_close_prefix(app: AppHandle, prefix: String) -> Result<(), String> {
    if !is_content_label(&prefix) {
        return Err("invalid prefix".into());
    }
    for (label, wv) in app.webviews() {
        if label.starts_with(&prefix) && is_content_label(&label) {
            permissions::withdraw(&app, &label);
            let _ = wv.close();
        }
    }
    Ok(())
}

/// `if_active`: only while Threadix is the window in use, for a focus nobody asked for.
#[tauri::command]
pub async fn view_focus(
    app: AppHandle,
    label: String,
    if_active: Option<bool>,
) -> Result<(), String> {
    if if_active.unwrap_or(false)
        && !app
            .get_window("main")
            .is_some_and(|w| w.is_focused().unwrap_or(false))
    {
        return Ok(());
    }
    if crate::extension_window::needs_keyboard(&app) {
        return Ok(());
    }
    content_view(&app, &label)?
        .set_focus()
        .map_err(|e| e.to_string())
}

/// Silence a page, or let it play again.
#[tauri::command]
pub async fn view_mute(app: AppHandle, label: String, muted: bool) -> Result<(), String> {
    let wv = content_view(&app, &label)?;
    {
        let mut all = guard(&MUTED);
        all.retain(|l| *l != label);
        if muted {
            all.push(label);
        }
    }
    set_muted(&wv, muted);
    Ok(())
}

/// The pages the person muted, so that an unlock gives back the sound of the others only.
static MUTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn set_muted(wv: &tauri::Webview, muted: bool) {
    #[cfg(windows)]
    let _ = mute::set(wv, muted);
    #[cfg(not(windows))]
    let _ = (wv, muted);
}

/// Silence for as long as the app is locked.
pub fn silence(app: &AppHandle, locked: bool) {
    let muted = guard(&MUTED).clone();
    for (label, wv) in app.webviews() {
        if is_content_label(&label) {
            set_muted(&wv, locked || muted.contains(&label));
        }
    }
}

#[cfg(windows)]
mod mute {
    #![allow(unsafe_code)]
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;

    pub(super) fn set(wv: &tauri::Webview, muted: bool) -> tauri::Result<()> {
        wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                if let Ok(core) = platform.controller().CoreWebView2() {
                    if let Ok(core) = core.cast::<ICoreWebView2_8>() {
                        let _ = core.SetIsMuted(muted);
                    }
                }
            }
        })
    }
}

#[tauri::command]
pub async fn view_devtools(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?.open_devtools();
    let mut open = guard(&DEVTOOLS);
    if !open.contains(&label) {
        open.push(label);
    }
    Ok(())
}

/// Pages whose developer tools this app opened. The engine gives no way to close that window on
/// Windows, and it would stay on screen, showing the page, while the app is locked.
static DEVTOOLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Part of the lock: nothing of a page may stay on screen, be heard, or keep watching. Closed are
///
/// * pages that had developer tools open, as the tools go with them,
/// * pages using the camera or microphone, which would go on recording unseen,
/// * private tabs, which the unlock does not bring back (nothing about them is kept),
/// * popups.
///
/// The interface makes the first two again on unlock, as after an unload.
pub fn lock_cleanup(app: &AppHandle) {
    let mut closing: Vec<String> = guard(&DEVTOOLS).drain(..).collect();
    closing.extend(permissions::take_capturing());
    closing.extend(
        app.webviews()
            .into_keys()
            .filter(|l| l.starts_with("tab-p")),
    );
    for label in closing {
        let Some(wv) = app.get_webview(&label) else {
            continue;
        };
        if wv.close().is_ok() {
            if let Some(sec) = app.try_state::<security::Security>() {
                sec.forget_view(&label);
            }
            util::emit_ui(app, "view://unloaded", json!({ "label": label }));
            diag::event("closed-by-lock");
        }
    }
    silence(app, true);
    blank_window::close_all(app);
}

#[tauri::command]
pub async fn view_print(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .print()
        .map_err(|e| e.to_string())
}

/// Run UI-authored JavaScript in a page (used for the AI-pane prompt broadcast).
/// One-way only: the page gets no handle back to the app.
#[tauri::command]
pub async fn view_eval(app: AppHandle, label: String, js: String) -> Result<(), String> {
    if js.len() > 256 * 1024 {
        return Err("script too large".into());
    }
    content_view(&app, &label)?
        .eval(js)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ui_focus(app: AppHandle) -> Result<(), String> {
    if crate::extension_window::needs_keyboard(&app) {
        return Ok(());
    }
    if let Some(ui) = app.get_webview("ui") {
        ui.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod views_tests;

#[cfg(test)]
mod profile_argument {
    use super::*;

    #[test]
    fn view_create_carries_the_profile_the_interface_sends() {
        let json = json!({ "label": "pane-iso-abc123", "url": "https://claude.ai", "x": 0, "y": 0,
                           "w": 400, "h": 300, "visible": true, "profile": "isolated:abc123" });
        let create: ViewCreate = serde_json::from_value(json).unwrap();
        assert_eq!(create.profile.as_deref(), Some("isolated:abc123"));
    }

    #[test]
    fn an_older_caller_that_sends_no_profile_still_parses() {
        let json = json!({ "label": "tab-1", "url": "https://a.com", "x": 0, "y": 0,
                           "w": 1, "h": 1, "visible": false });
        let create: ViewCreate = serde_json::from_value(json).unwrap();
        assert!(create.profile.is_none());
    }
}
