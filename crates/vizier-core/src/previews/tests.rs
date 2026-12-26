use std::io::Cursor;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use image::codecs::gif::GifEncoder;
use image::{DynamicImage, Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;
use crate::storage::blob::LocalBlobStore;

/// What ran, and how much of the budget ran at once.
#[derive(Clone, Default)]
pub(super) struct Meter(Arc<(AtomicUsize, AtomicU32, AtomicU32)>);

pub(super) struct Running(Meter, u32);

impl Previews {
    /// How many copies were made, rather than found.
    pub(crate) fn made(&self) -> usize {
        self.inner.meter.jobs()
    }
}

impl Meter {
    pub(super) fn start(&self, units: usize) -> Running {
        let (jobs, now, peak) = &*self.0;
        jobs.fetch_add(1, Ordering::SeqCst);
        let used = now.fetch_add(units as u32, Ordering::SeqCst) + units as u32;
        peak.fetch_max(used, Ordering::SeqCst);
        Running(self.clone(), units as u32)
    }

    fn jobs(&self) -> usize {
        self.0.0.load(Ordering::SeqCst)
    }

    fn peak(&self) -> u32 {
        self.0.2.load(Ordering::SeqCst)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.0.1.fetch_sub(self.1, Ordering::SeqCst);
    }
}

fn encoded(image: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.into().write_to(&mut out, format).unwrap();
    out.into_inner()
}

/// Red on the left half, blue on the right.
fn halves(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, _| {
        if x < width / 2 { Rgb([255, 0, 0]) } else { Rgb([0, 0, 255]) }
    })
}

/// Pixels nothing compresses.
pub(crate) fn noise(width: u32, height: u32) -> RgbImage {
    let mut seed = 0x9e37_79b9_u32;
    RgbImage::from_fn(width, height, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let [r, g, b, _] = seed.to_le_bytes();
        Rgb([r, g, b])
    })
}

pub(crate) fn jpeg(image: RgbImage) -> Vec<u8> {
    encoded(image, ImageFormat::Jpeg)
}

pub(crate) fn png(image: impl Into<DynamicImage>) -> Vec<u8> {
    encoded(image, ImageFormat::Png)
}

/// `jpeg` with an EXIF block saying which way is up.
fn turned(jpeg: &[u8], orientation: u8) -> Vec<u8> {
    let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
    let mut out = jpeg[..2].to_vec();
    out.extend([0xff, 0xe1]);
    out.extend(((exif.len() + 2) as u16).to_be_bytes());
    out.extend(exif);
    out.extend(&jpeg[2..]);
    out
}

fn animation(edge: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut gif = GifEncoder::new(&mut out);
    for colour in [[255, 0, 0, 255], [0, 255, 0, 255]] {
        gif.encode_frame(Frame::new(RgbaImage::from_pixel(edge, edge, Rgba(colour)))).unwrap();
    }
    drop(gif);
    out
}

/// A PNG whose header claims `width` × `height`, over next to no data.
fn claiming(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = png(RgbImage::new(1, 1));
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    let mut crc = !0u32;
    for byte in &bytes[12..29] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    bytes[29..33].copy_from_slice(&(!crc).to_be_bytes());
    bytes
}

fn made(bytes: &[u8], size: PreviewSize) -> (DynamicImage, &'static str) {
    let header = Header::read(bytes).expect("a header");
    match reduce::reduce(bytes, &header, size) {
        Reduced::Made { bytes, mime } => (image::load_from_memory(&bytes).unwrap(), mime),
        other => panic!("not made: {other:?}"),
    }
}

fn outcome(bytes: &[u8], size: PreviewSize) -> Reduced {
    Header::read(bytes).map_or(Reduced::None, |header| reduce::reduce(bytes, &header, size))
}

#[test]
fn a_large_picture_is_brought_to_each_size() {
    let photo = jpeg(halves(3000, 1500));
    let (card, mime) = made(&photo, PreviewSize::Card);
    assert_eq!((card.width(), card.height(), mime), (480, 240, "image/jpeg"));
    let (screen, _) = made(&photo, PreviewSize::Screen);
    assert_eq!((screen.width(), screen.height()), (2560, 1280));
    let rgb = card.to_rgb8();
    let (left, right) = (rgb.get_pixel(20, 120), rgb.get_pixel(460, 120));
    assert!(left.0[0] > 200 && left.0[2] < 60, "{left:?}");
    assert!(right.0[2] > 200 && right.0[0] < 60, "{right:?}");
}

#[test]
fn a_photo_taken_sideways_comes_out_upright() {
    // 6: the camera was turned, the picture's left side belongs on top.
    let photo = turned(&jpeg(halves(1200, 600)), 6);
    let (card, _) = made(&photo, PreviewSize::Card);
    assert_eq!((card.width(), card.height()), (240, 480));
    let rgb = card.to_rgb8();
    assert!(rgb.get_pixel(120, 20).0[0] > 200, "red on top");
    assert!(rgb.get_pixel(120, 460).0[2] > 200, "blue at the bottom");
}

#[test]
fn transparency_is_kept_and_only_then_is_it_a_png() {
    let clear = RgbaImage::from_pixel(900, 900, Rgba([10, 200, 10, 90]));
    let (card, mime) = made(&png(clear), PreviewSize::Card);
    assert_eq!(mime, "image/png");
    assert!(card.to_rgba8().get_pixel(5, 5).0[3].abs_diff(90) <= 2);
    let solid = RgbaImage::from_pixel(900, 900, Rgba([10, 200, 10, 255]));
    assert_eq!(made(&png(solid), PreviewSize::Card).1, "image/jpeg");
}

#[test]
fn an_animation_is_still_on_a_card_and_moves_in_the_window() {
    for edge in [100, 700] {
        let gif = animation(edge);
        let (card, _) = made(&gif, PreviewSize::Card);
        assert!(card.to_rgb8().get_pixel(5, 5).0[0] > 200, "its first frame");
        assert_eq!(outcome(&gif, PreviewSize::Screen), Reduced::Original);
    }
}

#[test]
fn what_already_fits_is_left_alone() {
    let small = jpeg(halves(300, 200));
    assert_eq!(outcome(&small, PreviewSize::Card), Reduced::Original);
    assert_eq!(outcome(&jpeg(halves(2000, 900)), PreviewSize::Screen), Reduced::Original);
    // Small on screen but heavy as a file.
    let heavy = png(noise(470, 470));
    assert!(heavy.len() > 512 * 1024);
    let header = Header::read(&heavy).unwrap();
    match reduce::reduce(&heavy, &header, PreviewSize::Card) {
        Reduced::Made { bytes, .. } => assert!(bytes.len() < heavy.len() / 2),
        other => panic!("{other:?}"),
    }
}

#[test]
fn damaged_foreign_and_oversized_files_have_no_preview() {
    let whole = png(noise(900, 900));
    assert_eq!(outcome(&whole[..whole.len() / 2], PreviewSize::Card), Reduced::None);
    for other in [b"<svg xmlns='http://www.w3.org/2000/svg'/>".as_slice(), b"BM000000", b"", b"%PDF-1.7"] {
        assert_eq!(outcome(other, PreviewSize::Card), Reduced::None);
    }
    let bomb = claiming(60_000, 60_000);
    assert!(Header::read(&claiming(1000, 1000)).is_some(), "the claim itself is well formed");
    assert_eq!(outcome(&bomb, PreviewSize::Card), Reduced::None);
}

#[test]
fn the_heaviest_image_accepted_outweighs_no_budget() {
    // 128 megapixels of 8-bit colour fits; anything deeper runs alone.
    let header = Header::read(&claiming(12_800, 10_000)).unwrap();
    assert!(header.weight(0) >= 12_800 * 10_000 * 3);
    assert!(header.weight(0) <= BUDGET_BYTES + 300 * UNIT);
}

// --- the store ---------------------------------------------------------------------------------

struct Store {
    _dir: tempfile::TempDir,
    blobs: Arc<dyn BlobStore>,
    previews: Previews,
}

fn store(budget: u64) -> Store {
    let dir = tempfile::tempdir().unwrap();
    let blobs: Arc<dyn BlobStore> = Arc::new(LocalBlobStore::new(dir.path()));
    Store { previews: Previews::with_budget(blobs.clone(), budget), blobs, _dir: dir }
}

impl Store {
    async fn upload(&self, id: &str, name: &str, bytes: Vec<u8>) -> (PreviewSource, BlobMeta) {
        let key = BlobKey::new(&format!("uploads/{id}/{name}")).unwrap();
        let meta = self.blobs.put(&key, bytes.into()).await.unwrap();
        (PreviewSource::Upload { file_id: id.into() }, meta)
    }

    async fn kept(&self) -> Vec<String> {
        let all = self.blobs.list(&BlobKey::new("previews").unwrap()).await.unwrap();
        all.into_iter().map(|m| m.key.as_str().to_string()).collect()
    }
}

#[tokio::test]
async fn a_preview_is_made_once_whoever_asks() {
    let s = store(BUDGET_BYTES);
    // The name says nothing: the bytes are what is looked at.
    let (source, meta) = s.upload("f1", "photo.txt", jpeg(halves(1500, 1500))).await;
    let asks = (0..20).map(|_| s.previews.get(&source, &meta, PreviewSize::Card));
    let answers = futures::future::join_all(asks).await;
    let first = answers[0].as_ref().unwrap();
    assert!(matches!(first, Preview::Made { mime: "image/jpeg", .. }));
    assert!(answers.iter().all(|a| a.as_ref().unwrap() == first));
    assert_eq!(s.previews.inner.meter.jobs(), 1);
    assert_eq!(s.kept().await, ["previews/uploads/f1/card"]);
    // Another node, or the next start, finds it.
    let other = Previews::new(s.blobs.clone());
    assert_eq!(&other.get(&source, &meta, PreviewSize::Card).await.unwrap(), first);
    assert_eq!(other.inner.meter.jobs(), 0);
}

#[tokio::test]
async fn a_caller_that_leaves_does_not_waste_the_work() {
    let s = store(BUDGET_BYTES);
    let (source, meta) = s.upload("f1", "a.jpg", jpeg(halves(2000, 2000))).await;
    let asking = s.previews.get(&source, &meta, PreviewSize::Card);
    let _ = tokio::time::timeout(std::time::Duration::from_millis(5), asking).await;
    assert!(matches!(
        s.previews.get(&source, &meta, PreviewSize::Card).await.unwrap(),
        Preview::Made { .. }
    ));
    assert_eq!(s.previews.inner.meter.jobs(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn work_done_at_once_stays_within_the_budget() {
    let budget = 200 * UNIT;
    let s = store(budget);
    let photo = jpeg(halves(2600, 1400));
    let mut files = vec![];
    for n in 0..8 {
        files.push(s.upload(&format!("f{n}"), "a.jpg", photo.clone()).await);
    }
    let asks = files.iter().map(|(source, meta)| s.previews.get(source, meta, PreviewSize::Card));
    for answer in futures::future::join_all(asks).await {
        assert!(matches!(answer.unwrap(), Preview::Made { .. }));
    }
    let meter = &s.previews.inner.meter;
    assert_eq!(meter.jobs(), 8);
    assert!(u64::from(meter.peak()) * UNIT <= budget, "{}", meter.peak());
}

#[tokio::test]
async fn what_has_no_preview_is_decided_once_and_leaves_nothing() {
    let s = store(BUDGET_BYTES);
    let (film, film_meta) = s.upload("v", "a.png", vec![0u8; 3_000_000]).await;
    let (small, small_meta) = s.upload("i", "i.png", png(halves(40, 40))).await;
    for _ in 0..2 {
        assert_eq!(s.previews.get(&film, &film_meta, PreviewSize::Card).await.unwrap(), Preview::None);
        assert_eq!(s.previews.get(&small, &small_meta, PreviewSize::Card).await.unwrap(), Preview::Original);
    }
    assert_eq!(s.previews.inner.meter.jobs(), 1);
    assert!(s.kept().await.is_empty());
}

#[tokio::test]
async fn deleting_previews_touches_only_their_source() {
    let s = store(BUDGET_BYTES);
    let (a, a_meta) = s.upload("a", "a.jpg", jpeg(halves(900, 900))).await;
    let (b, b_meta) = s.upload("b", "b.jpg", jpeg(halves(900, 900))).await;
    s.previews.get(&a, &a_meta, PreviewSize::Card).await.unwrap();
    s.previews.get(&b, &b_meta, PreviewSize::Card).await.unwrap();
    s.previews.delete(&a).await.unwrap();
    assert_eq!(s.kept().await, ["previews/uploads/b/card"]);
}

#[tokio::test]
async fn a_model_gets_a_copy_within_what_providers_take() {
    let s = store(BUDGET_BYTES);
    let (fits, fits_meta) = s.upload("s", "s.jpg", jpeg(halves(800, 600))).await;
    assert!(s.previews.for_model(&fits, &fits_meta).await.unwrap().is_none());

    let (wide, wide_meta) = s.upload("w", "w.png", png(halves(3000, 600))).await;
    let (bytes, mime) = s.previews.for_model(&wide, &wide_meta).await.unwrap().unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 2560);
    assert!(s.kept().await.contains(&"previews/uploads/w/screen".to_string()));

    // Within the size on screen, but too heavy, and see-through.
    let mut veil = DynamicImage::ImageRgb8(noise(1600, 1400)).to_rgba8();
    veil.pixels_mut().for_each(|p| p.0[3] = 200);
    let (heavy, heavy_meta) = s.upload("h", "h.png", png(veil)).await;
    assert!(heavy_meta.size as usize > reduce::MODEL_MAX_BYTES);
    let (bytes, mime) = s.previews.for_model(&heavy, &heavy_meta).await.unwrap().unwrap();
    assert!(bytes.len() <= reduce::MODEL_MAX_BYTES && mime == "image/jpeg");
}
