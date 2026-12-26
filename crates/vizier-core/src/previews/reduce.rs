//! Making one smaller copy of one image, in memory. Everything here blocks and is pure: the
//! caller has already taken the memory budget [`Header::weight`] asks for.

use std::io::Cursor;

use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{PngDecoder, PngEncoder};
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::{
    AnimationDecoder, DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
};

use super::PreviewSize;

/// The largest image that is decoded. A header can claim any size, so this is checked before
/// any pixel is read; it covers today's largest phone photos.
pub(super) const MAX_PIXELS: u64 = 128_000_000;
/// An image that fits its preview is still made smaller when its file is heavier than this.
const HEAVY_CARD: usize = 512 * 1024;
/// What a provider takes per image: 5 MB once written as base64.
pub(super) const MODEL_MAX_BYTES: usize = 3_750_000;
/// Colour profiles above this are dropped rather than outweighing a small picture.
const MAX_PROFILE: usize = 32 * 1024;

/// The images a preview can be made from, by their first bytes. The file's name and claimed
/// type are never trusted.
pub(super) fn format_of(head: &[u8]) -> Option<ImageFormat> {
    image::guess_format(head).ok().filter(|format| {
        matches!(
            format,
            ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif | ImageFormat::WebP
        )
    })
}

pub(super) fn mime_of(bytes: &[u8]) -> Option<&'static str> {
    format_of(bytes).map(|format| format.to_mime_type())
}

/// What an image's header says, read without decoding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Header {
    format: ImageFormat,
    width: u32,
    height: u32,
    decoded: u64,
}

impl Header {
    pub(super) fn read(bytes: &[u8]) -> Option<Self> {
        let format = format_of(bytes)?;
        let decoder = decoder(bytes, format).ok()?;
        let (width, height) = decoder.dimensions();
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return None;
        }
        let mut decoded = decoder.total_bytes();
        // A GIF is drawn frame by frame onto a canvas of its own.
        if format == ImageFormat::Gif {
            decoded = decoded.saturating_mul(3);
        }
        Some(Self { format, width, height, decoded })
    }

    fn long_edge(&self) -> u32 {
        self.width.max(self.height)
    }

    /// Bytes of memory that decoding and reducing it takes, the file itself included.
    pub(super) fn weight(&self, file: usize) -> u64 {
        // The resize works on 32-bit floats, on an image already brought near its size.
        let edge = u64::from(self.long_edge().min(2 * PreviewSize::Screen.edge()));
        let working = edge * u64::from(PreviewSize::Screen.edge().min(self.long_edge())) * 16;
        (file as u64).saturating_add(self.decoded).saturating_add(working)
    }
}

/// How a preview turned out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Reduced {
    Made { bytes: Vec<u8>, mime: &'static str },
    /// The original is already what the size asks for.
    Original,
    /// It cannot be decoded.
    None,
}

/// The preview of `bytes` at `size`.
pub(super) fn reduce(bytes: &[u8], header: &Header, size: PreviewSize) -> Reduced {
    let fits = header.long_edge() <= size.edge();
    let as_it_is = match size {
        // A card is a still picture; the preview window plays the animation.
        PreviewSize::Card => {
            fits && bytes.len() <= HEAVY_CARD && !is_animated(bytes, header.format)
        }
        PreviewSize::Screen => fits || is_animated(bytes, header.format),
    };
    if as_it_is {
        // Served in place of a preview, so it has to be a whole image.
        return Reduced::Original;
    }
    let quality = match size {
        PreviewSize::Card => 80,
        PreviewSize::Screen => 85,
    };
    match decode(bytes, header, size.edge()).and_then(|image| image.encode(quality)) {
        Ok((bytes, mime)) => Reduced::Made { bytes, mime },
        Err(e) => {
            tracing::debug!("no preview: {e}");
            Reduced::None
        }
    }
}

/// Whether a model takes this image as it is.
pub(super) fn fits_model(header: &Header, file: usize) -> bool {
    header.long_edge() <= PreviewSize::Screen.edge() && file <= MODEL_MAX_BYTES
}

/// A copy of `bytes` every provider takes: within the `screen` size and [`MODEL_MAX_BYTES`].
/// Transparency is given up (over white) before the file may stay too large.
pub(super) fn reduce_for_model(bytes: &[u8], header: &Header) -> Option<(Vec<u8>, &'static str)> {
    let image = decode(bytes, header, PreviewSize::Screen.edge()).ok()?;
    let first = image.encode(85).ok()?;
    if first.0.len() <= MODEL_MAX_BYTES {
        return Some(first);
    }
    let flat = image.over_white();
    [75, 60, 45, 30]
        .into_iter()
        .filter_map(|quality| flat.encode(quality).ok())
        .find(|(bytes, _)| bytes.len() <= MODEL_MAX_BYTES)
}

fn decoder(bytes: &[u8], format: ImageFormat) -> image::ImageResult<impl ImageDecoder + '_> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(super::BUDGET_BYTES);
    reader.limits(limits);
    reader.into_decoder()
}

fn is_animated(bytes: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Gif => GifDecoder::new(Cursor::new(bytes))
            .is_ok_and(|gif| gif.into_frames().take(2).filter(Result::is_ok).count() > 1),
        ImageFormat::WebP => {
            WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|webp| webp.has_animation())
        }
        ImageFormat::Png => {
            PngDecoder::new(Cursor::new(bytes)).is_ok_and(|png| png.is_apng().unwrap_or(false))
        }
        _ => false,
    }
}

/// A reduced picture, upright, in 8-bit colour.
struct Picture {
    image: DynamicImage,
    profile: Option<Vec<u8>>,
}

fn decode(bytes: &[u8], header: &Header, edge: u32) -> image::ImageResult<Picture> {
    let mut decoder = decoder(bytes, header.format)?;
    let orientation = decoder.orientation()?;
    // The pixels keep the original's colour space, so its profile goes with them. Only an RGB
    // one still fits: the decoder has already turned CMYK and grey into RGB.
    let profile = decoder
        .icc_profile()
        .ok()
        .flatten()
        .filter(|p| p.len() <= MAX_PROFILE && p.get(16..20) == Some(b"RGB ".as_slice()));
    let mut image = DynamicImage::from_decoder(decoder)?;
    // The fast pass keeps the good one small: it works on 16 bytes a pixel.
    if image.width().max(image.height()) > 2 * edge {
        image = image.thumbnail(2 * edge, 2 * edge);
    }
    if image.width().max(image.height()) > edge {
        image = image.resize(edge, edge, FilterType::Triangle);
    }
    image.apply_orientation(orientation);
    let see_through = image.color().has_alpha() && {
        let rgba = image.to_rgba8();
        let found = rgba.pixels().any(|p| p.0[3] < u8::MAX);
        image = DynamicImage::ImageRgba8(rgba);
        found
    };
    if !see_through {
        image = DynamicImage::ImageRgb8(image.into_rgb8());
    }
    Ok(Picture { image, profile })
}

impl Picture {
    /// JPEG, or PNG when something shows through.
    fn encode(&self, quality: u8) -> image::ImageResult<(Vec<u8>, &'static str)> {
        let mut out = Vec::new();
        let mime = if self.image.color().has_alpha() {
            self.write(PngEncoder::new(&mut out))?;
            "image/png"
        } else {
            self.write(JpegEncoder::new_with_quality(&mut out, quality))?;
            "image/jpeg"
        };
        Ok((out, mime))
    }

    fn write(&self, mut encoder: impl ImageEncoder) -> image::ImageResult<()> {
        if let Some(profile) = &self.profile {
            // A picture without its profile is only slightly off in colour.
            let _ = encoder.set_icc_profile(profile.clone());
        }
        encoder.write_image(
            self.image.as_bytes(),
            self.image.width(),
            self.image.height(),
            self.image.color().into(),
        )
    }

    fn over_white(&self) -> Self {
        let mut rgb = image::RgbImage::new(self.image.width(), self.image.height());
        for (to, from) in rgb.pixels_mut().zip(self.image.to_rgba8().pixels()) {
            let alpha = u16::from(from.0[3]);
            for channel in 0..3 {
                let mixed = (u16::from(from.0[channel]) * alpha + 255 * (255 - alpha)) / 255;
                to.0[channel] = mixed as u8;
            }
        }
        Self { image: DynamicImage::ImageRgb8(rgb), profile: self.profile.clone() }
    }
}
