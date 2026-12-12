use serde_json::{json, Value};
use std::{collections::HashSet, sync::Mutex};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Manager};

/// `System::new()` can fail since sysinfo 0.40, so the handle is optional: a failed start-up never
/// panics, it only means the memory figure reads 0 until the system answers.
pub struct Stats(pub Mutex<Option<System>>);

impl Default for Stats {
    fn default() -> Self {
        Self(Mutex::new(System::new().ok()))
    }
}

/// The window starts hidden and is shown once the UI has painted its first frame.
#[tauri::command]
pub async fn app_ready(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn app_info() -> Result<Value, String> {
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "tauri": tauri::VERSION,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "portable": crate::portable::is_portable(),
    }))
}

/// Memory used by Threadix *including* its webview helper processes.
#[tauri::command]
pub async fn app_stats(stats: tauri::State<'_, Stats>) -> Result<Value, String> {
    let mut guard = stats.0.lock().unwrap();
    if guard.is_none() {
        *guard = System::new().ok();
    }
    let Some(sys) = guard.as_mut() else {
        return Ok(json!({ "memoryBytes": 0, "processes": 0 }));
    };
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let me = Pid::from_u32(std::process::id());
    let mut family: HashSet<Pid> = HashSet::from([me]);
    loop {
        let mut grew = false;
        for (pid, p) in sys.processes() {
            if !family.contains(pid) && p.parent().is_some_and(|pp| family.contains(&pp)) {
                family.insert(*pid);
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    let bytes: u64 = family
        .iter()
        .filter_map(|p| sys.process(*p))
        .map(|p| p.memory())
        .sum();
    Ok(json!({ "memoryBytes": bytes, "processes": family.len() }))
}

#[tauri::command]
pub async fn win_minimize(app: AppHandle) -> Result<(), String> {
    app.get_window("main")
        .ok_or("no window")?
        .minimize()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn win_toggle_maximize(app: AppHandle) -> Result<bool, String> {
    let w = app.get_window("main").ok_or("no window")?;
    if w.is_maximized().unwrap_or(false) {
        w.unmaximize().map_err(|e| e.to_string())?;
    } else {
        w.maximize().map_err(|e| e.to_string())?;
    }
    w.is_maximized().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn win_is_maximized(app: AppHandle) -> Result<bool, String> {
    app.get_window("main")
        .ok_or("no window")?
        .is_maximized()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn win_close(app: AppHandle) -> Result<(), String> {
    app.get_window("main")
        .ok_or("no window")?
        .close()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_external(url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https" | "mailto") {
        return Err("unsupported scheme".into());
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn app_quit(app: AppHandle) -> Result<(), String> {
    app.exit(0);
    Ok(())
}
