//! Native web views always paint above DOM, so toolbar popouts (downloads,
//! settings, menus) can't be HTML overlays inside the main webview. Instead
//! there is ONE pre-created, transparent, frameless window that is moved under
//! the clicked button and shown. Because it already exists and is already
//! loaded, popouts appear instantly. It closes on blur, like a native menu.
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{
    webview::WebviewBuilder, window::WindowBuilder, AppHandle, LogicalPosition, LogicalSize,
    Manager, PhysicalPosition, WebviewUrl, Window,
};

use crate::util;

/// The card for the tab under the pointer. It must not take the keyboard from the page, so it is
/// shown and hidden without the window library, which always activates what it shows.
const CARD: &str = "tabcard";

#[cfg(windows)]
mod quiet {
    #![allow(unsafe_code)]
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE,
    };

    pub(super) fn show(window: &tauri::Window) {
        if let Ok(hwnd) = window.hwnd() {
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            // SAFETY: a live window of this process; the call keeps no pointers.
            let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, flags) };
        }
    }

    pub(super) fn hide(window: &tauri::Window) {
        if let Ok(hwnd) = window.hwnd() {
            // SAFETY: as above.
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }
}
#[cfg(not(windows))]
mod quiet {
    pub(super) fn show(window: &tauri::Window) {
        let _ = window.show();
    }
    pub(super) fn hide(window: &tauri::Window) {
        let _ = window.hide();
    }
}

#[derive(Default)]
pub struct OverlayState(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    view: Option<String>,
    shown: bool,
    focused_once: bool,
    last_closed: Option<(String, Instant)>,
}

pub fn create(app: &tauri::App, main: &Window) -> tauri::Result<()> {
    let win = WindowBuilder::new(app, "overlay")
        .title("Threadix")
        .inner_size(412.0, 440.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .parent(main)?
        .build()?;
    let size = win.inner_size()?.to_logical::<f64>(win.scale_factor()?);
    let mut overlay = WebviewBuilder::new("overlay", WebviewUrl::App("index.html".into()))
        .transparent(true)
        .auto_resize()
        .additional_browser_args(util::BROWSER_ARGS)
        .devtools(false)
        // see lib.rs: all webviews must share the real download handler (Linux shared context)
        .on_download({
            let app = app.handle().clone();
            move |_wv, event| crate::downloads::handle(&app, event)
        });
    overlay = crate::extensions::apply(overlay);
    // T06: the engine's working folder in code too (an administrator run ignores the environment
    // variable), so the overlay page never lands in a different folder from the ui, tabs and sessions.
    if let Some(dir) = crate::vault::work_dir() {
        overlay = overlay.data_directory(dir.to_path_buf());
    }
    win.add_child(overlay, LogicalPosition::new(0.0, 0.0), size)?;
    Ok(())
}

#[derive(Deserialize)]
pub struct OverlayOpen {
    view: String,
    /// Outer rect of the popout, in logical px relative to the main window's client area.
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    payload: Option<Value>,
}

/// Returns false when the click was really a "toggle off" of the popout that a
/// blur had just closed (clicking the button that opened it also blurs it).
#[tauri::command]
pub async fn overlay_open(
    app: AppHandle,
    state: tauri::State<'_, OverlayState>,
    args: OverlayOpen,
) -> Result<bool, String> {
    let main = app.get_window("main").ok_or("main window missing")?;
    let overlay = app.get_window("overlay").ok_or("overlay window missing")?;
    {
        let mut s = state.0.lock().unwrap();
        if let Some((view, at)) = s.last_closed.take() {
            if view == args.view && at.elapsed() < Duration::from_millis(280) {
                return Ok(false);
            }
        }
        s.view = Some(args.view.clone());
        s.shown = false;
        s.focused_once = false;
    }
    let origin = main.inner_position().map_err(|e| e.to_string())?;
    let scale = main.scale_factor().map_err(|e| e.to_string())?;
    overlay
        .set_size(LogicalSize::new(args.w, args.h))
        .map_err(|e| e.to_string())?;
    overlay
        .set_position(PhysicalPosition::new(
            (origin.x as f64 + args.x * scale).round() as i32,
            (origin.y as f64 + args.y * scale).round() as i32,
        ))
        .map_err(|e| e.to_string())?;
    // The overlay renders the view, then calls overlay_ready → we show it. No flash of stale content.
    util::emit_ui(
        &app,
        "overlay://show",
        json!({ "view": args.view, "payload": args.payload }),
    );
    Ok(true)
}

#[tauri::command]
pub async fn overlay_ready(
    app: AppHandle,
    state: tauri::State<'_, OverlayState>,
) -> Result<(), String> {
    let Some(overlay) = app.get_window("overlay") else {
        return Ok(());
    };
    let view = state.0.lock().unwrap().view.clone();
    match view.as_deref() {
        None => return Ok(()),
        Some(CARD) => {
            quiet::show(&overlay);
            state.0.lock().unwrap().shown = true;
            return Ok(());
        }
        Some(_) => {}
    }
    overlay.show().map_err(|e| e.to_string())?;
    let _ = overlay.set_focus();
    state.0.lock().unwrap().shown = true;
    Ok(())
}

pub fn hide(app: &AppHandle, remember_for_toggle: bool) {
    let Some(state) = app.try_state::<OverlayState>() else {
        return;
    };
    let closed_view = {
        let mut s = state.0.lock().unwrap();
        if !s.shown && s.view.is_none() {
            return;
        }
        s.shown = false;
        let v = s.view.take();
        if remember_for_toggle {
            if let Some(v) = &v {
                s.last_closed = Some((v.clone(), Instant::now()));
            }
        }
        v
    };
    // A hidden page keeps its last picture and shows it for a frame next time. Clear it while it
    // can still draw, then hide, unless another popout was opened meanwhile.
    util::emit_ui(app, "overlay://clear", json!({}));
    let later = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(34));
        let reopened = later
            .try_state::<OverlayState>()
            .is_some_and(|s| s.0.lock().unwrap().view.is_some());
        if !reopened {
            if let Some(overlay) = later.get_window("overlay") {
                let _ = overlay.hide();
                quiet::hide(&overlay); // the library does not know a card is showing
            }
        }
    });
    if let Some(view) = closed_view {
        util::emit_main(app, "overlay://closed", json!({ "view": view }));
    }
}

fn showing_card(app: &AppHandle) -> bool {
    app.try_state::<OverlayState>()
        .is_some_and(|s| s.0.lock().unwrap().view.as_deref() == Some(CARD))
}

/// Takes the tab card away, and leaves any other popout alone.
pub fn hide_card(app: &AppHandle) {
    if showing_card(app) {
        hide(app, false);
    }
}

/// `card`: only if it is the tab card, which may have made way for a menu already.
#[tauri::command]
pub async fn overlay_close(app: AppHandle, card: Option<bool>) -> Result<(), String> {
    if card.unwrap_or(false) {
        hide_card(&app);
        return Ok(());
    }
    hide(&app, false);
    let _ = app.emit_to(tauri::EventTarget::webview("ui"), "overlay://refocus", ());
    Ok(())
}

pub fn on_overlay_focus(app: &AppHandle, focused: bool) {
    let Some(state) = app.try_state::<OverlayState>() else {
        return;
    };
    let should_hide = {
        let mut s = state.0.lock().unwrap();
        if focused {
            s.focused_once = true;
            false
        } else {
            s.shown && s.focused_once
        }
    };
    if should_hide {
        hide(app, true);
    }
}

use tauri::Emitter;
