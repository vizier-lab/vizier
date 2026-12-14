//! Session file uploads and downloads. Multipart/base64 parsing and streaming the bytes are the
//! adapter's; the service validates, stores, locates, names the type and decides which bytes a
//! range asks for.

use base64::Engine;
use serde::Serialize;

use super::{ServiceError, Services};
use crate::auth::Principal;
use crate::storage::blob::BlobRef;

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
    let data = base64::engine::general_purpose::STANDARD
        .decode(file)
        .map_err(|e| ServiceError::invalid(format!("Invalid base64: {}", e)))?;
    if data.is_empty() {
        return Err(ServiceError::invalid("Empty file content"));
    }
    match s.deps().transport.send_file_upload(filename, data).await {
        Ok(record) => Ok(UploadResponse {
            file_id: record.id,
            filename: record.filename,
            url: record.url,
        }),
        Err(e) => {
            tracing::error!("Failed to upload file: {}", e);
            Err(ServiceError::Internal(format!(
                "Failed to upload file: {}",
                e
            )))
        }
    }
}

/// The uploaded file's object, for streaming. Downloads are not authenticated: the file id is
/// the capability, as it always was.
pub async fn locate(s: &Services, file_id: &str) -> Result<BlobRef, ServiceError> {
    match s.deps().file_manager.locate(file_id).await {
        Ok(Some(blob)) => Ok(blob),
        _ => Err(ServiceError::NotFound("File not found".into())),
    }
}

/// A download: the object and the media type it is served as.
pub struct Download {
    pub blob: BlobRef,
    pub mime_type: String,
}

/// The uploaded file and its media type, guessed from its name.
pub async fn download(s: &Services, file_id: &str) -> Result<Download, ServiceError> {
    let blob = locate(s, file_id).await?;
    let mime_type = mime_guess::from_path(blob.meta.key.file_name())
        .first_or_octet_stream()
        .to_string();
    Ok(Download { blob, mime_type })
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
