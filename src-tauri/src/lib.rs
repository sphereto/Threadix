mod app;
mod blank_window; // windows pages open blank and then send somewhere
mod content;
mod context_menu;
mod crx;
mod diag; // T07: small log and "Copy diagnostics"
mod download_engine;
mod downloads;
mod extension_window;
mod extensions; // unpacked browser extensions
mod find;
mod idle;
mod load_errors;
mod monitor;
mod navigation; // T08: which addresses a page may go to and which windows it may open
mod omnibox;
mod overlay;
mod page_dialogs;
mod page_keys; // shortcuts, taken before the page
mod page_state; // would closing a page lose work // search suggestions and the page picture behind them
mod permissions; // T08: what sites may use
mod persist; // T05: encrypted, lazily loaded documents
mod portable;
mod power; // T07: idle lock, suspending and unloading hidden pages
           // T02 (lock): `pub` so T5/T7 can call `security::lock` and `Security::with_key`.
pub mod security;
mod single; // T07: one running copy per data folder
mod sitedata; // T10: localStorage and IndexedDB kept across a lock, listed and cleared
mod store;
mod trackers; // T08: blocks requests to tracking hosts at the network
mod update; // new versions, from our own releases
mod util;
mod vault; // T05: saved logins, engine data wipe, lock/exit hooks
mod views;
mod watchdog; // T07: crashed and stuck pages
mod window_state; // T07: portable mode remembers the window and keeps it on a screen
mod workspace; // T06: tabs, sessions, profiles, and one engine profile per isolated session

use std::time::Duration;
use tauri::{
    webview::WebviewBuilder,
    window::{Color, WindowBuilder},
    LogicalPosition, Manager, WebviewUrl, WindowEvent,
};
use tauri_plugin_window_state::StateFlags;

const BG: Color = Color(8, 8, 10, 255);

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let store = store::Store::init(&handle)?;
    diag::init(&store.dir);
    monitor::init(&store.dir);
    app.manage(security::Security::open(&store.dir)); // T02: starts locked
    app.manage(downloads::Downloads::load(&store));
    app.manage(store);
    workspace::install(&handle); // T06: needs Store and Security; BEFORE vault so its lock hook runs first
    sitedata::install(&handle); // T10
    vault::install(&handle); // T05: needs Store, Security and Downloads managed
    diag::install(&handle); // T07: logs lock and unlock
    permissions::install(&handle); // T08: a lock denies what is waiting
    if let Some(sec) = app.try_state::<security::Security>() {
        // After every lock and unlock hook is in place. A damaged lock file keeps the app shut.
        let _ = sec.open_without_password();
    }
    app.manage(overlay::OverlayState::default());
    app.manage(app::Stats::default());
    app.manage(util::RateLimit::default());
    app.manage(content::Tokens::default()); // T08: one secret per page view
    app.manage(permissions::Pending::default()); // T08: requests waiting for an answer
    app.manage(trackers::Counts::default()); // T08: blocked requests not yet reported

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
    // Portable mode only (the plugin does it otherwise). Before anything is sized to the window.
    if portable::is_portable() {
        window_state::restore(&window);
    }

    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    // Decided once, before the first view: every view must agree on it.
    if let Some(data) = portable::data_dir().or_else(|| app.path().app_data_dir().ok()) {
        extensions::init(&data);
    }
    let mut ui = WebviewBuilder::new("ui", WebviewUrl::App("index.html".into()))
        .auto_resize()
        .additional_browser_args(util::BROWSER_ARGS)
        .devtools(false) // F12 on the lock screen must open nothing
        .background_color(BG)
        .zoom_hotkeys_enabled(false)
        // On Linux every webview registers a download handler on ONE shared WebKit context and the
        // first-registered one answers `decide-destination` for all downloads. So every webview
        // (UI and overlay included) must carry the real handler, or downloads bypass the manager.
        .on_download({
            let app = handle.clone();
            move |_wv, event| downloads::handle(&app, event)
        });
    ui = extensions::apply(ui);
    // T06: every page gets the engine's working folder in code (an administrator run ignores the
    // environment variable). `views.rs` does the same for tabs and sessions; `overlay.rs` still needs it.
    if let Some(dir) = vault::work_dir() {
        ui = ui.data_directory(dir.to_path_buf());
    }
    let ui = window.add_child(ui, LogicalPosition::new(0.0, 0.0), size)?;
    watchdog::watch(&handle, &ui);
    context_menu::attach(&handle, &ui); // our menu for the app's own text boxes

    overlay::create(app, &window)?;
    power::start(&handle);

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
        ("main", WindowEvent::CloseRequested { api, .. }) => {
            // Kept alive until quitting has saved: letting the window close destroys every page,
            // and with them the only way to read the cookies that keep people signed in.
            api.prevent_close();
            app::close_asked(app);
        }
        ("main", WindowEvent::Moved(_) | WindowEvent::Resized(_)) => {
            window_state::track(window);
            overlay::hide(app, false);
        }
        ("main", WindowEvent::Focused(f)) => {
            util::emit_main(app, "win://focus", *f);
            if *f {
                extension_window::on_main_focus(app);
            } else {
                overlay::hide_card(app);
            }
        }
        ("overlay", WindowEvent::Focused(f)) => overlay::on_overlay_focus(app, *f),
        _ => extension_window::on_focus(window, event),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if !single::first_instance() {
        return; // before anything below, which deletes the running copy's engine folder
    }
    if update::install_waiting() {
        return; // the installer starts Threadix again
    }
    portable::prepare();
    vault::prepare(); // T05: engine working folder outside the data folder (after portable)

    let mut builder = tauri::Builder::default().plugin(
        tauri_plugin_opener::Builder::new()
            // It would take over every link with a target in every page, and its call is refused there.
            .open_js_links_on_click(false)
            .build(),
    );
    // The window-state plugin writes to the OS config dir, which a portable install must not touch.
    if !portable::is_portable() {
        builder = builder.plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_filter(|label| label == "main")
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
            watchdog::view_retry,
            diag::diag_report,
            permissions::permission_respond,
            permissions::site_settings_get,
            permissions::site_settings_set,
            permissions::site_settings_reset,
            views::view_stop,
            views::view_history,
            views::view_close,
            views::view_close_prefix,
            views::view_focus,
            views::view_devtools,
            views::view_print,
            views::view_mute,
            context_menu::context_menu_choose,
            page_dialogs::page_dialog_answer,
            find::view_find,
            omnibox::search_suggest,
            omnibox::view_snapshot,
            monitor::monitor_log,
            monitor::monitor_configure,
            monitor::monitor_status,
            monitor::monitor_open_folder,
            monitor::monitor_clear,
            views::view_eval,
            views::ui_focus,
            overlay::overlay_open,
            overlay::overlay_ready,
            overlay::overlay_close,
            downloads::downloads_list,
            downloads::download_control,
            extensions::extensions_info,
            extensions::extensions_open_folder,
            extensions::extension_add,
            extensions::extension_set,
            extensions::extension_remove,
            extension_window::extension_open,
            page_state::view_unsaved,
            power::power_keep_awake,
            single::take_links,
            single::open_default_apps,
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
            app::app_closing,
            update::update_status,
            update::update_check,
            update::update_restart,
            // ---- threads add new commands here ----
            security::security_status,
            security::security_setup,
            security::security_unlock,
            security::security_lock,
            security::security_change_secret,
            // workspace (T06)
            workspace::ws_get,
            workspace::tab_open,
            workspace::tab_close,
            workspace::tab_activate,
            workspace::tab_move,
            workspace::tab_update,
            workspace::isolated_add,
            workspace::isolated_edit,
            workspace::isolated_remove,
            workspace::isolated_move,
            workspace::pane_toggle,
            workspace::pane_weights_set,
            workspace::profile_add,
            workspace::profile_rename,
            workspace::profile_remove,
            workspace::profile_switch,
            // site data (T10)
            sitedata::site_data_list,
            sitedata::site_data_clear,
            content::content_report,
            content::content_shortcut,
            content::content_scroll,
        ]))
        .build(tauri::generate_context!())
        .expect("error while building Threadix")
        // T05: quitting keeps (or forgets) logins and saves first (see vault.rs).
        .run(|app, event| {
            window_state::on_run_event(app, &event);
            monitor::on_run_event(&event);
            vault::on_run_event(app, &event);
            update::on_run_event(&event);
        });
}
