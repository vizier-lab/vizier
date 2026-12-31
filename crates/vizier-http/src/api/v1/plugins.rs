//! Plugins: what is installed, and installing, updating and removing them. The rules and views are
//! in `vizier_core::service::plugins`.

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
    api::v1::integrations::{ok, svc},
    auth::{
        Principal,
        middleware::{PermissionState, require_auth, require_permission},
    },
    error::ApiError,
    models::response::APIResponse,
    state::HTTPState,
};
use vizier_core::service::{ServiceError, plugins as service};

pub use service::{ApproveInstall, InstallView, PluginDetail, PluginPatch, PluginView, StartInstall};
pub use vizier_core::plugins::output::OutputPart;

pub fn plugins(state: HTTPState) -> Router<HTTPState> {
    let permission = PermissionState { permission: vizier_core::access::perm::SETTINGS_PLUGINS.to_string() };
    Router::new()
        .route("/", get(list_plugins))
        .route("/installs", get(list_plugin_installs).post(start_plugin_install))
        .route("/installs/{id}", get(get_plugin_install))
        .route("/installs/{id}/approve", post(approve_plugin_install))
        .route("/installs/{id}/check", post(check_plugin_install))
        .route("/installs/{id}/cancel", post(cancel_plugin_install))
        .route("/installs/{id}/retry", post(retry_plugin_install))
        .route("/installs/{id}/output", get(get_plugin_install_output))
        .route("/{id}", get(get_plugin).put(update_plugin).delete(remove_plugin))
        .route("/{id}/restart", post(restart_plugin))
        .route("/{id}/go-back", post(go_back_plugin))
        .route("/{id}/output", get(get_plugin_output))
        .route_layer(middleware::from_fn_with_state(permission, require_permission))
        .route_layer(middleware::from_fn_with_state(state, require_auth))
}

fn answer<T: Serialize>(result: Result<T, ServiceError>) -> Response {
    match result {
        Ok(value) => ok(StatusCode::OK, value),
        Err(e) => ApiError(e).into_response(),
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct ConfirmQuery {
    #[serde(default)]
    pub confirm: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PluginOutputQuery {
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub after: u64,
}

#[derive(Debug, Default, Deserialize)]
pub struct InstallOutputQuery {
    #[serde(default)]
    pub after: u64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PluginRemoved {
    pub id: String,
}

#[utoipa::path(
    get,
    tag = "plugins",
    operation_id = "list_plugins",
    path = "/plugins",
    responses(
        (status = 200, description = "The installed plugins by name, how each does and what it adds", body = APIResponse<Vec<PluginView>>),
        (status = 403, description = "Needs settings:plugins")
    )
)]
pub async fn list_plugins(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Response {
    answer(service::list(&svc(&state), &user).await)
}
#[utoipa::path(
    get,
    tag = "plugins",
    operation_id = "get_plugin",
    path = "/plugins/{id}",
    params(
        ("id" = String, Path, description = "Plugin id")
    ),
    responses(
        (status = 200, description = "One installed plugin", body = APIResponse<PluginDetail>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such plugin")
    )
)]
pub async fn get_plugin(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::get(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    put,
    tag = "plugins",
    operation_id = "update_plugin",
    path = "/plugins/{id}",
    params(
        ("id" = String, Path, description = "Plugin id")
    ),
    request_body = PluginPatch,
    responses(
        (status = 200, description = "Turned on or off, or its settings and limits changed", body = APIResponse<PluginDetail>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such plugin"),
        (status = 409, description = "`needs_confirming` with what turning it off affects; send it again with `confirm`. `plugin_missing` when it needs another plugin")
    )
)]
pub async fn update_plugin(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Json(body): Json<PluginPatch>,
) -> Response {
    answer(service::update(&svc(&state), &user, &id, body).await)
}
#[utoipa::path(
    delete,
    tag = "plugins",
    operation_id = "remove_plugin",
    path = "/plugins/{id}",
    params(
        ("id" = String, Path, description = "Plugin id"),
        ("confirm" = Option<String>, Query, description = "The token of a `needs_confirming` answer")
    ),
    responses(
        (status = 200, description = "Removed with its files. What agents set up for it is kept", body = APIResponse<PluginRemoved>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such plugin"),
        (status = 409, description = "`needs_confirming` with what this affects; send it again with `confirm`")
    )
)]
pub async fn remove_plugin(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Query(query): Query<ConfirmQuery>,
) -> Response {
    answer(service::remove(&svc(&state), &user, &id, query.confirm.as_deref()).await.map(|()| PluginRemoved { id }))
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "restart_plugin",
    path = "/plugins/{id}/restart",
    params(
        ("id" = String, Path, description = "Plugin id")
    ),
    responses(
        (status = 200, description = "Its programs are started again", body = APIResponse<PluginDetail>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such plugin")
    )
)]
pub async fn restart_plugin(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::restart(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "go_back_plugin",
    path = "/plugins/{id}/go-back",
    params(
        ("id" = String, Path, description = "Plugin id")
    ),
    responses(
        (status = 200, description = "The version before is in force again", body = APIResponse<PluginDetail>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such plugin"),
        (status = 409, description = "There is no version before, or another plugin needs this one")
    )
)]
pub async fn go_back_plugin(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::go_back(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    get,
    tag = "plugins",
    operation_id = "get_plugin_output",
    path = "/plugins/{id}/output",
    params(
        ("id" = String, Path, description = "Plugin id"),
        ("node" = Option<String>, Query, description = "The node that runs it; the first one if left out"),
        ("after" = Option<u64>, Query, description = "`next` of the part before")
    ),
    responses(
        (status = 200, description = "What it printed lately, without secrets", body = APIResponse<OutputPart>),
        (status = 403, description = "Needs settings:plugins")
    )
)]
pub async fn get_plugin_output(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Query(query): Query<PluginOutputQuery>,
) -> Response {
    answer(service::output(&svc(&state), &user, &id, query.node.as_deref(), query.after).await)
}
#[utoipa::path(
    get,
    tag = "plugins",
    operation_id = "list_plugin_installs",
    path = "/plugins/installs",
    responses(
        (status = 200, description = "The installs and updates of the last day, newest first", body = APIResponse<Vec<InstallView>>),
        (status = 403, description = "Needs settings:plugins")
    )
)]
pub async fn list_plugin_installs(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Response {
    answer(service::list_installs(&svc(&state), &user).await)
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "start_plugin_install",
    path = "/plugins/installs",
    request_body = StartInstall,
    responses(
        (status = 200, description = "The package is being fetched. Nothing of it is run", body = APIResponse<InstallView>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such plugin to update"),
        (status = 422, description = "The source can't be used: `credentials_in_url` or `refused`")
    )
)]
pub async fn start_plugin_install(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<StartInstall>,
) -> Response {
    answer(service::start_install(&svc(&state), &user, body).await)
}
#[utoipa::path(
    get,
    tag = "plugins",
    operation_id = "get_plugin_install",
    path = "/plugins/installs/{id}",
    params(
        ("id" = String, Path, description = "Install id")
    ),
    responses(
        (status = 200, description = "How far it is, with the review once the package was read", body = APIResponse<InstallView>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such install")
    )
)]
pub async fn get_plugin_install(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::get_install(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "approve_plugin_install",
    path = "/plugins/installs/{id}/approve",
    params(
        ("id" = String, Path, description = "Install id")
    ),
    request_body = ApproveInstall,
    responses(
        (status = 200, description = "It is built and turned on", body = APIResponse<InstallView>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such install"),
        (status = 409, description = "`changed_since_review`, or `blocked` when something it needs is missing")
    )
)]
pub async fn approve_plugin_install(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Json(body): Json<ApproveInstall>,
) -> Response {
    answer(service::approve(&svc(&state), &user, &id, body).await)
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "check_plugin_install",
    path = "/plugins/installs/{id}/check",
    params(
        ("id" = String, Path, description = "Install id")
    ),
    responses(
        (status = 200, description = "What it needs was looked for again", body = APIResponse<InstallView>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such install")
    )
)]
pub async fn check_plugin_install(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::check_install(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "cancel_plugin_install",
    path = "/plugins/installs/{id}/cancel",
    params(
        ("id" = String, Path, description = "Install id")
    ),
    responses(
        (status = 200, description = "It is stopped. An installed version isn't touched", body = APIResponse<InstallView>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such install")
    )
)]
pub async fn cancel_plugin_install(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::cancel(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    post,
    tag = "plugins",
    operation_id = "retry_plugin_install",
    path = "/plugins/installs/{id}/retry",
    params(
        ("id" = String, Path, description = "Install id")
    ),
    responses(
        (status = 200, description = "It begins again", body = APIResponse<InstallView>),
        (status = 403, description = "Needs settings:plugins"),
        (status = 404, description = "No such install"),
        (status = 409, description = "It is still going on")
    )
)]
pub async fn retry_plugin_install(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
) -> Response {
    answer(service::retry(&svc(&state), &user, &id).await)
}
#[utoipa::path(
    get,
    tag = "plugins",
    operation_id = "get_plugin_install_output",
    path = "/plugins/installs/{id}/output",
    params(
        ("id" = String, Path, description = "Install id"),
        ("after" = Option<u64>, Query, description = "`next` of the part before")
    ),
    responses(
        (status = 200, description = "What building it printed", body = APIResponse<OutputPart>),
        (status = 403, description = "Needs settings:plugins")
    )
)]
pub async fn get_plugin_install_output(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Query(query): Query<InstallOutputQuery>,
) -> Response {
    answer(service::install_output(&svc(&state), &user, &id, query.after).await)
}
