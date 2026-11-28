//! Agent apps (`specs/071-agent-apps/contracts/http.md`). The rules live in
//! `vizier_core::service::apps`. The routes are mounted only when the runtime runs with apps on;
//! otherwise every path under `/apps` is a `404` (SC-009).

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    middleware,
    routing::{any, get, post},
};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    auth::{Principal, middleware::require_auth},
    error::ApiError,
    models::response::{APIResponse, api_response},
    state::HTTPState,
};
use vizier_core::service::{
    ServiceError, Services,
    apps::{
        self, AppDetail, AppFromPageRequest, AppQueryRequest, AppQueryResponse, AppSummary,
        AppVersionSummary, CreateAppRequest, RemovedAppSummary, UpdateAppRequest,
    },
    ui_pages::UiFrameTicket,
};

/// The largest query a page may send, its parameters included.
const MAX_QUERY_BYTES: usize = 1024 * 1024;

type Answer<T> = Result<(StatusCode, Json<APIResponse<T>>), ApiError>;

/// The app routes, or a `404` for all of them where apps are off.
pub fn apps_routes(state: HTTPState) -> Router<HTTPState> {
    if state.deps.apps.is_none() {
        return Router::new()
            .route("/apps", any(off))
            .route("/apps/{*rest}", any(off));
    }
    Router::new()
        .route("/apps", get(list_apps).post(create_app))
        .route("/apps/from-page", post(create_app_from_page))
        .route(
            "/apps/{app_id}",
            get(get_app).patch(update_app).delete(delete_app),
        )
        .route("/apps/{app_id}/removed", get(get_removed_app))
        .route("/apps/{app_id}/versions", get(list_app_versions))
        .route("/apps/{app_id}/current", post(set_app_version))
        .route("/apps/{app_id}/frame-ticket", get(app_frame_ticket))
        .route(
            "/apps/{app_id}/db/query",
            post(query_app).layer(DefaultBodyLimit::max(MAX_QUERY_BYTES)),
        )
        .layer(middleware::from_fn_with_state(state, require_auth))
}

async fn off() -> ApiError {
    ApiError(ServiceError::NotFound("not found".into()))
}

fn services(state: &HTTPState) -> Services {
    Services::new(state.deps.clone())
}

fn ok<T: serde::Serialize + Clone>(value: T) -> Answer<T> {
    Ok(api_response(StatusCode::OK, value))
}

#[utoipa::path(
    get,
    path = "/apps",
    responses((status = 200, description = "The caller's apps, oldest first", body = APIResponse<Vec<AppSummary>>))
)]
pub async fn list_apps(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<Vec<AppSummary>> {
    ok(apps::list(&services(&state), &user).await?)
}

#[utoipa::path(
    post,
    path = "/apps",
    request_body = CreateAppRequest,
    responses((status = 201, description = "A new draft app", body = APIResponse<AppDetail>))
)]
pub async fn create_app(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<CreateAppRequest>,
) -> Answer<AppDetail> {
    let app = apps::create(&services(&state), &user, body).await?;
    Ok(api_response(StatusCode::CREATED, app))
}

#[utoipa::path(
    post,
    path = "/apps/from-page",
    request_body = AppFromPageRequest,
    responses(
        (status = 201, description = "An app whose first version is the page", body = APIResponse<AppDetail>),
        (status = 404, description = "Not the caller's conversation, or no such page or version", body = APIResponse<String>)
    )
)]
pub async fn create_app_from_page(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<AppFromPageRequest>,
) -> Answer<AppDetail> {
    let app = apps::from_page(&services(&state), &user, body).await?;
    Ok(api_response(StatusCode::CREATED, app))
}

#[utoipa::path(
    get,
    path = "/apps/{app_id}",
    params(("app_id" = String, Path, description = "App ID, e.g. ap_3f9K…")),
    responses(
        (status = 200, description = "The app", body = APIResponse<AppDetail>),
        (status = 404, description = "Not found, or another person's", body = APIResponse<String>)
    )
)]
pub async fn get_app(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<AppDetail> {
    ok(apps::get(&services(&state), &user, &app_id).await?)
}

#[utoipa::path(
    get,
    path = "/apps/{app_id}/removed",
    params(("app_id" = String, Path, description = "App ID")),
    responses(
        (status = 200, description = "What the removed app was called", body = APIResponse<RemovedAppSummary>),
        (status = 404, description = "Not a removed app of the caller's", body = APIResponse<String>)
    )
)]
pub async fn get_removed_app(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<RemovedAppSummary> {
    ok(apps::removed(&services(&state), &user, &app_id).await?)
}

#[utoipa::path(
    patch,
    path = "/apps/{app_id}",
    params(("app_id" = String, Path, description = "App ID")),
    request_body = UpdateAppRequest,
    responses(
        (status = 200, description = "The app as changed", body = APIResponse<AppDetail>),
        (status = 422, description = "`draft_cannot_lock`", body = APIResponse<String>)
    )
)]
pub async fn update_app(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<UpdateAppRequest>,
) -> Answer<AppDetail> {
    ok(apps::update(&services(&state), &user, &app_id, body).await?)
}

#[derive(Debug, Default, Deserialize)]
pub struct DeleteQuery {
    /// Only remove a draft none of whose conversations has a message.
    #[serde(default)]
    pub if_draft_unused: Option<u8>,
}

#[utoipa::path(
    delete,
    path = "/apps/{app_id}",
    params(
        ("app_id" = String, Path, description = "App ID"),
        ("if_draft_unused" = Option<u8>, Query, description = "1: only an unused draft")
    ),
    responses(
        (status = 200, description = "Removed", body = APIResponse<String>),
        (status = 409, description = "`draft_in_use`", body = APIResponse<String>)
    )
)]
pub async fn delete_app(
    Path(app_id): Path<String>,
    Query(query): Query<DeleteQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<String> {
    let unused = query.if_draft_unused.is_some_and(|flag| flag != 0);
    apps::delete(&services(&state), &user, &app_id, unused).await?;
    ok(app_id)
}

#[derive(Debug, Default, Deserialize)]
pub struct VersionsQuery {
    pub before: Option<u32>,
    pub limit: Option<usize>,
}

#[utoipa::path(
    get,
    path = "/apps/{app_id}/versions",
    params(
        ("app_id" = String, Path, description = "App ID"),
        ("before" = Option<u32>, Query, description = "Only versions below this one"),
        ("limit" = Option<usize>, Query, description = "At most 100")
    ),
    responses((status = 200, description = "Versions, newest first", body = APIResponse<Vec<AppVersionSummary>>))
)]
pub async fn list_app_versions(
    Path(app_id): Path<String>,
    Query(query): Query<VersionsQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<Vec<AppVersionSummary>> {
    ok(apps::versions(&services(&state), &user, &app_id, query.before, query.limit).await?)
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct SetAppVersionRequest {
    pub version: u32,
}

#[utoipa::path(
    post,
    path = "/apps/{app_id}/current",
    params(("app_id" = String, Path, description = "App ID")),
    request_body = SetAppVersionRequest,
    responses((status = 200, description = "The app running that version; its data is untouched", body = APIResponse<AppDetail>))
)]
pub async fn set_app_version(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<SetAppVersionRequest>,
) -> Answer<AppDetail> {
    ok(apps::set_current(&services(&state), &user, &app_id, body.version).await?)
}

#[derive(Debug, Default, Deserialize)]
pub struct TicketQuery {
    pub version: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/apps/{app_id}/frame-ticket",
    params(
        ("app_id" = String, Path, description = "App ID"),
        ("version" = Option<u32>, Query, description = "The running version by default")
    ),
    responses((status = 200, description = "Where to load a frame of the app from", body = APIResponse<UiFrameTicket>))
)]
pub async fn app_frame_ticket(
    Path(app_id): Path<String>,
    Query(query): Query<TicketQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<UiFrameTicket> {
    ok(apps::frame_ticket(&services(&state), &user, &app_id, query.version).await?)
}

#[utoipa::path(
    post,
    path = "/apps/{app_id}/db/query",
    params(("app_id" = String, Path, description = "App ID")),
    request_body = AppQueryRequest,
    responses(
        (status = 200, description = "The rows, and for a write the rows changed", body = APIResponse<AppQueryResponse>),
        (status = 422, description = "`refused`, `error`, `too_large` or `timeout`", body = APIResponse<String>)
    )
)]
pub async fn query_app(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<AppQueryRequest>,
) -> Answer<AppQueryResponse> {
    ok(apps::query(&services(&state), &user, &app_id, body).await?)
}
