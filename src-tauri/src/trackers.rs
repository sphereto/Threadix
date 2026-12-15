//! Tracker blocking at the network (T08). Every request a page makes passes the engine, so a request
//! to a tracking host can be stopped there, whatever script or element started it. That catches what
//! patching `fetch` in the page cannot (stylesheets, preloads, requests from sub-frames and workers)
//! and needs no change to the page's own built-ins.
//!
//! Only third-party requests to hosts on the list (`scripts/trackers.txt`) are stopped; a site's own
//! requests, page loads themselves, sign-in pages and the AI panes are never touched. The matching
//! lives here as plain functions; the hook into the engine is Windows-only (`platform`).

// The matching below is used by the Windows engine hook; elsewhere only the tests reach it.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::{persist::guard, util};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, Webview};

const LIST: &str = include_str!("../scripts/trackers.txt");

/// Sign-in and challenge pages are left alone, as the page script has always done: blocking inside
/// them can make a login or a human check fail.
const AUTH_HOSTS: &[&str] = &[
    "accounts.google.com",
    "challenges.cloudflare.com",
    "login.microsoftonline.com",
    "appleid.apple.com",
    "login.live.com",
];

/// Second-level names under a country code that count as one registrable site (`bbc.co.uk`).
const SECOND_LEVEL: &[&str] = &[
    "co", "com", "net", "org", "gov", "edu", "ac", "or", "ne", "go",
];

/// How often the count of blocked requests is passed to the interface.
const REPORT_EVERY: Duration = Duration::from_secs(1);

/// The hosts, in file order, without comments, blanks or repeats.
pub fn hosts() -> Vec<&'static str> {
    let mut seen = HashSet::new();
    LIST.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| seen.insert(*l))
        .collect()
}

fn set() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| hosts().into_iter().collect())
}

/// Whether the host, or a parent of it, is on the list. `notdoubleclick.net` is not.
pub fn host_blocked(host: &str) -> bool {
    let mut h = host.trim_end_matches('.').to_ascii_lowercase();
    loop {
        if set().contains(h.as_str()) {
            return true;
        }
        match h.split_once('.') {
            Some((_, rest)) => h = rest.to_string(),
            None => return false,
        }
    }
}

/// The part of a host that one party owns: the last two labels, or three under a country code
/// with a second level (`example.co.uk`). Not a full public-suffix list, which is fine here: the
/// only use is "is this request to the site I am on".
pub fn site_of(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    if n <= 2 {
        return host;
    }
    let short_country = labels[n - 1].len() == 2 && SECOND_LEVEL.contains(&labels[n - 2]);
    labels[n - if short_country { 3 } else { 2 }..].join(".")
}

fn host_of(raw: &str) -> Option<String> {
    let url = url::Url::parse(raw).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.host_str().map(str::to_ascii_lowercase))?
}

/// Whether to stop a request the page at `page_url` makes to `request_url`.
///
/// `pane`: an AI pane, which is never touched (the sites there use human checks that object to it).
pub fn should_block(request_url: &str, page_url: &str, enabled: bool, pane: bool) -> bool {
    if !enabled || pane {
        return false;
    }
    let (Some(target), Some(page)) = (host_of(request_url), host_of(page_url)) else {
        return false;
    };
    if AUTH_HOSTS
        .iter()
        .any(|a| page == *a || page.ends_with(&format!(".{a}")))
    {
        return false;
    }
    site_of(&target) != site_of(&page) && host_blocked(&target)
}

/// The engine's request filters: one for each listed host and one for its subdomains, so the
/// engine only calls us for requests that could be blocked.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn filters() -> Vec<String> {
    hosts()
        .into_iter()
        .flat_map(|h| [format!("*://{h}/*"), format!("*://*.{h}/*")])
        .collect()
}

// ---- counting what was blocked ---------------------------------------------------------------

#[derive(Default)]
struct Tally {
    pending: u32,
    last: Option<Instant>,
}

/// How many requests each page has had blocked since the interface was last told.
#[derive(Default)]
pub struct Counts(Mutex<HashMap<String, Tally>>);

impl Counts {
    /// Notes one blocked request. Returns a number to pass on when it is time to, at most once per
    /// `REPORT_EVERY` for a page.
    pub fn add(&self, label: &str, now: Instant) -> Option<u32> {
        let mut all = guard(&self.0);
        let t = all.entry(label.to_string()).or_default();
        t.pending += 1;
        if t.last
            .is_none_or(|last| now.duration_since(last) >= REPORT_EVERY)
        {
            t.last = Some(now);
            return Some(std::mem::take(&mut t.pending));
        }
        None
    }

    /// Whatever has not been passed on yet.
    pub fn take(&self, label: &str) -> u32 {
        guard(&self.0)
            .get_mut(label)
            .map_or(0, |t| std::mem::take(&mut t.pending))
    }
}

fn tell(app: &AppHandle, label: &str, count: u32) {
    if count > 0 {
        util::emit_main(
            app,
            "view://blocked",
            json!({ "label": label, "count": count }),
        );
    }
}

/// Passes on what is still waiting (when a page has finished loading).
pub fn flush(app: &AppHandle, label: &str) {
    if let Some(counts) = app.try_state::<Counts>() {
        tell(app, label, counts.take(label));
    }
}

#[cfg_attr(not(windows), allow(dead_code))] // only the Windows engine reports requests
fn blocked_one(app: &AppHandle, label: &str) {
    if let Some(counts) = app.try_state::<Counts>() {
        if let Some(n) = counts.add(label, Instant::now()) {
            tell(app, label, n);
        }
    }
}

/// Starts watching the requests of a page view.
pub fn attach(app: &AppHandle, wv: &Webview) {
    platform::attach(app, wv);
}

#[cfg(windows)]
mod platform {
    #![allow(unsafe_code)]
    use super::{blocked_one, filters, should_block};
    use crate::store::Store;
    use tauri::{AppHandle, Manager, Webview};
    use webview2_com::{
        take_pwstr,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_2, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        },
        WebResourceRequestedEventHandler,
    };
    use windows_core::{Interface, HSTRING, PWSTR};

    pub fn attach(app: &AppHandle, wv: &Webview) {
        let (app, label) = (app.clone(), wv.label().to_string());
        let pane = label.starts_with("pane-");
        let _ = wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller; every call
            // below is on objects the engine hands us, with places it can write to.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                let Ok(environment) = core.cast::<ICoreWebView2_2>().and_then(|c| c.Environment())
                else {
                    return;
                };
                let source = core.clone();
                let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    // A page load itself is never stopped, only what a page asks for.
                    let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                    args.ResourceContext(&mut context)?;
                    if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                        return Ok(());
                    }
                    let mut uri = PWSTR::null();
                    args.Request()?.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    let mut page = PWSTR::null();
                    source.Source(&mut page)?;
                    let page = take_pwstr(page);
                    let enabled = app
                        .try_state::<Store>()
                        .is_none_or(|s| s.flag("blockTrackers", true));
                    if should_block(&uri, &page, enabled, pane) {
                        let response = environment.CreateWebResourceResponse(
                            None,
                            403,
                            &HSTRING::from("Blocked by Threadix"),
                            &HSTRING::new(),
                        )?;
                        args.SetResponse(&response)?;
                        blocked_one(&app, &label);
                    }
                    Ok(())
                }));
                for filter in filters() {
                    let _ = core.AddWebResourceRequestedFilter(
                        &HSTRING::from(filter),
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    );
                }
                let mut token = 0;
                let _ = core.add_WebResourceRequested(&handler, &mut token);
            }
        });
    }
}

#[cfg(not(windows))]
mod platform {
    use tauri::{AppHandle, Webview};
    pub fn attach(_: &AppHandle, _: &Webview) {}
}

#[cfg(test)]
#[path = "trackers_tests.rs"]
mod trackers_tests;
