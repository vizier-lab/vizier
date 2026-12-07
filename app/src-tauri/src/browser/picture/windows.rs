//! WebView2's `CapturePreview`.

use std::sync::{Arc, Mutex};

use tauri::WebviewWindow;
use webview2_com::{
    CapturePreviewCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
    },
};
use ::windows::Win32::{
    Foundation::E_FAIL,
    System::Com::{IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET},
    UI::Shell::SHCreateMemStream,
};

use super::{Done, Format, PagePicture, Picture};

pub struct WebView2;

impl PagePicture for WebView2 {
    fn start(&self, window: &WebviewWindow, format: Format, done: Done) -> Result<(), String> {
        let done = Arc::new(Mutex::new(Some(done)));
        let answer = move |result: Result<Picture, String>| {
            if let Some(done) = done.lock().ok().and_then(|mut done| done.take()) {
                let _ = done.send(result);
            }
        };
        let (kind, mime) = match format {
            Format::Png => (COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, "image/png"),
            Format::Jpeg => (COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, "image/jpeg"),
        };
        window
            .with_webview(move |platform| {
                let failed = answer.clone();
                // SAFETY: called on the webview's own thread, with a controller it owns; the
                // stream is kept alive by the handler until the capture is done.
                let started = unsafe {
                    (|| -> ::windows::core::Result<()> {
                        let core = platform.controller().CoreWebView2()?;
                        let stream = SHCreateMemStream(None).ok_or_else(|| ::windows::core::Error::from(E_FAIL))?;
                        let kept = stream.clone();
                        let handler = CapturePreviewCompletedHandler::create(Box::new(move |captured| {
                            let bytes = captured.and_then(|()| read(&kept)).map_err(|e| e.to_string());
                            answer(bytes.map(|bytes| Picture { mime, bytes }));
                            Ok(())
                        }));
                        core.CapturePreview(kind, &stream, &handler)
                    })()
                };
                if let Err(e) = started {
                    failed(Err(e.to_string()));
                }
            })
            .map_err(|e| e.to_string())
    }
}

fn read(stream: &IStream) -> ::windows::core::Result<Vec<u8>> {
    // SAFETY: the stream is a memory stream this module made; `read` is bounded by the size of
    // the buffer it is given.
    unsafe {
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0u8; stat.cbSize as usize];
        let mut read = 0u32;
        stream.Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, Some(&mut read)).ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}
