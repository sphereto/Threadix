//! Address bar support: search suggestions, and a picture of the page to show behind the dropdown
//! (native page views would otherwise cover it, so they are hidden while it is open).

use std::time::Duration;
use tauri::{AppHandle, Manager};

#[cfg(windows)]
fn fetch(query: &str) -> Option<Vec<String>> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(2500)))
        .tls_config(tls)
        .build()
        .into();
    let body = agent
        .get("https://www.google.com/complete/search")
        .query("client", "chrome")
        .query("ie", "utf-8")
        .query("oe", "utf-8")
        .query("q", query)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .ok()?;
    Some(parse(&body))
}

#[cfg(not(windows))]
fn fetch(_query: &str) -> Option<Vec<String>> {
    None
}

/// The reply is `["typed", ["suggestion", ...], ...]`. Anything else gives no suggestions.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse(body: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let kinds = v.get(4).and_then(|m| m.get("google:suggesttype"));
    let Some(list) = v.get(1).and_then(|l| l.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .enumerate()
        // "NAVIGATION" entries are addresses, not searches.
        .filter(|(i, _)| {
            kinds.and_then(|k| k.get(i)).and_then(|k| k.as_str()) != Some("NAVIGATION")
        })
        .filter_map(|(_, s)| s.as_str())
        .take(8)
        .map(str::to_owned)
        .collect()
}

#[tauri::command]
pub async fn search_suggest(query: String) -> Result<Vec<String>, String> {
    if query.trim().is_empty() || query.len() > 200 {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || fetch(&query).unwrap_or_default())
        .await
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
mod win {
    #![allow(unsafe_code)]
    use std::sync::mpsc::Sender;
    use tauri::webview::PlatformWebview;
    use webview2_com::{CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::*};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};

    fn read_all(stream: &IStream) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        // SAFETY: the buffer outlives each call and its true length is passed.
        unsafe {
            stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
            loop {
                let mut read = 0u32;
                stream
                    .Read(
                        chunk.as_mut_ptr().cast(),
                        chunk.len() as u32,
                        Some(&mut read),
                    )
                    .ok()
                    .ok()?;
                if read == 0 {
                    return Some(out);
                }
                out.extend_from_slice(chunk.get(..read as usize)?);
            }
        }
    }

    pub(super) fn capture(
        platform: &PlatformWebview,
        tx: Sender<Vec<u8>>,
    ) -> windows_core::Result<()> {
        // SAFETY: called from `with_webview`, on the thread that owns the controller.
        unsafe {
            let core = platform.controller().CoreWebView2()?;
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let result = stream.clone();
            let done = CapturePreviewCompletedHandler::create(Box::new(move |status| {
                if status.is_ok() {
                    if let Some(bytes) = read_all(&result) {
                        let _ = tx.send(bytes);
                    }
                }
                Ok(())
            }));
            core.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
                &stream,
                &done,
            )
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= c.len() {
                let index = (n >> (18 - 6 * i)) & 63;
                out.push(T.get(index as usize).map_or('=', |b| char::from(*b)));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A still picture of a page, as a `data:` address. `None` if the engine does not answer quickly.
#[tauri::command]
pub async fn view_snapshot(app: AppHandle, label: String) -> Result<Option<String>, String> {
    if !(label.starts_with("tab-") || label.starts_with("pane-")) {
        return Err("Not a page.".into());
    }
    let wv = app.get_webview(&label).ok_or("That page is gone.")?;
    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        wv.with_webview(move |platform| {
            let _ = win::capture(&platform, tx);
        })
        .map_err(|e| e.to_string())?;
        let bytes = tauri::async_runtime::spawn_blocking(move || {
            rx.recv_timeout(Duration::from_millis(300)).ok()
        })
        .await
        .map_err(|e| e.to_string())?;
        Ok(bytes.map(|b| format!("data:image/jpeg;base64,{}", base64(&b))))
    }
    #[cfg(not(windows))]
    {
        let _ = (wv, Duration::ZERO);
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{base64, parse};

    #[test]
    fn reads_suggestions_and_skips_addresses() {
        let body = r#"["ho",["how to","home.example"],["",""],[],{"google:suggesttype":["QUERY","NAVIGATION"]}]"#;
        assert_eq!(parse(body), vec!["how to".to_string()]);
        assert!(parse("<html>").is_empty());
    }

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
    }
}
