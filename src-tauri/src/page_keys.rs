//! Shortcuts pressed while a web page has the keyboard, taken from the engine before the page.
//!
//! The page script (`init.js`) also handles them, but it only runs once a page is there and
//! answering: while a page was loading, or busy, no shortcut worked. Taken here: the reserved keys
//! always, and every other shortcut only while a page is loading. Once it has loaded, other keys go
//! to the page first, as in Chrome (docs/SHORTCUTS.md). A key taken here never reaches the page,
//! so nothing runs twice.

use std::{
    collections::HashSet,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Webview};

use crate::persist::guard;

/// Pages between being sent somewhere and their script answering.
static LOADING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn set_loading(label: &str, loading: bool) {
    let mut set = guard(&LOADING);
    let set = set.get_or_insert_with(HashSet::new);
    if loading {
        set.insert(label.to_string());
    } else {
        set.remove(label);
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn is_loading(label: &str) -> bool {
    guard(&LOADING).as_ref().is_some_and(|s| s.contains(label))
}

/// The last shortcut the engine itself saw pressed in a page and left to the page, and when.
static PRESSED: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);
/// How long a page may take over a key before its script passes the key on to us.
const ANSWER_WITHIN: Duration = Duration::from_secs(2);

/// Shortcuts on a punctuation key. Its place, and so its code, differs between keyboards, and the page
/// script goes by the place: any punctuation key with Ctrl counts for any of these harmless three.
const BY_SIGN: [&str; 3] = ["page.settings", "zoom.in", "zoom.out"];
const ANY_SIGN: &str = "sign";

#[cfg_attr(not(windows), allow(dead_code))]
fn is_sign(press: Press) -> bool {
    press.ctrl && matches!(press.vk, 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn note_press(label: &str, cmd: &str, now: Instant) {
    *guard(&PRESSED) = Some((label.to_string(), cmd.to_string(), now));
}

/// Whether the person really pressed the keys of this command in that page. What a page script says
/// is no proof: a hostile page can get hold of the message our script sends and send its own, to
/// close tabs or open the developer tools. One press runs one command.
pub fn take_press(label: &str, cmd: &str, now: Instant) -> bool {
    let mut last = guard(&PRESSED);
    let real = last.as_ref().is_some_and(|(l, c, at)| {
        let same = c == cmd || (c == ANY_SIGN && BY_SIGN.contains(&cmd));
        l == label && same && now.duration_since(*at) < ANSWER_WITHIN
    });
    if real {
        *last = None;
    }
    real
}

/// The table's name for a Windows virtual key, as `keyName` in src/lib/keys.ts.
#[cfg_attr(not(windows), allow(dead_code))]
fn key_name(vk: u32) -> Option<String> {
    let name = match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk)?.to_ascii_lowercase().to_string(),
        0x60..=0x69 => (vk - 0x60).to_string(), // number pad
        0x70..=0x7B => format!("f{}", vk - 0x6F),
        0x09 => "tab".into(),
        0x21 => "pageup".into(),
        0x22 => "pagedown".into(),
        0x24 => "home".into(),
        0x25 => "arrowleft".into(),
        0x27 => "arrowright".into(),
        0x2E => "delete".into(),
        0xBC => ",".into(),
        0xBB | 0x6B => "=".into(),
        0xBD | 0x6D => "-".into(),
        _ => return None,
    };
    Some(name)
}

/// What to do with a key press.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Key {
    /// Not ours.
    Leave,
    /// Ours, but the page's to see first.
    PageFirst(String),
    /// Ours, but a held key runs once: swallowed.
    Swallow,
    Run(String),
}

#[derive(Clone, Copy, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Press {
    vk: u32,
    ctrl: bool,
    alt: bool,
    shift: bool,
    /// AltGr types characters; Windows reports it as Ctrl+Alt.
    alt_gr: bool,
    repeat: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn decide(table: &serde_json::Value, press: Press, loading: bool) -> Key {
    if press.alt_gr {
        return Key::Leave;
    }
    let Some(name) = key_name(press.vk) else {
        return Key::Leave;
    };
    let combo = format!(
        "{}{}{}{name}",
        if press.ctrl { "ctrl+" } else { "" },
        if press.alt { "alt+" } else { "" },
        if press.shift { "shift+" } else { "" },
    );
    let Some(cmd) = table["keys"][&combo].as_str() else {
        return Key::Leave;
    };
    let listed = |list: &str| {
        table[list]
            .as_array()
            .is_some_and(|l| l.iter().any(|c| c.as_str() == Some(cmd)))
    };
    if listed("observe") || !(loading || listed("reserved")) {
        Key::PageFirst(cmd.to_string())
    } else if press.repeat && !listed("repeat") {
        Key::Swallow
    } else {
        Key::Run(cmd.to_string())
    }
}

#[cfg(windows)]
pub fn attach(app: &AppHandle, wv: &Webview) {
    #![allow(unsafe_code)]
    use serde_json::json;
    use tauri::Manager;
    use webview2_com::{AcceleratorKeyPressedEventHandler, Microsoft::Web::WebView2::Win32::*};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_RMENU, VK_SHIFT,
    };

    let (app, label) = (app.clone(), wv.label().to_string());
    let _ = wv.with_webview(move |platform| {
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            // SAFETY: called by the engine on the thread that owns the controller, with live
            // arguments; every pointer is to a local. `GetKeyState` has no preconditions.
            unsafe {
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                args.PhysicalKeyStatus(&mut status)?;
                let down = |key: VIRTUAL_KEY| GetKeyState(i32::from(key.0)) < 0;
                let press = Press {
                    vk,
                    ctrl: down(VK_CONTROL),
                    alt: down(VK_MENU),
                    shift: down(VK_SHIFT),
                    alt_gr: down(VK_CONTROL) && down(VK_RMENU),
                    repeat: status.WasKeyDown.as_bool(),
                };
                if !app
                    .try_state::<crate::security::Security>()
                    .is_some_and(|s| s.is_unlocked())
                {
                    return Ok(());
                }
                let decided = decide(crate::content::shortcut_table(), press, is_loading(&label));
                if is_sign(press) && matches!(decided, Key::Leave | Key::PageFirst(_)) {
                    note_press(&label, ANY_SIGN, std::time::Instant::now());
                    return Ok(());
                }
                match decided {
                    Key::Leave => return Ok(()),
                    Key::PageFirst(cmd) => {
                        note_press(&label, &cmd, std::time::Instant::now());
                        return Ok(());
                    }
                    Key::Swallow => {}
                    Key::Run(name) => crate::util::emit_main(
                        &app,
                        "view://shortcut",
                        json!({ "label": label, "name": name }),
                    ),
                }
                args.SetHandled(true)
            }
        }));
        // SAFETY: `with_webview` runs this on the thread that owns the controller.
        unsafe {
            let mut token = 0i64;
            let _ = platform
                .controller()
                .add_AcceleratorKeyPressed(&handler, &mut token);
        }
    });
}

#[cfg(not(windows))]
pub fn attach(_: &AppHandle, _: &Webview) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::shortcut_table;

    fn ctrl(letter: char) -> Press {
        Press {
            vk: letter as u32,
            ctrl: true,
            ..Press::default()
        }
    }
    fn run(cmd: &str) -> Key {
        Key::Run(cmd.into())
    }

    #[test]
    fn reserved_keys_are_taken_from_any_page() {
        let t = shortcut_table();
        assert_eq!(decide(t, ctrl('T'), false), run("tab.new"));
        assert_eq!(decide(t, ctrl('W'), false), run("tab.close"));
        let panes = Press {
            shift: true,
            ..ctrl('A')
        };
        assert_eq!(decide(t, panes, false), run("ws.open"));
    }

    #[test]
    fn other_shortcuts_are_the_pages_first_unless_it_is_still_loading() {
        let t = shortcut_table();
        assert_eq!(
            decide(t, ctrl('F'), false),
            Key::PageFirst("page.find".into())
        );
        assert_eq!(decide(t, ctrl('F'), true), run("page.find"));
        assert_eq!(decide(t, ctrl('L'), true), run("omnibox.focus"));
    }

    #[test]
    fn typing_copying_and_escape_are_never_taken() {
        let t = shortcut_table();
        assert_eq!(decide(t, ctrl('C'), true), Key::Leave);
        let plain = Press {
            vk: 0x54,
            ..Press::default()
        };
        assert_eq!(decide(t, plain, true), Key::Leave);
        let escape = Press {
            vk: 0x1B,
            ..Press::default()
        };
        assert_eq!(decide(t, escape, true), Key::Leave);
        let alt_gr = Press {
            alt: true,
            alt_gr: true,
            ..ctrl('T')
        };
        assert_eq!(decide(t, alt_gr, true), Key::Leave);
    }

    #[test]
    fn a_held_key_runs_once_except_the_repeating_ones() {
        let t = shortcut_table();
        let held = Press {
            repeat: true,
            ..ctrl('T')
        };
        assert_eq!(decide(t, held, false), Key::Swallow);
        let tab = Press {
            vk: 0x09,
            ctrl: true,
            repeat: true,
            ..Press::default()
        };
        assert_eq!(decide(t, tab, false), run("tab.next"));
    }

    #[test]
    fn every_key_in_the_table_but_escape_has_a_windows_key() {
        let names: HashSet<String> = (0..=0xFF).filter_map(key_name).collect();
        for combo in shortcut_table()["keys"].as_object().unwrap().keys() {
            let key = ["ctrl+", "alt+", "shift+"]
                .iter()
                .fold(combo.as_str(), |k, m| k.strip_prefix(m).unwrap_or(k));
            assert!(key == "escape" || names.contains(key), "{combo}");
        }
    }

    #[test]
    fn a_page_can_pass_on_only_a_key_that_was_pressed_in_it_and_once() {
        let t = Instant::now();
        assert!(!take_press("tab-1", "print", t));
        note_press("tab-1", "print", t);
        assert!(!take_press("tab-2", "print", t), "another page");
        assert!(!take_press("tab-1", "devtools", t), "another command");
        assert!(take_press("tab-1", "print", t));
        assert!(!take_press("tab-1", "print", t), "a second time");
        note_press("tab-1", "print", t);
        assert!(!take_press("tab-1", "print", t + ANSWER_WITHIN));
        note_press("tab-1", ANY_SIGN, t);
        assert!(!take_press("tab-1", "devtools", t));
        assert!(take_press("tab-1", "zoom.in", t));
    }

    #[test]
    fn loading_is_kept_per_page() {
        set_loading("tab-keys1", true);
        assert!(is_loading("tab-keys1") && !is_loading("tab-keys2"));
        set_loading("tab-keys1", false);
        assert!(!is_loading("tab-keys1"));
    }
}
