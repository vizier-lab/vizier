//! What an agent's pages download: staged in the workspace, then handed to the WebUI on the
//! next result, which uploads it into the conversation's files.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, Weak},
};

use base64::Engine as _;
use serde_json::json;
use tauri::{DynRuntime, Webview, webview::DownloadEvent};

use super::{
    Download, Key, Tab,
    manager::BrowserManager,
    tools::{Blob, Done},
};
use crate::desktop::safe_filename;

/// Larger files are not passed through the window.
const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Downloads still running, by window and address.
#[derive(Default)]
pub struct Staging {
    running: Mutex<HashMap<(String, String), PathBuf>>,
}

impl Staging {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), PathBuf>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn forget(&self, tabs: &[Tab]) {
        self.map().retain(|(window, _), _| !tabs.iter().any(|tab| &tab.label == window));
    }
}

/// A name in `dir` that no other download has.
fn free_path(dir: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    let mut path = dir.join(name);
    let mut n = 2;
    while taken(&path) {
        path = dir.join(format!("{stem} ({n}){extension}"));
        n += 1;
    }
    path
}

pub fn handler(
    manager: Weak<BrowserManager>,
    key: Key,
) -> impl Fn(Webview<DynRuntime>, DownloadEvent<'_>) -> bool + Send + Sync + 'static {
    move |webview, event| {
        let Some(manager) = manager.upgrade() else { return false };
        let window = webview.label().to_string();
        match event {
            DownloadEvent::Requested { url, destination } => {
                let dir = manager.downloads_dir(&key);
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    tracing::warn!("cannot stage a download: {e}");
                    return false;
                }
                let name = destination
                    .file_name()
                    .map(|name| safe_filename(&name.to_string_lossy()))
                    .unwrap_or_else(|| "download".into());
                let mut running = manager.staging.map();
                *destination = free_path(&dir, &name, |path| path.exists() || running.values().any(|p| p == path));
                running.insert((window, url.to_string()), destination.clone());
                true
            }
            DownloadEvent::Finished { url, path, success } => {
                let staged = manager.staging.map().remove(&(window, url.to_string()));
                // macOS reports no path here, so the one chosen when it started is used.
                let Some(path) = path.or(staged) else { return true };
                if success && let Some(browser) = manager.registry().get_mut(&key) {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    browser.downloads.push(Download { name, path });
                }
                true
            }
            _ => true,
        }
    }
}

/// Put finished downloads on a result and delete the staged copies.
pub fn hand_over(finished: Vec<Download>, done: &mut Done) {
    let mut handed = vec![];
    let mut too_large = vec![];
    for download in finished {
        let size = std::fs::metadata(&download.path).map(|m| m.len()).unwrap_or(0);
        if size > MAX_BYTES {
            too_large.push(download.name);
        } else {
            match std::fs::read(&download.path) {
                // An empty file cannot be uploaded.
                Ok(bytes) if !bytes.is_empty() => {
                    handed.push(download.name.clone());
                    done.blobs.push(Blob {
                        name: download.name,
                        mime: "application/octet-stream".into(),
                        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
                        see: false,
                    });
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("cannot read a download: {e}"),
            }
        }
        let _ = std::fs::remove_file(&download.path);
    }
    if !handed.is_empty() {
        done.result["downloads"] = json!(handed);
    }
    if !too_large.is_empty() {
        done.result["downloads_too_large"] = json!(too_large);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_download_of_one_name_is_numbered() {
        let dir = Path::new("/d");
        let taken = [dir.join("report.pdf"), dir.join("report (2).pdf")];
        let path = free_path(dir, "report.pdf", |p| taken.iter().any(|t| t == p));
        assert_eq!(path, dir.join("report (3).pdf"));
        assert_eq!(free_path(dir, ".env", |_| false), dir.join(".env"));
    }
}
