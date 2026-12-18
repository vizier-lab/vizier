//! Settings › Cleanup: the periods, the next runs, and "Clean up now". The rules are in
//! `vizier_core::service::cleanup`.

use axum::{
    Extension, Json, Router,
    extract::State,
    middleware,
    response::Response,
    routing::{get, post},
};
use reqwest::StatusCode;

use crate::{
    api::v1::integrations::{failure, ok, svc},
    auth::{
        Principal,
        middleware::{PermissionState, require_auth, require_permission},
    },
    models::response::APIResponse,
    state::HTTPState,
};
use vizier_core::schema::cleanup::{CleanupPreview, CleanupRun, CleanupSettings, CleanupStatus};
use vizier_core::service::cleanup as service;

/// An optional settings body. Read by hand, so an empty body means the current settings whether
/// or not a content type came with it.
#[allow(clippy::result_large_err)]
fn optional_settings(body: &[u8]) -> Result<Option<CleanupSettings>, Response> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<CleanupSettings>>(body)
        .map_err(|e| failure(vizier_core::service::ServiceError::invalid(format!("not cleanup settings: {e}")), None))
}

pub fn cleanup(state: HTTPState) -> Router<HTTPState> {
    let permission = PermissionState { permission: vizier_core::access::perm::SETTINGS_CLEANUP.to_string() };
    Router::new()
        .route("/", get(get_cleanup).put(put_cleanup))
        .route("/preview", post(preview_cleanup))
        .route("/run", post(run_cleanup))
        .route_layer(middleware::from_fn_with_state(permission, require_permission))
        .route_layer(middleware::from_fn_with_state(state, require_auth))
}

#[utoipa::path(
    get,
    tag = "cleanup",
    operation_id = "get_cleanup",
    path = "/cleanup",
    responses(
        (status = 200, description = "The periods, where they are set, when each cleanup runs next, and the last run", body = APIResponse<CleanupStatus>),
        (status = 403, description = "Needs settings:cleanup")
    )
)]
pub async fn get_cleanup(State(state): State<HTTPState>, Extension(user): Extension<Principal>) -> Response {
    match service::get(&svc(&state), &user).await {
        Ok(status) => ok(StatusCode::OK, status),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    put,
    tag = "cleanup",
    operation_id = "put_cleanup",
    path = "/cleanup",
    request_body = CleanupSettings,
    responses(
        (status = 200, description = "Saved. A cleanup turned on, or given a new period, runs one period from now", body = APIResponse<CleanupStatus>),
        (status = 400, description = "A period outside 1 to 3650 days"),
        (status = 403, description = "Needs settings:cleanup"),
        (status = 409, description = "`managed_by_config`: the server's configuration file sets cleanup")
    )
)]
pub async fn put_cleanup(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<CleanupSettings>,
) -> Response {
    match service::put(&svc(&state), &user, body).await {
        Ok(status) => ok(StatusCode::OK, status),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    post,
    tag = "cleanup",
    operation_id = "preview_cleanup",
    path = "/cleanup/preview",
    request_body(content = Option<CleanupSettings>, description = "Periods to count with; the current ones when absent"),
    responses(
        (status = 200, description = "What a run would remove. Nothing is removed", body = APIResponse<CleanupPreview>),
        (status = 400, description = "A period outside 1 to 3650 days"),
        (status = 403, description = "Needs settings:cleanup")
    )
)]
pub async fn preview_cleanup(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    body: axum::body::Bytes,
) -> Response {
    let settings = match optional_settings(&body) {
        Ok(settings) => settings,
        Err(response) => return response,
    };
    match service::preview(&svc(&state), &user, settings).await {
        Ok(preview) => ok(StatusCode::OK, preview),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    post,
    tag = "cleanup",
    operation_id = "run_cleanup",
    path = "/cleanup/run",
    request_body(content = Option<CleanupSettings>, description = "Periods to run with; the current ones when absent"),
    responses(
        (status = 200, description = "The run, once it has finished. The next automatic runs don't move", body = APIResponse<CleanupRun>),
        (status = 400, description = "`nothing_to_clean`: both cleanups are off, or a period is out of range"),
        (status = 403, description = "Needs settings:cleanup"),
        (status = 409, description = "`in_progress`: a cleanup is already running"),
        (status = 503, description = "No node runs the scheduler")
    )
)]
pub async fn run_cleanup(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    body: axum::body::Bytes,
) -> Response {
    let settings = match optional_settings(&body) {
        Ok(settings) => settings,
        Err(response) => return response,
    };
    match service::run(&svc(&state), &user, settings).await {
        Ok(run) => ok(StatusCode::OK, run),
        Err(e) => failure(e, None),
    }
}
