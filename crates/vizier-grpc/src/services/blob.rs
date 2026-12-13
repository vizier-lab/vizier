//! Byte streams: a [`BlobHeader`] first, then the bytes in chunks. A REST download's
//! `Content-Type`, `Content-Disposition` and `Content-Range` become the header's fields.

use futures::StreamExt;
use tonic::Status;
use tonic::codegen::BoxStream;
use vizier_core::service::files::{RangeRequest, parse_range};
use vizier_core::storage::blob::BlobRef;

use crate::proto::{BlobChunk, BlobHeader, blob_chunk::Part};

/// The most bytes one chunk carries.
const CHUNK: usize = 64 * 1024;

fn header(header: BlobHeader) -> Result<BlobChunk, Status> {
    Ok(BlobChunk {
        part: Some(Part::Header(header)),
    })
}

/// `data`, held in memory, as a stream.
pub(crate) fn bytes(
    content_type: &str,
    name: Option<String>,
    data: Vec<u8>,
) -> BoxStream<BlobChunk> {
    let first = header(BlobHeader {
        content_type: content_type.to_string(),
        length: Some(data.len() as u64),
        name,
        range: None,
    });
    let chunks: Vec<Result<BlobChunk, Status>> = data
        .chunks(CHUNK)
        .map(|c| {
            Ok(BlobChunk {
                part: Some(Part::Data(c.to_vec())),
            })
        })
        .collect();
    Box::pin(futures::stream::iter(std::iter::once(first).chain(chunks)))
}

/// A stored object, or the range a request names (`bytes=0-1023`), as a stream. `NOT_FOUND`
/// when it vanished, `OUT_OF_RANGE` when the range cannot be satisfied.
pub(crate) async fn blob(
    blob: &BlobRef,
    range: Option<&str>,
    content_type: &str,
    name: Option<String>,
) -> Result<BoxStream<BlobChunk>, Status> {
    let len = blob.meta.size;
    let span = match range.map(|r| parse_range(r, len)) {
        None | Some(RangeRequest::Ignore) => None,
        Some(RangeRequest::Unsatisfiable) => {
            return Err(Status::out_of_range(format!(
                "the range cannot be satisfied: bytes */{len}"
            )));
        }
        Some(RangeRequest::Bytes { start, end }) => Some((start, end)),
    };
    let first = header(BlobHeader {
        content_type: content_type.to_string(),
        length: Some(span.map_or(len, |(start, end)| end - start + 1)),
        name,
        range: span.map(|(start, end)| format!("bytes {start}-{end}/{len}")),
    });
    if len == 0 {
        return Ok(Box::pin(futures::stream::iter([first])));
    }
    let stream = match blob.open(span).await {
        Ok(Some(stream)) => stream,
        Ok(None) => return Err(Status::not_found("file not found")),
        Err(e) => {
            tracing::warn!(key = %blob.meta.key, "failed to open a blob for download: {e}");
            return Err(Status::not_found("file not found"));
        }
    };
    let body = stream.map(|chunk| match chunk {
        Ok(bytes) => Ok(BlobChunk {
            part: Some(Part::Data(bytes.to_vec())),
        }),
        Err(e) => Err(Status::internal(format!("reading the file failed: {e}"))),
    });
    Ok(Box::pin(futures::stream::iter([first]).chain(body)))
}
