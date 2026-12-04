//! App startup and the main window.

use crate::{
    host::SessionHost, host_dir, logging, single, state::AppState, window_state, workspace,
};
use tauri::{
    webview::WebviewBuilder, window::WindowBuilder, App, AppHandle, LogicalPosition, LogicalSize,
    Manager, WebviewUrl, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use threadix_security::keystore::Keystore;
use threadix_storage::{paths::DataPaths, settings::SettingsStore};

const MIN_SIZE: (f64, f64) = (720.0, 480.0);
const DEFAULT_SIZE: (f64, f64) = (1280.0, 800.0);

type SetupResult = Result<(), Box<dyn std::error::Error>>;

pub fn setup(app: &mut App) -> SetupResult {
    let paths = DataPaths::resolve()?;
    paths.ensure()?;
    logging::init(&paths.logs());
    log::info!(
        "Threadix {} starting ({:?} edition, WebView {})",
        env!("CARGO_PKG_VERSION"),
        paths.edition(),
        tauri::webview_version().unwrap_or_else(|_| "unknown".into())
    );

    // One copy per data folder: two would overwrite each other's vault.
    match single::acquire(&paths.lock_file()) {
        single::Guard::Held(file) => std::mem::forget(file), // held until the process ends
        single::Guard::Unavailable => {}
        single::Guard::Busy => {
            app.dialog()
                .message("Threadix is already open.")
                .title("Threadix")
                .kind(MessageDialogKind::Info)
                .show(|_| std::process::exit(0));
            return Ok(());
        }
    }

    let settings = SettingsStore::load(paths.settings())?;
    let keystore = Keystore::open(paths.config())?;
    let host_dir = app
        .path()
        .app_local_data_dir()?
        .join(format!("webview-{}", host_dir::key_for(paths.root())));
    let host = SessionHost::new(app.handle().clone(), host_dir.clone());
    let state = AppState::new(paths, host_dir, host, keystore, settings);
    // Nothing is open yet, so anything in the host folder is a leftover.
    workspace::wipe_leftovers(&state);
    app.manage(state.clone());

    create_window(app, &state)?;
    workspace::spawn_background(app.handle().clone());
    Ok(())
}

fn create_window(app: &App, state: &AppState) -> SetupResult {
    let place = state
        .settings()
        .window
        .filter(|w| window_state::on_screen(&window_state::monitors(app.handle()), w));
    let (w, h) = place.map_or(DEFAULT_SIZE, |p| (p.w.max(MIN_SIZE.0), p.h.max(MIN_SIZE.1)));

    let mut builder = WindowBuilder::new(app, "main")
        .title("Threadix")
        .inner_size(w, h)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1);
    builder = match place {
        Some(p) => builder.position(p.x, p.y),
        None => builder.center(),
    };
    if state.settings().custom_titlebar {
        // The interface draws its own title bar. `shadow` keeps the window outline and rounded corners.
        builder = builder.decorations(false).shadow(true);
    }
    let window = builder.build()?;
    if place.is_some_and(|p| p.maximized) {
        let _ = window.maximize();
    }

    // Our own UI: the only webview allowed to call into Rust (see capabilities/default.json).
    window.add_child(
        // The UI uses HTML5 drag and drop (reordering tabs), which needs the native handler off.
        WebviewBuilder::new("ui", WebviewUrl::App("index.html".into())).disable_drag_drop_handler(),
        LogicalPosition::new(0.0, 0.0),
        LogicalSize::new(w, h),
    )?;
    fit_ui(app.handle());

    let handle = app.handle().clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Resized(_) => fit_ui(&handle),
        WindowEvent::CloseRequested { api, .. } => {
            let state = handle.state::<AppState>().inner().clone();
            // First request: save, wipe, then exit. A second one (the save is hanging) closes at once.
            if state.begin_shutdown() {
                api.prevent_close();
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    workspace::shutdown(&h, &state).await;
                    h.exit(0);
                });
            }
        }
        _ => {}
    });
    Ok(())
}

/// Child webviews don't follow the window on their own: keep the UI filling it.
fn fit_ui(app: &AppHandle) {
    let (Some(window), Some(ui)) = (app.get_window("main"), app.get_webview("ui")) else {
        return;
    };
    if let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) {
        let _ = ui.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = ui.set_size(LogicalSize::new(
            f64::from(size.width) / scale,
            f64::from(size.height) / scale,
        ));
    }
}
