//! Turning a person's upload into their profile photo: checked, then written again as a file of
//! its own, so nothing but the picture is kept (no place, camera or animation).

use std::io::Cursor;

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits,
    codecs::{jpeg::JpegEncoder, png::PngEncoder},
};

use super::{ServiceError, Services, users::fail};
use crate::{
    auth::Principal,
    storage::{cleanup::CleanupStorage, upload::UploadStorage},
};

pub(crate) const MAX_BYTES: u64 = 2 * 1024 * 1024;
const MIN_SIDE: u32 = 64;
const MAX_SIDE: u32 = 1024;
const MAX_ALLOC: u64 = 32 * 1024 * 1024;

fn refuse(status: u16, code: &str, message: &str) -> ServiceError {
    ServiceError::Invalid { status, message: message.into(), code: Some(code.into()) }
}

pub(crate) fn not_found() -> ServiceError {
    refuse(422, "photo_not_found", "The photo was not found.")
}

fn bad_photo() -> ServiceError {
    refuse(422, "bad_photo", "Use a square PNG, JPEG or WebP picture of 64 to 1,024 pixels.")
}

/// The picture in `bytes` and nothing else of them, as JPEG, or PNG when something shows
/// through. The size is read before any pixel.
fn redrawn(bytes: &[u8]) -> Result<(Vec<u8>, &'static str), ServiceError> {
    let format = image::guess_format(bytes)
        .ok()
        .filter(|f| matches!(f, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP))
        .ok_or_else(bad_photo)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| bad_photo())?;
    let (width, height) = decoder.dimensions();
    if width != height || !(MIN_SIDE..=MAX_SIDE).contains(&width) {
        return Err(bad_photo());
    }
    let orientation = decoder.orientation().map_err(|_| bad_photo())?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| bad_photo())?;
    picture.apply_orientation(orientation);

    let mut out = Vec::new();
    let rgba = picture.to_rgba8();
    let written = if rgba.pixels().any(|p| p.0[3] < u8::MAX) {
        rgba.write_with_encoder(PngEncoder::new(&mut out)).map(|()| "photo.png")
    } else {
        picture.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut out, 88)).map(|()| "photo.jpg")
    };
    let name = written.map_err(|e| fail("Failed to keep the photo", e))?;
    Ok((out, name))
}

/// Make a photo of upload `file_id`, which must be `who`'s own. Answers the new file's id.
pub(crate) async fn make(s: &Services, who: &Principal, file_id: &str) -> Result<String, ServiceError> {
    let deps = s.deps();
    let access = deps
        .storage
        .upload_access(file_id)
        .await
        .map_err(|e| fail("Failed to read the photo", e))?;
    if access.owner.as_deref() != Some(who.user_id.as_str()) {
        return Err(not_found());
    }
    let Ok(Some(blob)) = deps.file_manager.locate(file_id).await else {
        return Err(not_found());
    };
    if blob.meta.size > MAX_BYTES {
        return Err(refuse(413, "photo_too_large", "The photo is larger than 2 MB."));
    }
    let (_, bytes) = deps.file_manager.get(file_id).await.map_err(|_| not_found())?;
    let (bytes, name) = tokio::task::spawn_blocking(move || redrawn(&bytes))
        .await
        .map_err(|e| fail("Failed to read the photo", e))??;
    let kept = deps
        .file_manager
        .upload(name, bytes)
        .await
        .map_err(|e| fail("Failed to keep the photo", e))?;
    Ok(kept.id)
}

/// Delete a file that was a photo. One that stays behind is found by Cleanup.
pub(crate) async fn discard(s: &Services, file_id: &str) {
    if let Err(e) = s.deps().file_manager.delete_upload(file_id).await {
        tracing::warn!(file_id, "could not delete an old profile photo: {e}");
        return;
    }
    if let Err(e) = s.deps().storage.forget_upload(file_id).await {
        tracing::warn!(file_id, "could not forget an old profile photo: {e}");
    }
}

/// Delete the upload a photo was made from, unless something else uses it.
pub(crate) async fn discard_source(s: &Services, file_id: &str) {
    let storage = &s.deps().storage;
    let in_chat = storage.upload_access(file_id).await.map(|a| !a.sessions.is_empty());
    let in_use = match in_chat {
        Ok(false) => storage.is_upload_referenced(file_id).await,
        other => other,
    };
    match in_use {
        Ok(false) => discard(s, file_id).await,
        Ok(true) => {}
        Err(e) => tracing::warn!(file_id, "could not tell whether an upload is still used: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        RgbImage::from_pixel(width, height, Rgb([200, 120, 40]))
            .write_with_encoder(JpegEncoder::new(&mut out))
            .unwrap();
        out
    }

    /// `jpeg` with an EXIF block holding `text`, as a phone writes one.
    fn with_exif(jpeg: &[u8], text: &[u8]) -> Vec<u8> {
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec();
        exif.extend_from_slice(text);
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn only_the_picture_is_kept() {
        let secret = b"GPS -6.2088,106.8456";
        let (out, name) = redrawn(&with_exif(&jpeg(128, 128), secret)).unwrap();
        assert_eq!(name, "photo.jpg");
        assert!(!out.windows(secret.len()).any(|w| w == secret));
        assert!(!out.windows(4).any(|w| w == b"Exif"));
        assert_eq!(image::load_from_memory(&out).unwrap().width(), 128);
    }

    #[test]
    fn a_picture_that_shows_through_stays_so() {
        let mut png = Vec::new();
        RgbaImage::from_pixel(64, 64, Rgba([1, 2, 3, 0])).write_with_encoder(PngEncoder::new(&mut png)).unwrap();
        assert_eq!(redrawn(&png).unwrap().1, "photo.png");
    }

    #[test]
    fn wrong_shapes_sizes_and_files_are_refused() {
        for bad in [jpeg(128, 64), jpeg(32, 32), jpeg(1100, 1100), b"<svg/>".to_vec(), b"GIF89a".to_vec(), jpeg(128, 128)[..40].to_vec()] {
            assert_eq!(redrawn(&bad).unwrap_err().code(), Some("bad_photo"));
        }
    }
}
