//! Find in page: the engine searches and highlights, our own bar drives it.

use tauri::{AppHandle, Manager, Webview};

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use serde_json::json;
    use tauri::webview::PlatformWebview;
    use tauri::{AppHandle, Webview};
    use webview2_com::{
        FindMatchCountChangedEventHandler, FindStartCompletedHandler,
        Microsoft::Web::WebView2::Win32::*,
    };
    use windows_core::{Interface, HSTRING};

    pub(super) fn attach(app: &AppHandle, wv: &Webview) {
        let app = app.clone();
        let label = wv.label().to_string();
        let _ = wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                let Ok(find) = core.cast::<ICoreWebView2_28>().and_then(|c| c.Find()) else {
                    return;
                };
                let handler =
                    FindMatchCountChangedEventHandler::create(Box::new(move |find, _| {
                        if let Some(find) = find {
                            let mut count = 0;
                            find.MatchCount(&mut count)?;
                            crate::util::emit_main(
                                &app,
                                "view://find",
                                json!({ "label": label, "count": count }),
                            );
                        }
                        Ok(())
                    }));
                let mut token = 0i64;
                let _ = find.add_MatchCountChanged(&handler, &mut token);
            }
        });
    }

    /// An empty term stops. Step 0 starts a search, 1 goes on, -1 goes back.
    pub(super) fn run(
        platform: &PlatformWebview,
        term: &str,
        step: i32,
    ) -> windows_core::Result<()> {
        // SAFETY: called from `with_webview`, on the thread that owns the controller.
        unsafe {
            let core = platform.controller().CoreWebView2()?;
            let find = core.cast::<ICoreWebView2_28>()?.Find()?;
            if term.is_empty() {
                return find.Stop();
            }
            match step.signum() {
                1 => find.FindNext(),
                -1 => find.FindPrevious(),
                _ => {
                    let options = core
                        .cast::<ICoreWebView2_2>()?
                        .Environment()?
                        .cast::<ICoreWebView2Environment15>()?
                        .CreateFindOptions()?;
                    options.SetFindTerm(&HSTRING::from(term))?;
                    options.SetSuppressDefaultFindDialog(true)?;
                    options.SetShouldHighlightAllMatches(true)?;
                    let done = FindStartCompletedHandler::create(Box::new(|_| Ok(())));
                    find.Start(&options, &done)
                }
            }
        }
    }
}

pub fn attach(app: &AppHandle, wv: &Webview) {
    #[cfg(windows)]
    win::attach(app, wv);
    #[cfg(not(windows))]
    let _ = (app, wv);
}

#[tauri::command]
pub async fn view_find(
    app: AppHandle,
    label: String,
    term: String,
    step: i32,
) -> Result<(), String> {
    if !(label.starts_with("tab-") || label.starts_with("pane-")) {
        return Err("Not a page.".into());
    }
    let wv = app.get_webview(&label).ok_or("That page is gone.")?;
    #[cfg(windows)]
    wv.with_webview(move |platform| {
        // An engine too old for this: the bar falls back to the page's own search.
        if win::run(&platform, &term, step).is_err() {
            let event = serde_json::json!({ "label": label, "unsupported": true });
            crate::util::emit_main(&app, "view://find", event);
        }
    })
    .map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let _ = (wv, term, step);
    Ok(())
}
