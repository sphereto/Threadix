//! What a page may navigate to and which windows it may open (T08). Plain decisions on addresses,
//! kept apart from the engine so they can be tested.
//!
//! Links and `window.open()` calls become new tabs, which the interface shows and can see. The
//! exception is a sign-in popup: a site that opens its login in a small window waits for that window
//! to hand the result back through `window.opener`, and that breaks if the window becomes a tab.

use url::Url;

/// What to do with a page's own navigation.
#[derive(Debug, PartialEq, Eq)]
pub enum Navigation {
    /// Let the page go there.
    Allow,
    /// Not for a page: hand it to the operating system (mail and phone links).
    External,
    /// Refuse it.
    Block,
}

pub fn navigation(url: &Url) -> Navigation {
    match url.scheme() {
        "http" | "https" | "about" | "blob" | "data" => Navigation::Allow,
        "mailto" | "tel" | "sms" => Navigation::External,
        // other programs, each only after a yes
        "zoommtg" | "zoomus" | "msteams" | "slack" | "discord" | "spotify" | "steam" | "vscode"
        | "magnet" | "whatsapp" | "tg" | "notion" | "figma" => Navigation::External,
        _ => Navigation::Block,
    }
}

/// What to do with a page asking for a new window.
#[derive(Debug, PartialEq, Eq)]
pub enum NewWindow {
    /// A small window of its own, linked to the page that opened it.
    Popup,
    /// A new tab.
    Tab,
    /// Nothing.
    Deny,
}

/// Sign-in and payment providers whose pages are meant to run in a popup.
const SIGN_IN_HOSTS: &[&str] = &[
    "accounts.google.com",
    "login.microsoftonline.com",
    "login.live.com",
    "appleid.apple.com",
    "auth0.com",
    "okta.com",
    "b2clogin.com",
    "paypal.com",
    "stripe.com",
];

/// Words in the path that mark an authorisation step.
const SIGN_IN_PATHS: &[&str] = &[
    "/oauth",
    "/authorize",
    "/o/oauth2/",
    "/login/oauth/",
    "/dialog/oauth",
];

/// Whether an address looks like a sign-in step. Only the real host counts: a provider's name in a
/// query or a look-alike host does not.
pub fn is_sign_in(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let known = SIGN_IN_HOSTS
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")));
    let path = url.path().to_ascii_lowercase();
    known || SIGN_IN_PATHS.iter().any(|p| path.contains(p))
}

/// `sized`: the page asked for a window with explicit dimensions, which is how popups are asked for.
pub fn new_window(url: &Url, sized: bool) -> NewWindow {
    if !matches!(url.scheme(), "http" | "https") {
        return NewWindow::Deny;
    }
    if sized || is_sign_in(url) {
        NewWindow::Popup
    } else {
        NewWindow::Tab
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod navigation_tests;
