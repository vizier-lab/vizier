//! WebKitGTK's snapshot, written out as PNG. Cairo has no JPEG encoder, so live frames are PNG
//! here too.

use tauri::WebviewWindow;
use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};

use super::{Done, Format, PagePicture, Picture};

pub struct WebKitGtk;

impl PagePicture for WebKitGtk {
    fn start(&self, window: &WebviewWindow, _format: Format, done: Done) -> Result<(), String> {
        window
            .with_webview(move |platform| {
                platform.inner().snapshot(
                    SnapshotRegion::Visible,
                    SnapshotOptions::NONE,
                    gio::Cancellable::NONE,
                    move |surface| {
                        let picture = surface.map_err(|e| e.to_string()).and_then(|surface| {
                            let mut bytes = Vec::new();
                            surface.write_to_png(&mut bytes).map_err(|e| e.to_string())?;
                            Ok(Picture {
                                mime: "image/png",
                                bytes,
                            })
                        });
                        let _ = done.send(picture);
                    },
                );
            })
            .map_err(|e| e.to_string())
    }
}
