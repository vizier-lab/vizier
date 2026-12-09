//! Silencing a browser window. Chromium mutes the whole page, its frames included, the same way
//! on every platform.

use cef::{ImplBrowser as _, ImplBrowserHost as _};
use tauri::WebviewWindow;
use tauri_runtime_cef::WebviewCefExt as _;

pub fn set_muted(window: &WebviewWindow, muted: bool) {
    let queued = window.with_cef_webview(move |webview| {
        if let Some(host) = webview.browser().host() {
            host.set_audio_muted(i32::from(muted));
        }
    });
    if let Err(e) = queued {
        tracing::warn!("could not set the browser's sound: {e}");
    }
}
