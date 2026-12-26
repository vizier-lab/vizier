//! The one body for session-file, artifact and app-asset downloads. Which bytes a
//! `Range` asks for is decided in `vizier_core::service::files::parse_range`.

use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use axum::body::Bytes;
use vizier_core::{
    service::files::{Ask, Body as FileBody, Download, RangeRequest, parse_range},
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
    let part = Part::of(range, blob.meta.size);
    let part = match part {
        Ok(part) => part,
        Err(refusal) => return refusal,
    };
    // An empty object has no byte range to ask for; it streams as an empty 200.
    let body = if part.len == 0 {
        Body::empty()
    } else {
        match blob.open(part.span).await {
            Ok(Some(stream)) => Body::from_stream(stream),
            Ok(None) => return None,
            Err(e) => {
                tracing::warn!(key = %blob.meta.key, "failed to open a blob for download: {e}");
                return None;
            }
        }
    };
    part.response(headers, body)
}

/// What a download request asks for, from its query and headers.
pub(crate) fn ask(size: Option<String>, version: Option<u32>, headers: &HeaderMap) -> Ask {
    let known = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok());
    Ask { size, version, known: known.map(str::to_string) }
}

/// Answer a stored file as the service decided: its headers, and 304 for a copy the browser
/// already has. `None` as for [`blob_response`].
pub(crate) async fn download_response(download: Download, request: &HeaderMap) -> Option<Response> {
    if download.unchanged {
        let mut builder = Response::builder().status(StatusCode::NOT_MODIFIED);
        for (name, value) in download.headers {
            // A 304 says nothing about the body it doesn't have.
            if !name.starts_with("content-") {
                builder = builder.header(name, value);
            }
        }
        return builder.body(Body::empty()).ok();
    }
    let range = request.get(header::RANGE).and_then(|v| v.to_str().ok());
    match &download.body {
        FileBody::Stored(blob) => blob_response(blob, range, &download.headers).await,
        FileBody::Small(bytes) => bytes_response(bytes, range, &download.headers),
    }
}

fn bytes_response(bytes: &Bytes, range: Option<&str>, headers: &[(&str, String)]) -> Option<Response> {
    let part = match Part::of(range, bytes.len() as u64) {
        Ok(part) => part,
        Err(refusal) => return refusal,
    };
    let body = match part.span {
        Some((start, end)) => bytes.slice(start as usize..=end as usize),
        None => bytes.clone(),
    };
    part.response(headers, Body::from(body))
}

/// The part of a body of `len` bytes that is sent.
struct Part {
    len: u64,
    /// Inclusive; `None` for all of it.
    span: Option<(u64, u64)>,
}

impl Part {
    /// `Err` holds the 416 answer.
    #[allow(clippy::result_large_err)]
    fn of(range: Option<&str>, len: u64) -> Result<Self, Option<Response>> {
        match range.map(|r| parse_range(r, len)) {
            None | Some(RangeRequest::Ignore) => Ok(Self { len, span: None }),
            Some(RangeRequest::Bytes { start, end }) => Ok(Self { len, span: Some((start, end)) }),
            Some(RangeRequest::Unsatisfiable) => Err(Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Body::empty())
                .ok()),
        }
    }

    fn response(&self, headers: &[(impl AsRef<str>, String)], body: Body) -> Option<Response> {
        let mut builder = Response::builder().header(header::ACCEPT_RANGES, "bytes");
        builder = match self.span {
            None => builder.status(StatusCode::OK).header(header::CONTENT_LENGTH, self.len),
            Some((start, end)) => builder
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_LENGTH, end - start + 1)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{}", self.len)),
        };
        for (name, value) in headers {
            builder = builder.header(name.as_ref(), value);
        }
        builder.body(body).ok()
    }
}
