//! Our own right-click menu for pages: the engine says what its menu would hold, the interface
//! draws it, and the engine still carries out the chosen command (so paste and spelling work).

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use std::cell::RefCell;
    use std::collections::HashMap;

    use serde_json::{json, Value};
    use tauri::{AppHandle, Webview};
    use webview2_com::{
        take_pwstr, ContextMenuRequestedEventHandler, Microsoft::Web::WebView2::Win32::*,
    };
    use windows::Win32::Foundation::POINT;
    use windows_core::{Interface, BOOL, PWSTR};

    type Held = (
        ICoreWebView2ContextMenuRequestedEventArgs,
        ICoreWebView2Deferral,
    );

    thread_local! {
        /// Open menus. The engine's objects belong to the view's thread, so they stay here.
        static OPEN: RefCell<HashMap<String, Held>> = RefCell::new(HashMap::new());
    }

    /// Ends the menu of one page. A negative command means nothing was chosen.
    pub(super) fn finish(label: &str, command: i32) {
        if let Some((args, deferral)) = OPEN.with(|o| o.borrow_mut().remove(label)) {
            // SAFETY: both objects were made on this thread.
            unsafe {
                if command >= 0 {
                    let _ = args.SetSelectedCommandId(command);
                }
                let _ = deferral.Complete();
            }
        }
    }

    unsafe fn text(get: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> String {
        let mut raw = PWSTR::null();
        match get(&mut raw) {
            Ok(()) => take_pwstr(raw),
            Err(_) => String::new(),
        }
    }

    unsafe fn read(
        args: &ICoreWebView2ContextMenuRequestedEventArgs,
    ) -> windows_core::Result<Value> {
        let target = args.ContextMenuTarget()?;
        let mut at = POINT::default();
        args.Location(&mut at)?;
        let mut editable = BOOL::default();
        target.IsEditable(&mut editable)?;
        let list = args.MenuItems()?;
        let mut count = 0u32;
        list.Count(&mut count)?;
        let mut items = Vec::new();
        for i in 0..count {
            let item = list.GetValueAtIndex(i)?;
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
            item.Kind(&mut kind)?;
            if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
                continue;
            }
            let mut id = 0i32;
            item.CommandId(&mut id)?;
            let mut enabled = BOOL::default();
            item.IsEnabled(&mut enabled)?;
            items.push(json!({
                "cmd": id,
                "name": text(|p| item.Name(p)),
                "label": text(|p| item.Label(p)).replace('&', ""),
                "enabled": enabled.as_bool(),
                "sep": kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            }));
        }
        Ok(json!({
            "x": at.x,
            "y": at.y,
            "editable": editable.as_bool(),
            "link": text(|p| target.LinkUri(p)),
            "selection": text(|p| target.SelectionText(p)),
            "items": items,
        }))
    }

    pub(super) fn attach(app: &AppHandle, wv: &Webview) {
        let app = app.clone();
        let label = wv.label().to_string();
        let _ = wv.with_webview(move |platform| {
            // SAFETY: `with_webview` runs this on the thread that owns the controller.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                // An engine too old for this keeps its own menu.
                let Ok(core) = core.cast::<ICoreWebView2_11>() else {
                    return;
                };
                let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    finish(&label, -1);
                    let mut menu = read(&args)?;
                    menu["label"] = json!(label);
                    let deferral = args.GetDeferral()?;
                    args.SetHandled(true)?;
                    OPEN.with(|o| o.borrow_mut().insert(label.clone(), (args, deferral)));
                    crate::util::emit_main(&app, "view://context-menu", menu);
                    Ok(())
                }));
                let mut token = 0i64;
                let _ = core.add_ContextMenuRequested(&handler, &mut token);
            }
        });
    }
}

pub fn attach(app: &tauri::AppHandle, wv: &tauri::Webview) {
    #[cfg(windows)]
    win::attach(app, wv);
    #[cfg(not(windows))]
    let _ = (app, wv);
}

#[tauri::command]
pub async fn context_menu_choose(
    app: tauri::AppHandle,
    label: String,
    command: i32,
) -> Result<(), String> {
    use tauri::Manager;
    let wv = app.get_webview(&label).ok_or("That page is gone.")?;
    #[cfg(windows)]
    wv.with_webview(move |_| win::finish(&label, command))
        .map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let _ = (wv, command);
    Ok(())
}
