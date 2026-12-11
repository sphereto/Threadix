//! Native web views. Every tab and every AI pane is a real child webview of the
//! main window (Tauri multiwebview), positioned over a placeholder the React UI
//! lays out. This is the only way modern sites (claude.ai, chatgpt.com, …) load —
//! they refuse to be iframed.
use serde::Deserialize;
use serde_json::json;
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder},
    window::Color,
    AppHandle, LogicalPosition, LogicalSize, Manager, Position, Rect, Size, WebviewUrl,
};
use url::Url;

use crate::{
    content, downloads,
    store::Store,
    util::{self, is_content_label},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewCreate {
    label: String,
    url: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    visible: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewRect {
    label: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    visible: bool,
}

fn web_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|e| format!("bad url: {e}"))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        "about" if raw == "about:blank" => Ok(url),
        s => Err(format!("unsupported scheme: {s}")),
    }
}

fn page_background(app: &AppHandle) -> Color {
    match app.state::<Store>().string("theme").as_deref() {
        Some("light") => Color(244, 243, 239, 255),
        Some("dim") => Color(18, 19, 23, 255),
        _ => Color(8, 8, 10, 255),
    }
}

/// NOTE: must stay `async` — creating a webview from a sync command deadlocks on Windows.
#[tauri::command]
pub async fn view_create(app: AppHandle, args: ViewCreate) -> Result<(), String> {
    if !is_content_label(&args.label) {
        return Err("invalid view label".into());
    }
    if app.get_webview(&args.label).is_some() {
        return Ok(());
    }
    let window = app.get_window("main").ok_or("main window missing")?;
    let url = web_url(&args.url)?;
    let label = args.label.clone();

    let builder = WebviewBuilder::new(&label, WebviewUrl::External(url))
        .initialization_script(content::init_script(&app, &label))
        .background_color(page_background(&app))
        .zoom_hotkeys_enabled(true)
        .devtools(true)
        .on_navigation({
            let (app, label) = (app.clone(), label.clone());
            move |url| match url.scheme() {
                "http" | "https" | "about" | "blob" | "data" => {
                    util::emit_main(
                        &app,
                        "view://navigated",
                        json!({ "label": label, "url": url.as_str() }),
                    );
                    true
                }
                // Hand app-protocol links (mailto:, tel:) to the OS, block everything else.
                "mailto" | "tel" | "sms" => {
                    let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
                    false
                }
                _ => false,
            }
        })
        .on_page_load({
            let (app, label) = (app.clone(), label.clone());
            move |_wv, payload| {
                util::emit_main(
                    &app,
                    "view://load",
                    json!({
                        "label": label,
                        "url": payload.url().as_str(),
                        "loading": matches!(payload.event(), PageLoadEvent::Started),
                    }),
                );
            }
        })
        .on_document_title_changed({
            let (app, label) = (app.clone(), label.clone());
            move |_wv, title| {
                let title: String = title.chars().take(300).collect();
                util::emit_main(
                    &app,
                    "view://title",
                    json!({ "label": label, "title": title }),
                );
            }
        })
        .on_new_window({
            let (app, label) = (app.clone(), label.clone());
            move |url, features| {
                if !matches!(url.scheme(), "http" | "https") {
                    return NewWindowResponse::Deny;
                }
                // window.open() with explicit dimensions is an auth/payment popup:
                // let it run natively so window.opener keeps working. Everything
                // else (target=_blank, plain window.open) becomes a new tab.
                if features.size().is_some() {
                    return NewWindowResponse::Allow;
                }
                util::emit_main(
                    &app,
                    "view://new-window",
                    json!({ "label": label, "url": url.as_str() }),
                );
                NewWindowResponse::Deny
            }
        })
        .on_download({
            let app = app.clone();
            move |_wv, event| downloads::handle(&app, event)
        });

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(args.x, args.y),
            LogicalSize::new(args.w.max(1.0), args.h.max(1.0)),
        )
        .map_err(|e| e.to_string())?;
    if !args.visible {
        let _ = webview.hide();
    }
    Ok(())
}

/// Apply a whole frame of layout changes in a single IPC round-trip.
#[tauri::command]
pub async fn view_layout(app: AppHandle, items: Vec<ViewRect>) -> Result<(), String> {
    for it in items {
        let Some(wv) = app.get_webview(&it.label) else {
            continue;
        };
        if it.visible {
            let _ = wv.set_bounds(Rect {
                position: Position::Logical(LogicalPosition::new(it.x, it.y)),
                size: Size::Logical(LogicalSize::new(it.w.max(1.0), it.h.max(1.0))),
            });
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
    }
    Ok(())
}

fn content_view(app: &AppHandle, label: &str) -> Result<tauri::Webview, String> {
    if !is_content_label(label) {
        return Err("invalid view label".into());
    }
    app.get_webview(label)
        .ok_or_else(|| "view not found".to_string())
}

#[tauri::command]
pub async fn view_navigate(app: AppHandle, label: String, url: String) -> Result<(), String> {
    content_view(&app, &label)?
        .navigate(web_url(&url)?)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_reload(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .reload()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_stop(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .eval("window.stop()")
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_history(app: AppHandle, label: String, delta: i32) -> Result<(), String> {
    let d = delta.clamp(-1, 1);
    content_view(&app, &label)?
        .eval(format!("history.go({d})"))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_close(app: AppHandle, label: String) -> Result<(), String> {
    if let Ok(wv) = content_view(&app, &label) {
        let _ = wv.close();
    }
    Ok(())
}

/// Close every view whose label starts with `prefix` (all panes of a workstation tab).
#[tauri::command]
pub async fn view_close_prefix(app: AppHandle, prefix: String) -> Result<(), String> {
    if !is_content_label(&prefix) {
        return Err("invalid prefix".into());
    }
    for (label, wv) in app.webviews() {
        if label.starts_with(&prefix) && is_content_label(&label) {
            let _ = wv.close();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn view_focus(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .set_focus()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn view_devtools(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?.open_devtools();
    Ok(())
}

#[tauri::command]
pub async fn view_print(app: AppHandle, label: String) -> Result<(), String> {
    content_view(&app, &label)?
        .print()
        .map_err(|e| e.to_string())
}

/// Run UI-authored JavaScript in a page (used for the AI-pane prompt broadcast).
/// One-way only: the page gets no handle back to the app.
#[tauri::command]
pub async fn view_eval(app: AppHandle, label: String, js: String) -> Result<(), String> {
    if js.len() > 256 * 1024 {
        return Err("script too large".into());
    }
    content_view(&app, &label)?
        .eval(js)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ui_focus(app: AppHandle) -> Result<(), String> {
    if let Some(ui) = app.get_webview("ui") {
        ui.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod views_tests;
