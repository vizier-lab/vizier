use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use axum::{
    body::Body,
    extract::{Extension, FromRequest, Path, Query, Request, State},
    http::{StatusCode, header::{CONTENT_LENGTH, CONTENT_TYPE}},
    response::{IntoResponse, Response},
};
use axum_extra::extract::Multipart;
use futures::{StreamExt, TryStreamExt};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    api::v1::integrations::svc,
    auth::Principal,
    error::ApiError,
    models::response::{APIResponse, api_response},
    state::HTTPState,
};
use vizier_core::service::{ServiceError, Services, files as service};

use super::range::{ask, download_response};

pub use service::UploadResponse;

#[derive(Debug, Deserialize, Clone, ToSchema)]
pub struct UploadRequest {
    /// Base64-encoded file content
    pub file: String,
    /// Original filename
    pub filename: String,
}

/// The upload form.
#[derive(ToSchema)]
#[allow(dead_code)]
pub struct UploadForm {
    /// The file, with its name.
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[utoipa::path(
    post,
    tag = "files",
    operation_id = "upload_file",
    path = "/files/upload",
    request_body(content(
        (UploadRequest = "application/json"),
        (UploadForm = "multipart/form-data")
    ), description = "A form with the file in it, which is stored as it arrives, or the file as base64 in JSON"),
    responses(
        (status = 201, description = "The file is stored", body = APIResponse<UploadResponse>),
        (status = 401, description = "Unauthorized", body = APIResponse<String>),
        (status = 400, description = "No file, no name, an empty file or bad base64", body = APIResponse<String>),
        (status = 413, description = "`file_too_large`: over `max_upload_bytes` of `/utils/capabilities`", body = APIResponse<String>),
        (status = 500, description = "Internal server error", body = APIResponse<String>)
    )
)]
pub async fn upload_file(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    request: Request,
) -> Response {
    match store(&svc(&state), &user, request).await {
        Ok(uploaded) => api_response(StatusCode::CREATED, uploaded).into_response(),
        Err(e) => ApiError(e).into_response(),
    }
}

/// What a request may weigh beside its file: the form's own lines, or the JSON around it.
const AROUND: u64 = 64 * 1024;

async fn store(s: &Services, user: &Principal, request: Request) -> Result<UploadResponse, ServiceError> {
    let (form, declared) = {
        let header = |name| request.headers().get(name).and_then(|v| v.to_str().ok());
        (
            header(CONTENT_TYPE).is_some_and(|kind| kind.starts_with("multipart/form-data")),
            header(CONTENT_LENGTH).and_then(|len| len.parse::<u64>().ok()),
        )
    };
    let limit = service::max_bytes(s);
    // Base64 takes four characters for three bytes.
    let most = limit.map(|limit| if form { limit } else { limit.div_ceil(3) * 4 } + AROUND);
    if let (Some(most), Some(declared)) = (most, declared)
        && declared > most
    {
        return Err(service::too_large(limit));
    }
    if form {
        let over = Arc::new(AtomicBool::new(false));
        let stored = store_form(s, user, request.map(|body| paced(body, most, over.clone()))).await;
        return stored.map_err(|e| if over.load(Ordering::Relaxed) { service::too_large(limit) } else { e });
    }
    let mut body = Vec::new();
    let mut chunks = request.into_body().into_data_stream();
    while let Some(chunk) = chunks.next().await {
        body.extend_from_slice(&chunk.map_err(|_| ServiceError::invalid("The upload broke off"))?);
        if most.is_some_and(|most| body.len() as u64 > most) {
            return Err(service::too_large(limit));
        }
    }
    let body: UploadRequest = serde_json::from_slice(&body)
        .map_err(|e| ServiceError::invalid(format!("not a readable upload: {e}")))?;
    service::upload(s, user, &body.file, body.filename).await
}

/// `body` one chunk at a time, up to `most` bytes. The form parser reads for as long as something
/// is ready, so without a pause a fast sender fills memory before the first byte is stored.
/// `over` is set when it was too much.
fn paced(body: Body, most: Option<u64>, over: Arc<AtomicBool>) -> Body {
    let chunks = futures::stream::try_unfold((body.into_data_stream(), 0u64), move |(mut chunks, total)| {
        let over = over.clone();
        async move {
            if total > 0 {
                tokio::task::yield_now().await;
            }
            let Some(chunk) = chunks.next().await.transpose().map_err(std::io::Error::other)? else {
                return Ok(None);
            };
            let total = total + chunk.len() as u64;
            if most.is_some_and(|most| total > most) {
                over.store(true, Ordering::Relaxed);
                return Err(std::io::Error::other("larger than the upload limit"));
            }
            Ok(Some((chunk, (chunks, total))))
        }
    });
    Body::from_stream(chunks)
}

async fn store_form(s: &Services, user: &Principal, request: Request) -> Result<UploadResponse, ServiceError> {
    let bad = |e: &dyn std::fmt::Display| ServiceError::invalid(format!("not a readable upload: {e}"));
    let mut form = Multipart::from_request(request, &()).await.map_err(|e| bad(&e))?;
    while let Some(field) = form.next_field().await.map_err(|e| bad(&e))? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or_default().to_string();
        let bytes = field.map_err(std::io::Error::other);
        return service::upload_stream(s, user, name, Box::pin(bytes)).await;
    }
    Err(ServiceError::invalid("the upload needs a 'file' part"))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileQuery {
    /// `card` (480 px) or `screen` (2560 px): a smaller copy of an image. An image that already
    /// fits, or an animation at `screen`, comes as it is.
    pub size: Option<String>,
}

#[utoipa::path(
    get,
    tag = "files",
    operation_id = "download_file",
    path = "/files/{file_id}",
    params(
        ("file_id" = String, Path, description = "File ID to download"),
        FileQuery
    ),
    responses(
        (status = 200, description = "File downloaded", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 206, description = "A byte range of it", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 304, description = "The copy named by `If-None-Match` is current"),
        (status = 400, description = "Unknown size", body = APIResponse<String>),
        (status = 401, description = "Unauthorized", body = APIResponse<String>),
        (status = 404, description = "No such file, or not one the caller may read", body = APIResponse<String>),
        (status = 415, description = "`no_preview`: a size was asked for and none can be made of this file", body = APIResponse<String>)
    )
)]
pub async fn download_file(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(file_id): Path<String>,
    Query(query): Query<FileQuery>,
    headers: axum::http::HeaderMap,
) -> Response {
    let found = service::download(&svc(&state), &user, &file_id, &ask(query.size, None, &headers)).await;
    let answer = match found {
        Ok(download) => download_response(download, &headers).await,
        Err(e) => return ApiError(e).uncached(),
    };
    answer.unwrap_or_else(|| ApiError(ServiceError::NotFound("File not found".into())).uncached())
}
