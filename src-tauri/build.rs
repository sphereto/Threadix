// Every command is registered in the app manifest so Tauri generates an
// `allow-<command>` permission for it. Local UI webviews get the full set
// (capabilities/ui.json); web pages loaded from the internet get exactly three
// (capabilities/content.json). Nothing is implicitly reachable.
// Grouped by area on purpose; rustfmt would put one per line.
#[rustfmt::skip]
const COMMANDS: &[&str] = &[
    // native web views
    "view_create", "view_layout", "view_navigate", "view_reload", "view_stop", "view_history",
    "view_close", "view_close_prefix", "view_focus", "view_devtools", "view_print", "view_mute", "context_menu_choose", "page_dialog_answer", "view_find", "search_suggest", "view_snapshot", "monitor_log", "monitor_configure", "monitor_status", "monitor_open_folder", "monitor_clear", "view_eval", "ui_focus",
    "view_retry",
    // diagnostics (T07)
    "diag_report",
    // site permissions (T08)
    "permission_respond",
    "site_settings_get",
    "site_settings_set",
    "site_settings_reset",
    // popout overlay
    "overlay_open", "overlay_ready", "overlay_close",
    // downloads
    "downloads_list", "download_open", "download_control", "extensions_info", "extensions_open_folder", "extension_add", "extension_set", "extension_remove", "extension_open", "view_unsaved", "power_keep_awake", "take_links", "open_default_apps", "download_reveal", "download_remove", "downloads_clear",
    "downloads_open_folder",
    // storage
    "settings_get", "settings_patch", "kv_get", "kv_set",
    // app / window
    "app_ready", "app_info", "app_stats", "win_minimize", "win_toggle_maximize", "win_close",
    "win_is_maximized", "open_external", "app_quit", "app_closing", "update_status", "update_check", "update_restart",
    // ---- threads add new UI command groups here ----
    // lock (T02)
    "security_status", "security_setup", "security_unlock", "security_lock", "security_change_secret",
    // workspace (T06)
    "ws_get", "tab_open", "tab_close", "tab_activate", "tab_move", "tab_update",
    "isolated_add", "isolated_edit", "isolated_remove", "isolated_move", "pane_toggle", "pane_weights_set",
    "profile_add", "profile_rename", "profile_remove", "profile_switch",
    // site data (T10)
    "site_data_list", "site_data_clear",
    // callable by web content (see capabilities/content.json)
    "content_report", "content_shortcut", "content_scroll",
];

fn main() {
    println!("cargo:rerun-if-env-changed=THREADIX_UPDATE_KEY");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
