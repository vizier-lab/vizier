//! Silencing a browser window. Each platform's webview mutes the whole page, its frames
//! included.

use tauri::WebviewWindow;

pub fn set_muted(window: &WebviewWindow, muted: bool) {
    let queued = window.with_webview(move |platform| platform_set(platform, muted));
    if let Err(e) = queued {
        tracing::warn!("could not set the browser's sound: {e}");
    }
}

#[cfg(windows)]
fn platform_set(platform: tauri::webview::PlatformWebview, muted: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use ::windows::core::Interface;

    // SAFETY: called on the webview's own thread, with a controller it owns.
    let set = unsafe {
        platform
            .controller()
            .CoreWebView2()
            .and_then(|core| core.cast::<ICoreWebView2_8>())
            .and_then(|core| core.SetIsMuted(muted))
    };
    if let Err(e) = set {
        tracing::warn!("could not set the browser's sound: {e}");
    }
}

#[cfg(target_os = "macos")]
fn platform_set(platform: tauri::webview::PlatformWebview, muted: bool) {
    use objc2::{msg_send, runtime::NSObjectProtocol, sel};
    use objc2_web_kit::WKWebView;

    // WebKit has no public way to mute a page. This is the one Safari uses, asked for only
    // where it exists.
    // SAFETY: `inner` is the window's WKWebView, and this runs on the main thread. The argument
    // is WebKit's set of muted media, where 1 is audio.
    unsafe {
        let view: &WKWebView = &*platform.inner().cast();
        if view.respondsToSelector(sel!(_setPageMuted:)) {
            let _: () = msg_send![view, _setPageMuted: usize::from(muted)];
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
fn platform_set(platform: tauri::webview::PlatformWebview, muted: bool) {
    use webkit2gtk::WebViewExt;

    platform.inner().set_is_muted(muted);
}
