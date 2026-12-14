//! Rules for what may run while the app is locked, and a record of which page views the
//! interface last asked to show (so unlocking can put exactly those back). No Tauri in here.

use crate::util::is_content_label;
use serde_json::Value;
use std::collections::HashMap;

/// `docs/plan/CONTRACT.md`: while locked, every command fails with "locked" except `security_*`,
/// `app_ready`, `app_info`, `win_*` and `app_quit`.
pub fn allowed_while_locked(command: &str) -> bool {
    command.starts_with("security_")
        || command.starts_with("win_")
        || matches!(command, "app_ready" | "app_info" | "app_quit")
}

const MAX_TRACKED: usize = 512;

/// Native page views paint above the interface, so a lock screen drawn in the interface would sit
/// *under* them. On lock every page view is hidden. The backend has no way to ask a webview whether
/// it is visible, so it remembers what `view_create` and `view_layout` last said.
#[derive(Default, Debug)]
pub struct Views(HashMap<String, bool>);

impl Views {
    /// Looks at a command that was allowed through. Anything it doesn't recognise is ignored.
    pub fn observe(&mut self, command: &str, payload: &Value) {
        match command {
            "view_create" => self.set(&payload["args"]),
            "view_layout" => {
                for item in payload["items"].as_array().into_iter().flatten() {
                    self.set(item);
                }
            }
            "view_close" => {
                if let Some(l) = payload["label"].as_str() {
                    self.0.remove(l);
                }
            }
            "view_close_prefix" => {
                if let Some(p) = payload["prefix"].as_str() {
                    self.0.retain(|l, _| !l.starts_with(p));
                }
            }
            _ => {}
        }
    }

    fn set(&mut self, v: &Value) {
        let (Some(label), Some(visible)) = (v["label"].as_str(), v["visible"].as_bool()) else {
            return;
        };
        if is_content_label(label) && (self.0.contains_key(label) || self.0.len() < MAX_TRACKED) {
            self.0.insert(label.to_owned(), visible);
        }
    }

    /// Labels to show again after unlocking. Views that no longer exist are the caller's to skip.
    pub fn states(&self) -> Vec<(String, bool)> {
        self.0
            .iter()
            .map(|(l, shown)| (l.clone(), *shown))
            .collect()
    }

    pub fn remove(&mut self, label: &str) {
        self.0.remove(label);
    }

    pub fn visible(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .0
            .iter()
            .filter(|(_, shown)| **shown)
            .map(|(l, _)| l.clone())
            .collect();
        v.sort();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_contract_exceptions_and_nothing_else() {
        for ok in [
            "security_status",
            "security_setup",
            "security_unlock",
            "security_lock",
            "security_change_secret",
            "app_ready",
            "app_info",
            "app_quit",
            "win_minimize",
            "win_toggle_maximize",
            "win_close",
            "win_is_maximized",
        ] {
            assert!(allowed_while_locked(ok), "{ok}");
        }
        for no in [
            "settings_get",
            "settings_patch",
            "kv_get",
            "kv_set",
            "app_stats",
            "open_external",
            "view_create",
            "view_layout",
            "view_eval",
            "overlay_open",
            "downloads_list",
            "download_open",
            "content_report",
            "content_shortcut",
            "content_scroll",
            "ws_get",
            "tab_open",
            "something_new",
            "",
            "securityX",
            "windows",
            "app_readyy",
        ] {
            assert!(!allowed_while_locked(no), "{no}");
        }
    }

    #[test]
    fn remembers_what_the_interface_last_asked_for() {
        let mut v = Views::default();
        v.observe(
            "view_create",
            &json!({"args": {"label": "tab-a", "url": "https://x.test", "visible": true}}),
        );
        v.observe(
            "view_create",
            &json!({"args": {"label": "tab-b", "visible": false}}),
        );
        assert_eq!(v.visible(), ["tab-a"]);
        v.observe(
            "view_layout",
            &json!({"items": [
                {"label": "tab-a", "x": 0, "y": 0, "w": 1, "h": 1, "visible": false},
                {"label": "tab-b", "visible": true},
                {"label": "pane-t-p1", "visible": true},
            ]}),
        );
        assert_eq!(v.visible(), ["pane-t-p1", "tab-b"]);
        v.observe("view_close", &json!({"label": "tab-b"}));
        v.observe("view_close_prefix", &json!({"prefix": "pane-t-"}));
        assert!(v.visible().is_empty());
    }

    #[test]
    fn ignores_bad_labels_other_commands_and_malformed_payloads() {
        let mut v = Views::default();
        v.observe(
            "view_create",
            &json!({"args": {"label": "ui", "visible": true}}),
        );
        v.observe(
            "view_create",
            &json!({"args": {"label": "../x", "visible": true}}),
        );
        v.observe("view_create", &json!({"args": {"label": "tab-a"}}));
        v.observe("view_layout", &json!({"items": "nope"}));
        v.observe("view_layout", &json!(null));
        v.observe(
            "settings_patch",
            &json!({"label": "tab-a", "visible": true}),
        );
        assert!(v.visible().is_empty());
    }

    #[test]
    fn stays_bounded() {
        let mut v = Views::default();
        for i in 0..(MAX_TRACKED + 50) {
            v.observe(
                "view_create",
                &json!({"args": {"label": format!("tab-{i}"), "visible": true}}),
            );
        }
        assert_eq!(v.visible().len(), MAX_TRACKED);
        // a known view can still be updated when the table is full
        v.observe(
            "view_layout",
            &json!({"items": [{"label": "tab-0", "visible": false}]}),
        );
        assert_eq!(v.visible().len(), MAX_TRACKED - 1);
    }
}
