//! The artifact gallery API.
//!
//! Reads (list/detail/content/activity) need artifact **view**; delete needs **manage**. The
//! checks are `vizier_core::service::artifacts`'; this module extracts, shapes responses and
//! answers `Range` requests (`range.rs`).

use axum::{
    Extension, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::Response,
    routing::{delete, get},
};
use serde::Deserialize;

use vizier_core::{
    schema::ArtifactDeleteResult,
    service::{ServiceError, artifacts as service},
};
use crate::{
    error::ApiError,
    api::v1::{
        integrations::svc,
        range::{ask, download_response},
    },
    models::{
        self,
        response::{APIResponse, api_response, err_response},
    },
    state::HTTPState,
};

pub use service::{
    ArtifactActivityView, ArtifactDetailView, ArtifactEventView, ArtifactItemView, ArtifactListView,
    ArtifactReferenceView,
};

pub fn artifacts() -> Router<HTTPState> {
    Router::new()
        .route("/", get(list_artifacts))
        .route("/activity", get(activity))
        .route("/{artifact_id}", get(artifact_detail))
        .route("/{artifact_id}", delete(delete_artifact))
        .route("/{artifact_id}/content", get(artifact_content))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ArtifactListQuery {
    pub q: Option<String>,
    pub kind: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ArtifactActivityQuery {
    pub cursor: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ArtifactContentQuery {
    /// `card` (480 px) or `screen` (2560 px): a smaller copy of an image. An image that already
    /// fits, or an animation at `screen`, comes as it is.
    pub size: Option<String>,
    /// The artifact's `version`. While it is the current one the answer may be kept for good;
    /// the current content is returned either way.
    pub v: Option<u32>,
}

/// The service's refusal in this API's plain error shape.
fn refuse<T: serde::Serialize + Clone>(e: ServiceError) -> models::response::Response<T> {
    err_response(
        StatusCode::from_u16(e.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        e.message().to_string(),
    )
}

#[utoipa::path(
    get,
    tag = "agent_artifacts",
    operation_id = "list_agent_artifacts",
    path = "/agents/{agent_id}/artifacts",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ArtifactListQuery
    ),
    responses(
        (status = 200, description = "One page of artifacts, newest change first", body = APIResponse<ArtifactListView>),
        (status = 400, description = "Malformed cursor", body = APIResponse<String>),
        (status = 403, description = "No artifact view permission", body = APIResponse<String>),
        (status = 404, description = "Agent not found", body = APIResponse<String>)
    )
)]
pub async fn list_artifacts(
    Path(agent_id): Path<String>,
    Query(params): Query<ArtifactListQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
) -> models::response::Response<ArtifactListView> {
    let query = service::ArtifactQuery {
        q: params.q,
        kind: params.kind,
        from: params.from,
        to: params.to,
        cursor: params.cursor,
        limit: params.limit,
    };
    match service::list(&svc(&state), &user, &agent_id, query).await {
        Ok(view) => api_response(StatusCode::OK, view),
        Err(e) => refuse(e),
    }
}

#[utoipa::path(
    get,
    tag = "agent_artifacts",
    operation_id = "list_agent_artifact_activity",
    path = "/agents/{agent_id}/artifacts/activity",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ArtifactActivityQuery
    ),
    responses(
        (status = 200, description = "The agent's artifact change log, newest first", body = APIResponse<ArtifactActivityView>),
        (status = 400, description = "Malformed cursor", body = APIResponse<String>),
        (status = 403, description = "No artifact view permission", body = APIResponse<String>),
        (status = 404, description = "Agent not found", body = APIResponse<String>)
    )
)]
pub async fn activity(
    Path(agent_id): Path<String>,
    Query(params): Query<ArtifactActivityQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
) -> models::response::Response<ArtifactActivityView> {
    match service::activity(&svc(&state), &user, &agent_id, params.cursor.as_deref(), params.limit).await {
        Ok(view) => api_response(StatusCode::OK, view),
        Err(e) => refuse(e),
    }
}

#[utoipa::path(
    get,
    tag = "agent_artifacts",
    operation_id = "get_agent_artifact",
    path = "/agents/{agent_id}/artifacts/{artifact_id}",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("artifact_id" = String, Path, description = "Artifact ID")
    ),
    responses(
        (status = 200, description = "Artifact detail with references and change history", body = APIResponse<ArtifactDetailView>),
        (status = 403, description = "No artifact view permission", body = APIResponse<String>),
        (status = 404, description = "Agent or artifact not found", body = APIResponse<String>)
    )
)]
pub async fn artifact_detail(
    Path((agent_id, artifact_id)): Path<(String, String)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
) -> models::response::Response<ArtifactDetailView> {
    match service::detail(&svc(&state), &user, &agent_id, &artifact_id).await {
        Ok(view) => api_response(StatusCode::OK, view),
        Err(e) => refuse(e),
    }
}

#[utoipa::path(
    get,
    tag = "agent_artifacts",
    operation_id = "get_agent_artifact_content",
    path = "/agents/{agent_id}/artifacts/{artifact_id}/content",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("artifact_id" = String, Path, description = "Artifact ID"),
        ArtifactContentQuery
    ),
    responses(
        (status = 200, description = "Current artifact bytes", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 206, description = "A byte range of the current content", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 304, description = "The copy named by `If-None-Match` is current"),
        (status = 400, description = "Unknown size", body = APIResponse<String>),
        (status = 403, description = "No artifact view permission", body = APIResponse<String>),
        (status = 404, description = "Artifact not found or content unavailable", body = APIResponse<String>),
        (status = 415, description = "`no_preview`: a size was asked for and none can be made of this file", body = APIResponse<String>)
    )
)]
pub async fn artifact_content(
    Path((agent_id, artifact_id)): Path<(String, String)>,
    Query(query): Query<ArtifactContentQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
    headers: axum::http::HeaderMap,
) -> Response {
    let ask = ask(query.size, query.v, &headers);
    let answer = match service::content(&svc(&state), &user, &agent_id, &artifact_id, &ask).await {
        Ok(download) => download_response(download, &headers).await,
        Err(e) => return ApiError(e).uncached(),
    };
    answer.unwrap_or_else(|| {
        ApiError(ServiceError::NotFound("artifact content is unavailable".into())).uncached()
    })
}

#[utoipa::path(
    delete,
    tag = "agent_artifacts",
    operation_id = "delete_agent_artifact",
    path = "/agents/{agent_id}/artifacts/{artifact_id}",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("artifact_id" = String, Path, description = "Artifact ID")
    ),
    responses(
        (status = 200, description = "Artifact deleted", body = APIResponse<ArtifactDeleteResult>),
        (status = 403, description = "No artifact manage permission", body = APIResponse<String>),
        (status = 404, description = "Agent or artifact not found", body = APIResponse<String>)
    )
)]
pub async fn delete_artifact(
    Path((agent_id, artifact_id)): Path<(String, String)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
) -> models::response::Response<ArtifactDeleteResult> {
    match service::delete(&svc(&state), &user, &agent_id, &artifact_id).await {
        Ok(result) => api_response(StatusCode::OK, result),
        Err(e) => refuse(e),
    }
}
