//! What Chromium is told about an agent's window beside its page: its sound, and that it is
//! seen. Both act on the whole page, its frames included, the same way on every platform.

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

/// The window is never on screen, but the card shows it: the page must keep drawing, its video
/// included, as a page in view does.
pub fn keep_shown(window: &WebviewWindow) {
    let queued = window.with_cef_webview(|webview| {
        if let Some(host) = webview.browser().host() {
            host.was_hidden(0);
        }
    });
    if let Err(e) = queued {
        tracing::warn!("could not keep the browser's page drawing: {e}");
    }
}
