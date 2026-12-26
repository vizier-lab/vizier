//! The one streamed body for session-file, artifact and app-asset downloads. Which bytes a
//! `Range` asks for is decided in `vizier_core::service::files::parse_range`.

use axum::{
    body::Body,
    http::{StatusCode, header},
    response::Response,
};
use vizier_core::{
    service::files::{RangeRequest, parse_range},
    storage::blob::BlobRef,
};

/// Stream `blob`, answering `range` (the raw `Range` header): 200 with the whole object, 206
/// with one range, 416 when it cannot be satisfied. `headers` go on the 200/206 response.
/// `None` when the object vanished or could not be opened (the caller answers 404).
pub(crate) async fn blob_response(
    blob: &BlobRef,
    range: Option<&str>,
    headers: &[(impl AsRef<str>, String)],
) -> Option<Response> {
    let len = blob.meta.size;
    let (status, span) = match range.map(|r| parse_range(r, len)) {
        None | Some(RangeRequest::Ignore) => (StatusCode::OK, None),
        Some(RangeRequest::Unsatisfiable) => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Body::empty())
                .ok();
        }
        Some(RangeRequest::Bytes { start, end }) => {
            (StatusCode::PARTIAL_CONTENT, Some((start, end)))
        }
    };
    // An empty object has no byte range to ask for; it streams as an empty 200.
    let stream = if len == 0 {
        None
    } else {
        match blob.open(span).await {
            Ok(Some(stream)) => Some(stream),
            Ok(None) => return None,
            Err(e) => {
                tracing::warn!(key = %blob.meta.key, "failed to open a blob for download: {e}");
                return None;
            }
        }
    };
    let content_length = match span {
        Some((start, end)) => end - start + 1,
        None => len,
    };
    let mut builder = Response::builder()
        .status(status)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, content_length);
    if let Some((start, end)) = span {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    for (name, value) in headers {
        builder = builder.header(name.as_ref(), value);
    }
    let body = match stream {
        Some(stream) => Body::from_stream(stream),
        None => Body::empty(),
    };
    builder.body(body).ok()
}
