//! Keyboard shortcuts that keep working while a chat page has focus.
//!
//! A page owns its keyboard, so we inject a small script that spots our few shortcuts and asks
//! the shell for them by calling `window.open("threadix-cmd://<token>/<action>")`. The shell
//! answers that in `on_new_window` and never opens a window. The token is unique per session and
//! lives only inside the script, so other pages cannot trigger shortcuts. All they could do is
//! move between tabs or lock the app; nothing is deleted.

use serde::Serialize;
use tauri::Url;

pub const SCHEME: &str = "threadix-cmd";

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Shortcut {
    NewTab,
    FocusAddress,
    NextTab,
    PrevTab,
    Lock,
    History,
    /// Zero-based.
    SelectTab {
        index: u8,
    },
}

impl Shortcut {
    /// These move keyboard focus into Threadix's own address bar.
    pub fn wants_ui_focus(&self) -> bool {
        matches!(self, Shortcut::NewTab | Shortcut::FocusAddress)
    }
}

pub fn parse(url: &Url, token: &str) -> Option<Shortcut> {
    if url.scheme() != SCHEME || url.host_str() != Some(token) {
        return None;
    }
    let mut parts = url.path().trim_start_matches('/').split('/');
    match (parts.next()?, parts.next(), parts.next()) {
        ("new_tab", None, None) => Some(Shortcut::NewTab),
        ("focus_address", None, None) => Some(Shortcut::FocusAddress),
        ("next_tab", None, None) => Some(Shortcut::NextTab),
        ("prev_tab", None, None) => Some(Shortcut::PrevTab),
        ("lock", None, None) => Some(Shortcut::Lock),
        ("history", None, None) => Some(Shortcut::History),
        ("select", Some(n), None) => {
            let n: u8 = n.parse().ok()?;
            (1..=9)
                .contains(&n)
                .then(|| Shortcut::SelectTab { index: n - 1 })
        }
        _ => None,
    }
}

/// `token` is hex, so it is safe to place inside a JavaScript string.
pub fn init_script(token: &str) -> String {
    format!(
        r#"(() => {{
  const open = window.open.bind(window);
  const send = (p) => {{ try {{ open("{SCHEME}://{token}/" + p); }} catch (_) {{}} }};
  window.addEventListener("keydown", (e) => {{
    if (!e.isTrusted || !e.ctrlKey || e.altKey || e.metaKey) return;
    const k = e.key; let p = null;
    if (k === "Tab") p = e.shiftKey ? "prev_tab" : "next_tab";
    else if (k === "l" || k === "L") p = e.shiftKey ? "lock" : "focus_address";
    else if (!e.shiftKey && (k === "h" || k === "H")) p = "history";
    else if (!e.shiftKey && (k === "t" || k === "T")) p = "new_tab";
    else if (!e.shiftKey && k >= "1" && k <= "9") p = "select/" + k;
    if (p) {{ e.preventDefault(); e.stopImmediatePropagation(); send(p); }}
  }}, true);
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Option<Shortcut> {
        parse(&s.parse().unwrap(), "abc123")
    }

    #[test]
    fn parses_known_actions() {
        assert_eq!(p("threadix-cmd://abc123/new_tab"), Some(Shortcut::NewTab));
        assert_eq!(p("threadix-cmd://abc123/lock"), Some(Shortcut::Lock));
        assert_eq!(p("threadix-cmd://abc123/history"), Some(Shortcut::History));
        assert_eq!(
            p("threadix-cmd://abc123/select/3"),
            Some(Shortcut::SelectTab { index: 2 })
        );
    }

    #[test]
    fn rejects_wrong_token_scheme_and_junk() {
        for bad in [
            "threadix-cmd://other/new_tab",
            "https://abc123/new_tab",
            "threadix-cmd://abc123/select/0",
            "threadix-cmd://abc123/select/10",
            "threadix-cmd://abc123/select",
            "threadix-cmd://abc123/new_tab/extra",
            "threadix-cmd://abc123/delete_everything",
        ] {
            assert_eq!(p(bad), None, "{bad}");
        }
    }

    #[test]
    fn script_embeds_the_token_once_and_the_scheme() {
        let s = init_script("deadbeef");
        assert!(s.contains("threadix-cmd://deadbeef/"));
        assert_eq!(s.matches("deadbeef").count(), 1);
    }

    #[test]
    fn serialises_for_the_ui() {
        assert_eq!(
            serde_json::to_string(&Shortcut::SelectTab { index: 2 }).unwrap(),
            r#"{"action":"select_tab","index":2}"#
        );
        assert_eq!(
            serde_json::to_string(&Shortcut::Lock).unwrap(),
            r#"{"action":"lock"}"#
        );
    }
}
