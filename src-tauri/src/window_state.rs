//! Where the window was, in portable mode (the usual window-state plugin writes to the computer's
//! own config folder, which a portable copy must not touch).
//!
//! The position is saved beside the data and put back at the next start, but only where it is
//! still on a connected screen: a portable copy moves between computers and monitors, so a saved
//! position can point at a screen that is no longer there. The window is then centred on the main
//! screen instead of opening out of reach.

use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, RunEvent, Window};

/// How much of the window must stay on a screen: the top edge, and this many pixels sideways and
/// down, so its title strip can always be grabbed.
const REACHABLE: i64 = 96;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Saved {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub maximized: bool,
}

/// A screen, in physical pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Fit {
    /// Open here (moved and shrunk if needed so it can be reached).
    At(Saved),
    /// The saved place is on no screen: open centred on the main screen with this size.
    Centred { w: u32, h: u32, maximized: bool },
}

fn overlap(a: &Saved, m: &Area) -> i64 {
    let w = (i64::from(a.x) + i64::from(a.w)).min(i64::from(m.x) + i64::from(m.w))
        - i64::from(a.x).max(i64::from(m.x));
    let h = (i64::from(a.y) + i64::from(a.h)).min(i64::from(m.y) + i64::from(m.h))
        - i64::from(a.y).max(i64::from(m.y));
    if w > 0 && h > 0 {
        w * h
    } else {
        0
    }
}

/// `screens[0]` is the main screen. With no screens known the saved place is kept as it is.
pub fn fit(saved: Saved, screens: &[Area]) -> Fit {
    let Some(main) = screens.first() else {
        return Fit::At(saved);
    };
    let best = screens
        .iter()
        .max_by_key(|m| overlap(&saved, m))
        .filter(|m| overlap(&saved, m) > 0);
    let Some(screen) = best else {
        return Fit::Centred {
            w: saved.w.min(main.w),
            h: saved.h.min(main.h),
            maximized: saved.maximized,
        };
    };
    let (w, h) = (saved.w.min(screen.w), saved.h.min(screen.h));
    let (sx, sy, sw, sh) = (
        i64::from(screen.x),
        i64::from(screen.y),
        i64::from(screen.w),
        i64::from(screen.h),
    );
    let x = i64::from(saved.x).clamp(sx + REACHABLE - i64::from(w), sx + sw - REACHABLE);
    let y = i64::from(saved.y).clamp(sy, (sy + sh - REACHABLE).max(sy));
    Fit::At(Saved {
        x: x as i32,
        y: y as i32,
        w,
        h,
        maximized: saved.maximized,
    })
}

fn file() -> Option<PathBuf> {
    crate::portable::data_dir().map(|d| d.join("window.json"))
}

fn parse(text: &str) -> Option<Saved> {
    let s: Saved = serde_json::from_str(text).ok()?;
    (s.w > 0 && s.h > 0).then_some(s)
}

/// The last place the window was in while it was neither maximised nor minimised.
static LAST: Mutex<Option<Saved>> = Mutex::new(None);

fn current(window: &Window) -> Option<Saved> {
    // A minimised window reports a position far off screen; a maximised one fills the screen.
    if window.is_minimized().unwrap_or(false) || window.is_maximized().unwrap_or(false) {
        return None;
    }
    let (p, s) = (window.outer_position().ok()?, window.outer_size().ok()?);
    Some(Saved {
        x: p.x,
        y: p.y,
        w: s.width,
        h: s.height,
        maximized: false,
    })
}

/// Call when the window moves or resizes.
pub fn track(window: &Window) {
    if file().is_none() {
        return;
    }
    if let Some(now) = current(window) {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
    }
}

fn save(window: &Window) {
    let Some(path) = file() else { return };
    let remembered = *LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut s) = current(window).or(remembered) else {
        return;
    };
    s.maximized = window.is_maximized().unwrap_or(false);
    if let Ok(text) = serde_json::to_vec(&s) {
        let _ = threadix_storage::fsutil::atomic_write(&path, &text);
    }
}

/// Saves the main window's place when the app is about to quit (any way of quitting passes here).
pub fn on_run_event(app: &AppHandle, event: &RunEvent) {
    if matches!(event, RunEvent::ExitRequested { .. }) {
        if let Some(window) = app.get_window("main") {
            save(&window);
        }
    }
}

fn screens(window: &Window) -> Vec<Area> {
    let area = |m: &tauri::Monitor| Area {
        x: m.position().x,
        y: m.position().y,
        w: m.size().width,
        h: m.size().height,
    };
    let mut all: Vec<Area> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(area)
        .collect();
    if let Ok(Some(main)) = window.primary_monitor() {
        let main = area(&main);
        all.retain(|a| *a != main);
        all.insert(0, main);
    }
    all
}

/// Call right after the window is built and before anything is sized to it. Portable mode only.
pub fn restore(window: &Window) {
    let Some(saved) = file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| parse(&t))
    else {
        return;
    };
    match fit(saved, &screens(window)) {
        Fit::At(s) => {
            let _ = window.set_size(PhysicalSize::new(s.w, s.h));
            let _ = window.set_position(PhysicalPosition::new(s.x, s.y));
            if s.maximized {
                let _ = window.maximize();
            }
        }
        Fit::Centred { w, h, maximized } => {
            let _ = window.set_size(PhysicalSize::new(w, h));
            let _ = window.center();
            if maximized {
                let _ = window.maximize();
            }
        }
    }
}

#[cfg(test)]
#[path = "window_state_tests.rs"]
mod window_state_tests;
