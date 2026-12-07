//! WKWebView's `takeSnapshot`, re-encoded through `NSBitmapImageRep`.

use std::cell::Cell;

use block2::RcBlock;
use objc2::{AnyThread, runtime::AnyObject};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::WKWebView;
use tauri::WebviewWindow;

use super::{Done, Format, PagePicture, Picture};

pub struct WebKit;

impl PagePicture for WebKit {
    fn start(&self, window: &WebviewWindow, format: Format, done: Done) -> Result<(), String> {
        window
            .with_webview(move |platform| {
                let done = Cell::new(Some(done));
                let block = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                    if let Some(done) = done.take() {
                        // SAFETY: WebKit hands either a valid image or a valid error.
                        let picture = unsafe { encode(image.as_ref(), error.as_ref(), format) };
                        let _ = done.send(picture);
                    }
                });
                // SAFETY: `inner` is the window's WKWebView, and this runs on the main thread.
                unsafe {
                    let view: &WKWebView = &*platform.inner().cast();
                    view.takeSnapshotWithConfiguration_completionHandler(None, &block);
                }
            })
            .map_err(|e| e.to_string())
    }
}

unsafe fn encode(image: Option<&NSImage>, error: Option<&NSError>, format: Format) -> Result<Picture, String> {
    let Some(image) = image else {
        return Err(error.map_or_else(|| "no image".to_string(), |e| e.localizedDescription().to_string()));
    };
    let tiff = image.TIFFRepresentation().ok_or("no bitmap")?;
    let bitmap = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff).ok_or("no bitmap")?;
    let (kind, mime) = match format {
        Format::Png => (NSBitmapImageFileType::PNG, "image/png"),
        Format::Jpeg => (NSBitmapImageFileType::JPEG, "image/jpeg"),
    };
    let properties = NSDictionary::<NSString, AnyObject>::new();
    // SAFETY: an empty property dictionary is valid for both types.
    let data = unsafe { bitmap.representationUsingType_properties(kind, &properties) }.ok_or("not encoded")?;
    Ok(Picture {
        mime,
        bytes: data.to_vec(),
    })
}
