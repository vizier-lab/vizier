//! Session file uploads and downloads. Reading a request's form and streaming the bytes are the
//! adapter's; the service validates, stores, locates, names the type and decides which bytes a
//! range asks for.

use std::sync::Arc;

use base64::Engine;
use bytes::Bytes;
use futures::StreamExt;
use parking_lot::Mutex;
use serde::Serialize;

use super::{ServiceError, Services};
use crate::auth::Principal;
use crate::previews::{Preview, PreviewSize, PreviewSource};
use crate::schema::FileRecord;
use crate::storage::blob::{BlobRef, ByteStream};

#[derive(Debug, Serialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UploadResponse {
    pub file_id: String,
    pub filename: String,
    pub url: String,
}

/// Stores `file` (base64) as a session file.
pub async fn upload(
    s: &Services,
    _who: &Principal,
    file: &str,
    filename: String,
) -> Result<UploadResponse, ServiceError> {
    if file.is_empty() {
        return Err(ServiceError::invalid("No file provided"));
    }
    let limit = max_bytes(s);
    // Three bytes for every four characters, less at most two: over the limit without decoding.
    if limit.is_some_and(|limit| (file.len() as u64 / 4 * 3).saturating_sub(2) > limit) {
        return Err(too_large(limit));
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(file)
        .map_err(|e| ServiceError::invalid(format!("Invalid base64: {}", e)))?;
    if data.is_empty() {
        return Err(ServiceError::invalid("Empty file content"));
    }
    if limit.is_some_and(|limit| data.len() as u64 > limit) {
        return Err(too_large(limit));
    }
    stored(s.deps().file_manager.upload(&filename, data).await)
}

fn stored(record: anyhow::Result<FileRecord>) -> Result<UploadResponse, ServiceError> {
    match record {
        Ok(record) => Ok(UploadResponse {
            file_id: record.id,
            filename: record.filename,
            url: record.url,
        }),
        Err(e) => {
            tracing::error!("Failed to upload file: {}", e);
            Err(ServiceError::Internal(format!("Failed to upload file: {e}")))
        }
    }
}

/// The largest file this instance accepts, in bytes; `None` for no limit.
pub fn max_bytes(s: &Services) -> Option<u64> {
    s.deps().config.uploads.max_bytes()
}

/// The refusal of a file over `limit`.
pub fn too_large(limit: Option<u64>) -> ServiceError {
    let mb = limit.unwrap_or_default() / (1024 * 1024);
    ServiceError::Invalid {
        status: 413,
        message: format!("The file is larger than the {mb} MB limit"),
        code: Some("file_too_large".into()),
    }
}

/// Why a streamed upload was called off, noted where the bytes are counted: the store only
/// reports that its stream failed.
#[derive(Clone, Copy)]
enum Stop {
    TooLarge,
    Empty,
    /// The sender went away, or what it sent is no form.
    Broken,
}

/// Stores a file as it arrives, answering once its bytes are durable. A file over the limit, an
/// empty one and one that breaks off leave nothing behind.
pub async fn upload_stream(
    s: &Services,
    _who: &Principal,
    filename: String,
    body: ByteStream,
) -> Result<UploadResponse, ServiceError> {
    if filename.is_empty() {
        return Err(ServiceError::invalid("The file has no name"));
    }
    let limit = max_bytes(s);
    let why: Arc<Mutex<Option<Stop>>> = Arc::default();
    let counted = counted(body, limit, why.clone());
    let files = s.deps().file_manager.clone();
    // A task of its own: a request that is dropped would otherwise take the store down halfway,
    // before it can clean up.
    let record = tokio::spawn(async move { files.upload_stream(&filename, counted).await }).await;
    let stop = *why.lock();
    match stop {
        Some(Stop::TooLarge) => Err(too_large(limit)),
        Some(Stop::Empty) => Err(ServiceError::invalid("Empty file content")),
        Some(Stop::Broken) => Err(ServiceError::invalid("The upload broke off")),
        None => stored(record.map_err(anyhow::Error::from).and_then(|record| record)),
    }
}

/// `body` up to `limit` bytes. It ends in an error, whose reason is left in `why`, rather than
/// give more than that or nothing at all.
fn counted(body: ByteStream, limit: Option<u64>, why: Arc<Mutex<Option<Stop>>>) -> ByteStream {
    let stop = move |reason: Stop, error: std::io::Error| {
        *why.lock() = Some(reason);
        // The store stops at the first error; so does this.
        Some((Err(error), None))
    };
    Box::pin(futures::stream::unfold(Some((body, 0u64)), move |state| {
        let stop = stop.clone();
        async move {
            let (mut body, total) = state?;
            match body.next().await {
                Some(Ok(bytes)) => {
                    let total = total + bytes.len() as u64;
                    if limit.is_some_and(|limit| total > limit) {
                        return stop(Stop::TooLarge, std::io::Error::other("over the upload limit"));
                    }
                    Some((Ok(bytes), Some((body, total))))
                }
                Some(Err(e)) => stop(Stop::Broken, e),
                None if total == 0 => stop(Stop::Empty, std::io::Error::other("an empty file")),
                None => None,
            }
        }
    }))
}

/// The uploaded file's object, for streaming. Downloads are not authenticated: the file id is
/// the capability, as it always was.
pub async fn locate(s: &Services, file_id: &str) -> Result<BlobRef, ServiceError> {
    match s.deps().file_manager.locate(file_id).await {
        Ok(Some(blob)) => Ok(blob),
        _ => Err(ServiceError::NotFound("File not found".into())),
    }
}

/// What a download asks for beside the file itself.
#[derive(Debug, Default, Clone)]
pub struct Ask {
    /// `card` or `screen`: a smaller copy of an image instead of the original.
    pub size: Option<String>,
    /// The artifact version the caller expects. It only decides how long the answer keeps.
    pub version: Option<u32>,
    /// The `If-None-Match` header: the copies the caller already has.
    pub known: Option<String>,
}

pub enum Body {
    Stored(BlobRef),
    /// A preview, small enough to hold.
    Small(Bytes),
}

/// A download: the bytes and how they are served.
pub struct Download {
    pub body: Body,
    pub mime_type: String,
    pub name: String,
    /// Every header of the answer but those about its length and range.
    pub headers: FileHeaders,
    /// The caller has exactly these bytes: answer with the headers alone.
    pub unchanged: bool,
}

/// The uploaded file, or a preview of it. Its media type is guessed from its name.
pub async fn download(s: &Services, file_id: &str, ask: &Ask) -> Result<Download, ServiceError> {
    let blob = locate(s, file_id).await?;
    let name = blob.meta.key.file_name().to_string();
    let mime_type = mime_guess::from_path(&name).first_or_octet_stream().to_string();
    let stored = Stored {
        source: PreviewSource::Upload { file_id: file_id.to_string() },
        tag: file_id.to_string(),
        blob,
        mime_type,
        name,
        lasts: true,
        personal: false,
    };
    stored.serve(s, ask).await
}

/// A stored file about to be served.
pub(super) struct Stored {
    pub source: PreviewSource,
    /// Names these exact bytes: no other content is ever served under it.
    pub tag: String,
    pub blob: BlobRef,
    pub mime_type: String,
    pub name: String,
    /// The address asked for always gives these bytes, so a browser may keep them for good.
    pub lasts: bool,
    /// Only some people may read it, so a browser shared by two keeps a copy for each.
    pub personal: bool,
}

impl Stored {
    pub(super) async fn serve(self, s: &Services, ask: &Ask) -> Result<Download, ServiceError> {
        let size = match ask.size.as_deref() {
            None => None,
            Some(name) => Some(
                PreviewSize::parse(name)
                    .ok_or_else(|| ServiceError::invalid("size must be card or screen"))?,
            ),
        };
        let tag: String = self.tag.chars().filter(|c| c.is_ascii_graphic() && *c != '"').collect();
        let etag = match size {
            Some(size) => format!("\"{tag}.{}\"", size.as_str()),
            None => format!("\"{tag}\""),
        };
        let unchanged = ask.known.as_deref().is_some_and(|known| names(known, &etag));

        let (mut mime_type, mut name) = (self.mime_type, self.name);
        let mut body = Body::Stored(self.blob);
        if let (Some(size), false, Body::Stored(original)) = (size, unchanged, &body) {
            let previews = s.deps().file_manager.previews();
            match previews.get(&self.source, &original.meta, size).await? {
                Preview::Original => {}
                Preview::Made { bytes, mime } => {
                    if mime != mime_type {
                        let kind = if mime == "image/png" { "png" } else { "jpg" };
                        let path = std::path::Path::new(&name).with_extension(kind);
                        name = path.to_string_lossy().into_owned();
                        mime_type = mime.to_string();
                    }
                    body = Body::Small(bytes);
                }
                Preview::None => {
                    return Err(ServiceError::Invalid {
                        status: 415,
                        message: "this file has no preview".into(),
                        code: Some("no_preview".into()),
                    });
                }
            }
        }

        let mut headers = file_headers(&mime_type, &name);
        headers.push(("etag", etag));
        headers.push(("cache-control", if self.lasts { KEEP } else { ASK_AGAIN }.into()));
        if self.personal {
            headers.push(("vary", "Authorization".into()));
        }
        Ok(Download { body, mime_type, name, headers, unchanged })
    }
}

const KEEP: &str = "private, max-age=31536000, immutable";
const ASK_AGAIN: &str = "private, no-cache";

/// Whether an `If-None-Match` header names `etag`.
fn names(known: &str, etag: &str) -> bool {
    known.split(',').map(|one| one.trim().trim_start_matches("W/")).any(|one| one == etag || one == "*")
}

/// How a browser may treat a stored file, by response header name.
pub type FileHeaders = Vec<(&'static str, String)>;

const FILE_POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; img-src data:; media-src 'self'";

/// The headers every stored file is served with.
///
/// Files come from people, agents and the web, and are served from the WebUI's own origin, where
/// a script could read its sign-in token. So the browser may not guess another type, a file
/// opened as a page runs nothing, and only types a browser merely shows are shown at all: any
/// other is downloaded, unknown ones included.
pub fn file_headers(mime_type: &str, name: &str) -> FileHeaders {
    // The type may come from an imported agent, and has to be a legal header.
    let mime_type = if mime_type.bytes().all(|b| (b' '..0x7f).contains(&b)) && !mime_type.is_empty() {
        mime_type
    } else {
        "application/octet-stream"
    };
    let essence = mime_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    // The browser's own PDF viewer does not load in a sandboxed document, and runs no script of
    // the page's origin.
    let policy = if essence == "application/pdf" {
        FILE_POLICY.to_string()
    } else {
        format!("sandbox; {FILE_POLICY}")
    };
    let shown = if only_shown(&essence) { "inline" } else { "attachment" };
    vec![
        ("content-type", mime_type.to_string()),
        ("content-disposition", format!("{shown}; filename*=UTF-8''{}", percent_encode(name))),
        ("content-security-policy", policy),
        ("x-content-type-options", "nosniff".into()),
        ("referrer-policy", "no-referrer".into()),
    ]
}

/// Whether a browser only ever shows or plays this type. SVG and HTML are documents that run
/// scripts, so they are not among them.
fn only_shown(essence: &str) -> bool {
    matches!(
        essence,
        "image/png"
            | "image/jpeg"
            | "image/gif"
            | "image/webp"
            | "image/avif"
            | "image/bmp"
            | "image/x-icon"
            | "image/vnd.microsoft.icon"
            | "image/tiff"
            | "image/heic"
            | "image/heif"
            | "application/pdf"
            | "text/plain"
    ) || essence.starts_with("audio/")
        || essence.starts_with("video/")
}

/// `name` for a `filename*=UTF-8''` disposition.
fn percent_encode(name: &str) -> String {
    let mut out = String::new();
    for byte in name.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
pub enum RangeRequest {
    /// Not a single `bytes=a-b` range: answered with the whole file, as without the header.
    Ignore,
    Unsatisfiable,
    /// Inclusive byte positions, already clamped to the file.
    Bytes {
        start: u64,
        end: u64,
    },
}

/// Parses one `Range: bytes=a-b`, `bytes=a-` or `bytes=-n` header against a file of `len` bytes.
pub fn parse_range(header: &str, len: u64) -> RangeRequest {
    let Some(spec) = header.trim().strip_prefix("bytes=") else {
        return RangeRequest::Ignore;
    };
    if spec.contains(',') {
        return RangeRequest::Ignore;
    }
    let Some((from, to)) = spec.split_once('-') else {
        return RangeRequest::Ignore;
    };
    let (from, to) = (from.trim(), to.trim());
    let range = match (from.is_empty(), to.is_empty()) {
        (true, true) => return RangeRequest::Ignore,
        // The last n bytes.
        (true, false) => {
            let Ok(n) = to.parse::<u64>() else {
                return RangeRequest::Ignore;
            };
            if n == 0 || len == 0 {
                return RangeRequest::Unsatisfiable;
            }
            (len.saturating_sub(n), len - 1)
        }
        (false, to_empty) => {
            let Ok(start) = from.parse::<u64>() else {
                return RangeRequest::Ignore;
            };
            let end = if to_empty {
                len.saturating_sub(1)
            } else {
                match to.parse::<u64>() {
                    Ok(e) => e.min(len.saturating_sub(1)),
                    Err(_) => return RangeRequest::Ignore,
                }
            };
            (start, end)
        }
    };
    if len == 0 || range.0 >= len || range.0 > range.1 {
        return RangeRequest::Unsatisfiable;
    }
    RangeRequest::Bytes {
        start: range.0,
        end: range.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(mime_type: &str, name: &str, wanted: &str) -> String {
        let headers = file_headers(mime_type, name);
        headers.into_iter().find(|(n, _)| *n == wanted).unwrap().1
    }

    #[test]
    fn only_types_a_browser_merely_shows_are_shown() {
        for shown in ["image/png", "IMAGE/JPEG", "audio/mpeg", "video/mp4", "application/pdf", "text/plain; charset=utf-8"] {
            assert!(header(shown, "a", "content-disposition").starts_with("inline;"), "{shown}");
        }
        for not in ["text/html", "image/svg+xml", "application/xhtml+xml", "text/xml", "text/javascript", "text/markdown", "x/y", "", "text/plainer"] {
            assert!(header(not, "a", "content-disposition").starts_with("attachment;"), "{not}");
        }
    }

    #[test]
    fn a_file_opened_as_a_page_is_sandboxed_unless_it_is_a_pdf() {
        assert!(header("text/html", "a", "content-security-policy").starts_with("sandbox; default-src 'none'"));
        assert!(header("image/png", "a", "content-security-policy").starts_with("sandbox;"));
        assert!(header("application/pdf", "a", "content-security-policy").starts_with("default-src 'none'"));
    }

    #[test]
    fn a_name_or_type_cannot_add_a_header() {
        let named = header("text/plain", "a\"\r\nset-cookie: x;é.txt", "content-disposition");
        assert_eq!(named, "inline; filename*=UTF-8''a%22%0D%0Aset-cookie%3A%20x%3B%C3%A9.txt");
        assert_eq!(header("text/html\r\nx: y", "a", "content-type"), "application/octet-stream");
    }

    #[test]
    fn parses_the_single_range_forms() {
        assert_eq!(
            parse_range("bytes=0-99", 1000),
            RangeRequest::Bytes { start: 0, end: 99 }
        );
        assert_eq!(
            parse_range("bytes=900-", 1000),
            RangeRequest::Bytes {
                start: 900,
                end: 999
            }
        );
        assert_eq!(
            parse_range("bytes=-100", 1000),
            RangeRequest::Bytes {
                start: 900,
                end: 999
            }
        );
        assert_eq!(
            parse_range("bytes=990-5000", 1000),
            RangeRequest::Bytes {
                start: 990,
                end: 999
            }
        );
        assert_eq!(
            parse_range("bytes=-5000", 1000),
            RangeRequest::Bytes { start: 0, end: 999 }
        );
    }

    #[test]
    fn refuses_out_of_bounds() {
        assert_eq!(
            parse_range("bytes=1000-", 1000),
            RangeRequest::Unsatisfiable
        );
        assert_eq!(parse_range("bytes=5-2", 1000), RangeRequest::Unsatisfiable);
        assert_eq!(parse_range("bytes=0-1", 0), RangeRequest::Unsatisfiable);
    }

    #[test]
    fn ignores_what_it_does_not_support() {
        assert_eq!(parse_range("items=0-5", 100), RangeRequest::Ignore);
        assert_eq!(parse_range("bytes=0-5,10-20", 100), RangeRequest::Ignore);
        assert_eq!(parse_range("bytes=a-b", 100), RangeRequest::Ignore);
        assert_eq!(parse_range("bytes=-", 100), RangeRequest::Ignore);
    }
}
