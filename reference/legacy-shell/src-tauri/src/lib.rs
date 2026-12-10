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
mod persisted;
mod platform;
mod popout;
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
            commands::workspace::workspace_get,
            commands::workspace::tab_open,
            commands::workspace::tab_close,
            commands::workspace::tab_activate,
            commands::workspace::tab_move,
            commands::workspace::isolated_add,
            commands::workspace::isolated_edit,
            commands::workspace::isolated_remove,
            commands::workspace::isolated_move,
            commands::workspace::pane_toggle,
            commands::workspace::pane_weights_set,
            commands::workspace::state_get,
            commands::workspace::state_set,
            commands::workspace::state_remove,
            commands::downloads::downloads_list,
            commands::downloads::downloads_clear,
            commands::downloads::downloads_remove,
            commands::downloads::downloads_reveal,
            commands::downloads::downloads_open,
            commands::downloads::downloads_open_folder,
            commands::system::popout_open,
            commands::system::popout_close,
            commands::system::window_minimize,
            commands::system::window_toggle_maximize,
            commands::system::window_close,
            commands::system::get_stats,
            commands::system::focus_tick,
            commands::system::focus_get,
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
