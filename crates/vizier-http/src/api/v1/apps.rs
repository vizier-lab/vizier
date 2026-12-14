//! Agent apps. The rules live in
//! `vizier_core::service::apps`. The routes are mounted only when the runtime runs with apps on;
//! otherwise every path under `/apps` is a `404`.

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::header,
    middleware,
    response::IntoResponse,
    routing::{any, get, post, put},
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
        self, AppChatRequest, AppChatSent, AppDetail, AppFileContent,
        AppFileEntry, AppFileUpload, AppFromPageRequest, AppFunctionRequest,
        AppFunctionResult, AppQueryRequest, AppQueryResponse, AppScheduleSummary, AppSummary,
        AppTableInfo, AppVersionSummary, CreateAppRequest, DriverOption, RemovedAppSummary,
        SetAppDriverRequest, UpdateAppRequest,
    },
    ui_pages::UiFrameTicket,
};

/// The largest file upload a page may send: 25 MiB of file, in base64, with its name.
const MAX_UPLOAD_BYTES: usize = 36 * 1024 * 1024;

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
        .route("/apps/{app_id}/drivers", get(list_app_drivers))
        .route("/apps/{app_id}/driver", put(set_app_driver))
        .route("/apps/{app_id}/schedules", get(list_app_schedules))
        .route("/apps/{app_id}/db/tables", get(list_app_tables))
        .route("/apps/{app_id}/db/download", get(download_app_database))
        .route("/apps/{app_id}/chat", post(send_app_chat))
        .route(
            "/apps/{app_id}/files",
            get(list_app_files)
                .post(add_app_file)
                .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES)),
        )
        .route("/apps/{app_id}/files/{file_id}", get(get_app_file))
        .route("/apps/{app_id}/files/{file_id}/keep", post(keep_app_file))
        .route("/apps/{app_id}/files/{file_id}/share", post(share_app_file))
        .route(
            "/apps/{app_id}/functions/{name}/call",
            post(call_app_function).layer(DefaultBodyLimit::max(MAX_QUERY_BYTES)),
        )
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
    tag = "apps",
    operation_id = "list_apps",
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
    tag = "apps",
    operation_id = "create_app",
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
    tag = "apps",
    operation_id = "create_app_from_page",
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
    tag = "apps",
    operation_id = "get_app",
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
    tag = "apps",
    operation_id = "get_removed_app",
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
    get,
    tag = "apps",
    operation_id = "list_app_drivers",
    path = "/apps/{app_id}/drivers",
    params(("app_id" = String, Path, description = "App ID")),
    responses((status = 200, description = "Every agent the caller may make the driver, each with what it lacks", body = APIResponse<Vec<DriverOption>>))
)]
pub async fn list_app_drivers(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<Vec<DriverOption>> {
    ok(apps::drivers(&services(&state), &user, &app_id).await?)
}

#[utoipa::path(
    put,
    tag = "apps",
    operation_id = "set_app_driver",
    path = "/apps/{app_id}/driver",
    params(("app_id" = String, Path, description = "App ID")),
    request_body = SetAppDriverRequest,
    responses(
        (status = 200, description = "The app, with a new conversation", body = APIResponse<AppDetail>),
        (status = 403, description = "The caller may not use that agent", body = APIResponse<String>)
    )
)]
pub async fn set_app_driver(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<SetAppDriverRequest>,
) -> Answer<AppDetail> {
    ok(apps::set_driver(&services(&state), &user, &app_id, body).await?)
}

#[utoipa::path(
    post,
    tag = "apps",
    operation_id = "call_app_function",
    path = "/apps/{app_id}/functions/{name}/call",
    params(
        ("app_id" = String, Path, description = "App ID"),
        ("name" = String, Path, description = "Function name")
    ),
    request_body = AppFunctionRequest,
    responses((status = 200, description = "The output, or why there is none", body = APIResponse<AppFunctionResult>))
)]
pub async fn call_app_function(
    Path((app_id, name)): Path<(String, String)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<AppFunctionRequest>,
) -> Answer<AppFunctionResult> {
    ok(apps::call_function(&services(&state), &user, &app_id, &name, body).await?)
}

#[utoipa::path(
    get,
    tag = "apps",
    operation_id = "list_app_schedules",
    path = "/apps/{app_id}/schedules",
    params(("app_id" = String, Path, description = "App ID")),
    responses((status = 200, description = "The app's schedules with their last runs", body = APIResponse<Vec<AppScheduleSummary>>))
)]
pub async fn list_app_schedules(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<Vec<AppScheduleSummary>> {
    ok(apps::schedules(&services(&state), &user, &app_id).await?)
}

#[utoipa::path(
    post,
    tag = "apps",
    operation_id = "send_app_chat",
    path = "/apps/{app_id}/chat",
    params(("app_id" = String, Path, description = "App ID")),
    request_body = AppChatRequest,
    responses(
        (status = 202, description = "Sent, as the caller's message", body = APIResponse<AppChatSent>),
        (status = 409, description = "`no_driver`", body = APIResponse<String>),
        (status = 422, description = "`no_gesture`", body = APIResponse<String>),
        (status = 429, description = "Too many messages", body = APIResponse<String>)
    )
)]
pub async fn send_app_chat(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<AppChatRequest>,
) -> Answer<AppChatSent> {
    let sent = apps::send_chat(&services(&state), &user, &app_id, body).await?;
    Ok(api_response(StatusCode::ACCEPTED, sent))
}

#[derive(Debug, Default, Deserialize)]
pub struct TopicQuery {
    /// The conversation; the app's open one when left out.
    #[serde(default)]
    pub topic: Option<String>,
}

#[utoipa::path(
    get,
    tag = "apps",
    operation_id = "list_app_files",
    path = "/apps/{app_id}/files",
    params(("app_id" = String, Path, description = "App ID"), ("topic" = Option<String>, Query, description = "Conversation")),
    responses((status = 200, description = "The app's files, then the conversation's uploads", body = APIResponse<Vec<AppFileEntry>>))
)]
pub async fn list_app_files(
    Path(app_id): Path<String>,
    Query(query): Query<TopicQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<Vec<AppFileEntry>> {
    ok(apps::files(&services(&state), &user, &app_id, query.topic).await?)
}

#[utoipa::path(
    post,
    tag = "apps",
    operation_id = "add_app_file",
    path = "/apps/{app_id}/files",
    params(("app_id" = String, Path, description = "App ID")),
    request_body = AppFileUpload,
    responses(
        (status = 200, description = "The file as kept", body = APIResponse<AppFileEntry>),
        (status = 422, description = "`too_large` or `empty`", body = APIResponse<String>)
    )
)]
pub async fn add_app_file(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<AppFileUpload>,
) -> Answer<AppFileEntry> {
    ok(apps::add_file(&services(&state), &user, &app_id, body).await?)
}

#[utoipa::path(
    get,
    tag = "apps",
    operation_id = "get_app_file",
    path = "/apps/{app_id}/files/{file_id}",
    params(("app_id" = String, Path, description = "App ID"), ("file_id" = String, Path, description = "App file ID")),
    responses((status = 200, description = "The file with its bytes in base64", body = APIResponse<AppFileContent>))
)]
pub async fn get_app_file(
    Path((app_id, file_id)): Path<(String, String)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Result<(StatusCode, Json<APIResponse<AppFileContent>>), ApiError> {
    ok(apps::file(&services(&state), &user, &app_id, &file_id).await?)
}

#[utoipa::path(
    post,
    tag = "apps",
    operation_id = "keep_app_file",
    path = "/apps/{app_id}/files/{file_id}/keep",
    params(("app_id" = String, Path, description = "App ID"), ("file_id" = String, Path, description = "Upload ID"), ("topic" = Option<String>, Query, description = "Conversation")),
    responses((status = 200, description = "The app's copy of the upload", body = APIResponse<AppFileEntry>))
)]
pub async fn keep_app_file(
    Path((app_id, file_id)): Path<(String, String)>,
    Query(query): Query<TopicQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<AppFileEntry> {
    ok(apps::keep_file(&services(&state), &user, &app_id, &file_id, query.topic).await?)
}

#[utoipa::path(
    post,
    tag = "apps",
    operation_id = "share_app_file",
    path = "/apps/{app_id}/files/{file_id}/share",
    params(("app_id" = String, Path, description = "App ID"), ("file_id" = String, Path, description = "App file ID"), ("topic" = Option<String>, Query, description = "Conversation")),
    responses((status = 200, description = "The conversation's copy of the file", body = APIResponse<AppFileEntry>))
)]
pub async fn share_app_file(
    Path((app_id, file_id)): Path<(String, String)>,
    Query(query): Query<TopicQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<AppFileEntry> {
    ok(apps::share_file(&services(&state), &user, &app_id, &file_id, query.topic).await?)
}

#[utoipa::path(
    get,
    tag = "apps",
    operation_id = "list_app_tables",
    path = "/apps/{app_id}/db/tables",
    params(("app_id" = String, Path, description = "App ID")),
    responses((status = 200, description = "The app's tables with their row counts", body = APIResponse<Vec<AppTableInfo>>))
)]
pub async fn list_app_tables(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<Vec<AppTableInfo>> {
    ok(apps::tables(&services(&state), &user, &app_id).await?)
}

#[utoipa::path(
    get,
    tag = "apps",
    operation_id = "download_app_database",
    path = "/apps/{app_id}/db/download",
    params(("app_id" = String, Path, description = "App ID")),
    responses((status = 200, description = "A consistent copy of the database", content_type = "application/vnd.sqlite3"))
)]
pub async fn download_app_database(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Result<impl IntoResponse, ApiError> {
    let (name, bytes) = apps::database_file(&services(&state), &user, &app_id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/vnd.sqlite3".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    ))
}

#[utoipa::path(
    patch,
    tag = "apps",
    operation_id = "update_app",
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

#[utoipa::path(
    delete,
    tag = "apps",
    operation_id = "delete_app",
    path = "/apps/{app_id}",
    params(("app_id" = String, Path, description = "App ID")),
    responses((status = 200, description = "Removed", body = APIResponse<String>))
)]
pub async fn delete_app(
    Path(app_id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Answer<String> {
    apps::delete(&services(&state), &user, &app_id).await?;
    ok(app_id)
}

#[derive(Debug, Default, Deserialize)]
pub struct VersionsQuery {
    pub before: Option<u32>,
    pub limit: Option<usize>,
}

#[utoipa::path(
    get,
    tag = "apps",
    operation_id = "list_app_versions",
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
    tag = "apps",
    operation_id = "set_app_version",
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
    tag = "apps",
    operation_id = "get_app_frame_ticket",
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
    tag = "apps",
    operation_id = "query_app_database",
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
