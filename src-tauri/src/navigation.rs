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
    /// Opened blank, to be sent somewhere next (see `blank_window.rs`).
    Blank,
    /// Nothing.
    Deny,
}

/// Providers every page of which is a sign-in or a payment.
const SIGN_IN_HOSTS: &[&str] = &[
    "accounts.google.com",
    "login.microsoftonline.com",
    "login.live.com",
    "appleid.apple.com",
    "b2clogin.com",
    "checkout.stripe.com",
    "connect.stripe.com",
];

/// Providers that also have ordinary pages (help, documentation), which are tabs.
const MIXED_HOSTS: &[&str] = &["auth0.com", "okta.com", "paypal.com"];

/// Words in the path that mark an authorisation step.
const SIGN_IN_PATHS: &[&str] = &["/oauth", "/authorize", "/checkout", "/signin", "/webscr"];

/// What such a step always carries. A page that is only about signing in has none of these.
const SIGN_IN_QUERY: &[&str] = &["client_id", "oauth_token", "samlrequest"];

/// Whether an address looks like a sign-in step. Only the real host counts: a provider's name in a
/// query or a look-alike host does not.
pub fn is_sign_in(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let on = |hosts: &[&str]| {
        hosts
            .iter()
            .any(|h| host == *h || host.ends_with(&format!(".{h}")))
    };
    let path = url.path().to_ascii_lowercase();
    let step = SIGN_IN_PATHS.iter().any(|p| path.contains(p));
    let asks = || {
        url.query_pairs()
            .any(|(k, _)| SIGN_IN_QUERY.contains(&k.to_ascii_lowercase().as_str()))
    };
    on(SIGN_IN_HOSTS) || (step && (on(MIXED_HOSTS) || asks()))
}

/// `sized`: the page asked for a window with explicit dimensions, which is how popups are asked for.
pub fn new_window(url: &Url, sized: bool) -> NewWindow {
    if is_blank(url) {
        // Sign-in buttons open a small blank window at the click and send it to the provider after.
        return if sized {
            NewWindow::Popup
        } else {
            NewWindow::Blank
        };
    }
    // A document the page made itself (an invoice, a preview): it exists only beside that page.
    if url.scheme() == "blob" && url.origin().is_tuple() {
        return NewWindow::Popup;
    }
    if !matches!(url.scheme(), "http" | "https") {
        return NewWindow::Deny;
    }
    if sized || is_sign_in(url) {
        NewWindow::Popup
    } else {
        NewWindow::Tab
    }
}

fn is_blank(url: &Url) -> bool {
    url.scheme() == "about" && url.path() == "blank"
}

/// What to do when a window that was opened blank is sent somewhere.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BlankStep {
    /// Still blank.
    Wait,
    /// Its content only exists for that window, or it is a sign-in that answers its opener.
    Show,
    /// Open it as a tab instead.
    Tab,
    /// Hand it to the operating system.
    External,
    Refuse,
}

pub fn blank_step(url: &Url) -> BlankStep {
    if is_blank(url) {
        return BlankStep::Wait;
    }
    match (navigation(url), url.scheme()) {
        (Navigation::External, _) => BlankStep::External,
        (Navigation::Allow, "http" | "https") if !is_sign_in(url) => BlankStep::Tab,
        (Navigation::Allow, "http" | "https" | "blob" | "data") => BlankStep::Show,
        _ => BlankStep::Refuse,
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod navigation_tests;
