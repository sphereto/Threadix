//! Threadix app shell. Module map (see docs/ARCHITECTURE.md):
//!
//! - `commands/`     the only functions the UI can call; thin, they delegate to services
//! - `workspace`     services: save logins, lock, shutdown, background upkeep
//! - `host`          owns the session webviews (the seam for WebView2-specific work)
//! - `state`         shared state: keys, vault, settings
//! - `shell`         app startup and the main window
//! - small leaf modules: `cookies`, `downloads`, `popup`, `single`, `window_state`, `host_dir`, `error`,
//!   `logging`, `watchdog` (stuck pages), `shortcuts` (keys that work inside pages)

mod commands;
mod cookies;
mod downloads;
mod error;
mod host;
mod host_dir;
mod idle;
mod logging;
mod platform;
mod popup;
mod report;
mod shell;
mod shortcuts;
mod single;
mod state;
mod watchdog;
mod window_state;
mod workspace;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::security::security_status,
            commands::security::setup_secret,
            commands::security::unlock,
            commands::security::lock,
            commands::security::lock_and_quit,
            commands::security::change_secret,
            commands::sessions::get_workspace,
            commands::sessions::add_session,
            commands::sessions::remove_session,
            commands::sessions::rename_session,
            commands::sessions::navigate,
            commands::sessions::resolve_address,
            commands::sessions::session_nav,
            commands::sessions::set_layout,
            commands::sessions::set_frames,
            commands::sessions::move_session,
            commands::sessions::session_retry,
            commands::sessions::focus_session,
            commands::app::get_settings,
            commands::app::set_idle_unload,
            commands::app::set_suspend_after,
            commands::app::set_auto_lock,
            commands::app::set_record_history,
            commands::app::set_search_engine,
            commands::history::search_history,
            commands::history::remove_history_entry,
            commands::history::clear_history,
            commands::app::get_diagnostics,
            commands::app::get_report,
            commands::app::open_path,
        ])
        .setup(shell::setup)
        .run(tauri::generate_context!())
        .expect("error while running Threadix");
}
