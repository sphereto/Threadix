//! Remember the window's size and place, but only restore it if it is still on a connected screen.

use crate::state::AppState;
use tauri::{AppHandle, Manager};
use threadix_storage::settings::WindowState;

/// A monitor as (x, y, width, height) in physical pixels plus its scale factor.
pub type MonitorRect = (f64, f64, f64, f64, f64);

/// The window's title strip (its top edge, middle) must be on some screen, so it can be grabbed.
pub fn on_screen(monitors: &[MonitorRect], w: &WindowState) -> bool {
    let (px, py) = (w.x + w.w / 2.0, w.y + 20.0);
    monitors.iter().any(|&(mx, my, mw, mh, scale)| {
        let (x, y, width, height) = (mx / scale, my / scale, mw / scale, mh / scale);
        px >= x && px < x + width && py >= y && py < y + height
    })
}

pub fn monitors(app: &AppHandle) -> Vec<MonitorRect> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            (
                f64::from(m.position().x),
                f64::from(m.position().y),
                f64::from(m.size().width),
                f64::from(m.size().height),
                m.scale_factor(),
            )
        })
        .collect()
}

/// Called once at shutdown, so the drive is not written to while you move or resize the window.
pub fn remember(app: &AppHandle, state: &AppState) {
    let Some(win) = app.get_window("main") else {
        return;
    };
    let (Ok(pos), Ok(size), Ok(scale), Ok(maximized)) = (
        win.outer_position(),
        win.inner_size(),
        win.scale_factor(),
        win.is_maximized(),
    ) else {
        return;
    };
    let prev = state.settings().window;
    let next = if maximized {
        prev.map(|p| WindowState {
            maximized: true,
            ..p
        })
        .unwrap_or(WindowState {
            x: f64::from(pos.x) / scale,
            y: f64::from(pos.y) / scale,
            w: f64::from(size.width) / scale,
            h: f64::from(size.height) / scale,
            maximized: true,
        })
    } else {
        WindowState {
            x: f64::from(pos.x) / scale,
            y: f64::from(pos.y) / scale,
            w: f64::from(size.width) / scale,
            h: f64::from(size.height) / scale,
            maximized: false,
        }
    };
    let _ = state.update_settings(|s| s.window = Some(next));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(x: f64, y: f64) -> WindowState {
        WindowState {
            x,
            y,
            w: 1000.0,
            h: 700.0,
            maximized: false,
        }
    }

    #[test]
    fn on_a_connected_screen() {
        let m = [(0.0, 0.0, 1920.0, 1080.0, 1.0)];
        assert!(on_screen(&m, &win(100.0, 100.0)));
    }

    #[test]
    fn unplugged_second_monitor_is_not_on_screen() {
        let m = [(0.0, 0.0, 1920.0, 1080.0, 1.0)];
        assert!(!on_screen(&m, &win(2500.0, 100.0)));
        assert!(!on_screen(&m, &win(100.0, -500.0)));
    }

    #[test]
    fn scaled_screens_use_logical_pixels() {
        // 3840x2160 physical at 200% is 1920x1080 logical
        let m = [(0.0, 0.0, 3840.0, 2160.0, 2.0)];
        assert!(on_screen(&m, &win(500.0, 100.0)));
        assert!(!on_screen(&m, &win(2100.0, 100.0)));
    }
}
