mod app;
mod content;
mod downloads;
mod overlay;
mod portable;
// T02 (lock): `pub` so T5/T7 can call `security::lock` and `Security::with_key`.
pub mod security;
mod store;
mod util;
mod views;

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{
    webview::WebviewBuilder,
    window::{Color, WindowBuilder},
    LogicalPosition, Manager, RunEvent, WebviewUrl, WindowEvent,
};
use tauri_plugin_window_state::StateFlags;

const BG: Color = Color(8, 8, 10, 255);

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let store = store::Store::init(&handle)?;
    app.manage(security::Security::open(&store.dir)); // T02: starts locked
    app.manage(downloads::Downloads::load(&store));
    app.manage(store);
    app.manage(overlay::OverlayState::default());
    app.manage(app::Stats::default());
    app.manage(util::RateLimit::default());

    // One frameless window. The React UI is a webview filling it; every tab and
    // AI pane is a further child webview layered on top (multiwebview).
    let window = WindowBuilder::new(app, "main")
        .title("Threadix")
        .inner_size(1320.0, 840.0)
        .min_inner_size(780.0, 520.0)
        .decorations(false)
        .resizable(true)
        .center()
        .visible(false) // shown by `app_ready` after first paint → no white flash
        .background_color(BG)
        .build()?;

    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    window.add_child(
        WebviewBuilder::new("ui", WebviewUrl::App("index.html".into()))
            .auto_resize()
            .background_color(BG)
            .zoom_hotkeys_enabled(false)
            // On Linux every webview registers a download handler on ONE shared WebKit context and the
            // first-registered one answers `decide-destination` for all downloads. So every webview
            // (UI and overlay included) must carry the real handler, or downloads bypass the manager.
            .on_download({
                let app = handle.clone();
                move |_wv, event| downloads::handle(&app, event)
            }),
        LogicalPosition::new(0.0, 0.0),
        size,
    )?;

    overlay::create(app, &window)?;

    // Safety net: never leave the user without a window if the UI fails to boot.
    let w = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let _ = w.show();
    });
    Ok(())
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle();
    match (window.label(), event) {
        ("main", WindowEvent::CloseRequested { .. }) => app.exit(0),
        ("main", WindowEvent::Moved(_) | WindowEvent::Resized(_)) => overlay::hide(app, false),
        ("main", WindowEvent::Focused(f)) => util::emit_main(app, "win://focus", *f),
        ("overlay", WindowEvent::Focused(f)) => overlay::on_overlay_focus(app, *f),
        _ => {}
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let cleared = AtomicBool::new(false);

    portable::prepare();

    let mut builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    // The window-state plugin writes to the OS config dir, which a portable install must not touch.
    if !portable::is_portable() {
        builder = builder.plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_denylist(&["overlay"])
                .build(),
        );
    }

    builder
        .setup(setup)
        .on_window_event(on_window_event)
        // T02: `security::gate` makes every command fail with "locked" while the app is locked.
        .invoke_handler(security::gate(tauri::generate_handler![
            views::view_create,
            views::view_layout,
            views::view_navigate,
            views::view_reload,
            views::view_stop,
            views::view_history,
            views::view_close,
            views::view_close_prefix,
            views::view_focus,
            views::view_devtools,
            views::view_print,
            views::view_eval,
            views::ui_focus,
            overlay::overlay_open,
            overlay::overlay_ready,
            overlay::overlay_close,
            downloads::downloads_list,
            downloads::download_open,
            downloads::download_reveal,
            downloads::download_remove,
            downloads::downloads_clear,
            downloads::downloads_open_folder,
            store::settings_get,
            store::settings_patch,
            store::kv_get,
            store::kv_set,
            app::app_ready,
            app::app_info,
            app::app_stats,
            app::win_minimize,
            app::win_toggle_maximize,
            app::win_close,
            app::win_is_maximized,
            app::open_external,
            app::app_quit,
            // ---- threads add new commands here ----
            security::security_status,
            security::security_setup,
            security::security_unlock,
            security::security_lock,
            security::security_change_secret,
            content::content_report,
            content::content_shortcut,
            content::content_scroll,
        ]))
        .build(tauri::generate_context!())
        .expect("error while building Threadix")
        .run(move |app, event| {
            if let RunEvent::ExitRequested { .. } = event {
                // "Clear cookies & site data on exit". Durable app data lives in Rust-owned
                // JSON files, so this can't touch bookmarks, tabs or settings.
                if !cleared.swap(true, Ordering::SeqCst)
                    && app.state::<store::Store>().flag("clearOnExit", false)
                {
                    if let Some(ui) = app.get_webview("ui") {
                        let _ = ui.clear_all_browsing_data();
                        std::thread::sleep(Duration::from_millis(800));
                    }
                }
            }
        });
}
