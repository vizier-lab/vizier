//! A picture of a page, taken by each platform's own webview.

use std::time::Duration;

use tauri::WebviewWindow;
use tokio::sync::oneshot;

use super::tools::Fail;

#[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// For pictures that are kept.
    Png,
    /// For live frames. A platform that cannot encode it answers PNG.
    Jpeg,
}

pub struct Picture {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

pub type Done = oneshot::Sender<Result<Picture, String>>;

pub trait PagePicture: Send + Sync {
    /// Start a picture of the visible page; `done` gets it when the webview has drawn it.
    fn start(&self, window: &WebviewWindow, format: Format, done: Done) -> Result<(), String>;
}

fn platform() -> &'static dyn PagePicture {
    #[cfg(windows)]
    {
        &windows::WebView2
    }
    #[cfg(target_os = "macos")]
    {
        &macos::WebKit
    }
    #[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    {
        &linux::WebKitGtk
    }
}

pub async fn take(window: &WebviewWindow, format: Format) -> Result<Picture, Fail> {
    let (done, picture) = oneshot::channel();
    let failed = |e: String| Fail::new("unsupported", format!("no picture of the page: {e}"));
    platform().start(window, format, done).map_err(failed)?;
    tokio::time::timeout(Duration::from_secs(10), picture)
        .await
        .map_err(|_| failed("it took too long".into()))?
        .map_err(|_| failed("the browser closed".into()))?
        .map_err(failed)
}
