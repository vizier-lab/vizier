//! What the whole install allows: which kinds of integration are on, the global MCP servers and
//! the record of changes. The rules and views are in `vizier_core::service::install_integrations`.

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    middleware,
    response::Response,
    routing::{get, post, put},
};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    api::v1::integrations::{DeleteQuery, failure, ok, svc},
    auth::{
        Principal,
        middleware::{PermissionState, require_auth, require_permission},
    },
    models::response::APIResponse,
    state::HTTPState,
};
use vizier_core::{
    integrations::install::{NewServer, ServerPatch},
    schema::policy::{ChosenRule, ConnectionPolicy, PolicyRule, PolicySubject, PolicySubjectKind},
    service::install_integrations as service,
};

pub use service::{GlobalServerDeleted, GlobalServerView, InstallEventPage, InstallKind, PolicyCheck, PolicyView};

pub fn install_integrations(state: HTTPState) -> Router<HTTPState> {
    let permission = PermissionState { permission: vizier_core::access::perm::SETTINGS_INTEGRATIONS.to_string() };
    Router::new()
        .route("/kinds", get(list_kinds))
        .route("/kinds/{kind}", put(set_kind))
        .route("/servers", get(list_servers).post(create_server))
        .route("/servers/{id}", put(update_server).delete(delete_server))
        .route("/policies/{subject_kind}/{subject}", get(get_policy).put(set_policy))
        .route("/policies/{subject_kind}/{subject}/check", post(check_policy))
        .route("/events", get(list_events))
        .route_layer(middleware::from_fn_with_state(permission, require_permission))
        .route_layer(middleware::from_fn_with_state(state, require_auth))
}

#[utoipa::path(
    get,
    tag = "install_integrations",
    operation_id = "list_install_kinds",
    path = "/install-integrations/kinds",
    responses(
        (status = 200, description = "Every kind of integration this build offers, whether agents may use it, and which do", body = APIResponse<Vec<InstallKind>>),
        (status = 403, description = "Needs settings:integrations")
    )
)]
pub async fn list_kinds(State(state): State<HTTPState>, Extension(user): Extension<Principal>) -> Response {
    match service::list_kinds(&svc(&state), &user).await {
        Ok(kinds) => ok(StatusCode::OK, kinds),
        Err(e) => failure(e, None),
    }
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SetInstallKind {
    pub on: bool,
}

#[utoipa::path(
    put,
    tag = "install_integrations",
    operation_id = "set_install_kind",
    path = "/install-integrations/kinds/{kind}",
    params(("kind" = String, Path, description = "Kind id; `mcp` is the switch for agents' own MCP servers")),
    request_body = SetInstallKind,
    responses(
        (status = 200, description = "Turned on or off for every agent, from its next turn. Each agent's setup is kept", body = APIResponse<InstallKind>),
        (status = 403, description = "Needs settings:integrations"),
        (status = 404, description = "No such kind")
    )
)]
pub async fn set_kind(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(kind): Path<String>,
    Json(body): Json<SetInstallKind>,
) -> Response {
    match service::set_kind(&svc(&state), &user, &kind, body.on).await {
        Ok(kind) => ok(StatusCode::OK, kind),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    get,
    tag = "install_integrations",
    operation_id = "list_global_servers",
    path = "/install-integrations/servers",
    responses(
        (status = 200, description = "The global MCP servers by name, secrets masked, with the agents connected to each", body = APIResponse<Vec<GlobalServerView>>),
        (status = 403, description = "Needs settings:integrations")
    )
)]
pub async fn list_servers(State(state): State<HTTPState>, Extension(user): Extension<Principal>) -> Response {
    match service::list_servers(&svc(&state), &user).await {
        Ok(servers) => ok(StatusCode::OK, servers),
        Err(e) => failure(e, None),
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateGlobalServer {
    /// Lowercase letters, digits, `-` and `_`. It names the server's tools.
    pub name: String,
    /// What it is for, at most 200 characters. Shown to everyone who can connect an agent.
    #[serde(default)]
    pub description: String,
    /// The settings of kind `mcp`.
    #[schema(value_type = Object)]
    pub settings: serde_json::Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl From<CreateGlobalServer> for NewServer {
    fn from(body: CreateGlobalServer) -> Self {
        Self { name: body.name, description: body.description, settings: body.settings, enabled: body.enabled }
    }
}

#[utoipa::path(
    post,
    tag = "install_integrations",
    operation_id = "create_global_server",
    path = "/install-integrations/servers",
    request_body = CreateGlobalServer,
    responses(
        (status = 201, description = "Added; no agent is connected to it yet", body = APIResponse<GlobalServerView>),
        (status = 403, description = "Needs settings:integrations"),
        (status = 409, description = "name_in_use"),
        (status = 422, description = "Settings an MCP server refuses")
    )
)]
pub async fn create_server(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(body): Json<CreateGlobalServer>,
) -> Response {
    match service::create_server(&svc(&state), &user, body.into()).await {
        Ok(server) => ok(StatusCode::CREATED, server),
        Err(e) => failure(e, None),
    }
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateGlobalServer {
    pub name: Option<String>,
    pub description: Option<String>,
    /// Whole settings. A secret left out or sent back masked is kept.
    #[schema(value_type = Option<Object>)]
    pub settings: Option<serde_json::Value>,
    pub enabled: Option<bool>,
}

impl From<UpdateGlobalServer> for ServerPatch {
    fn from(body: UpdateGlobalServer) -> Self {
        Self { name: body.name, description: body.description, settings: body.settings, enabled: body.enabled }
    }
}

#[utoipa::path(
    put,
    tag = "install_integrations",
    operation_id = "update_global_server",
    path = "/install-integrations/servers/{id}",
    params(("id" = String, Path, description = "Global server id")),
    request_body = UpdateGlobalServer,
    responses(
        (status = 200, description = "Saved; applies to every connected agent from its next turn", body = APIResponse<GlobalServerView>),
        (status = 403, description = "Needs settings:integrations"),
        (status = 404, description = "No such server"),
        (status = 409, description = "name_in_use, or name_in_use_on_agents when a connected agent has a server of its own by that name"),
        (status = 422, description = "Settings an MCP server refuses")
    )
)]
pub async fn update_server(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Json(body): Json<UpdateGlobalServer>,
) -> Response {
    match service::update_server(&svc(&state), &user, &id, body.into()).await {
        Ok(server) => ok(StatusCode::OK, server),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    delete,
    tag = "install_integrations",
    operation_id = "delete_global_server",
    path = "/install-integrations/servers/{id}",
    params(("id" = String, Path, description = "Global server id"), DeleteQuery),
    responses(
        (status = 200, description = "Deleted, and every agent disconnected from it", body = APIResponse<GlobalServerDeleted>),
        (status = 403, description = "Needs settings:integrations"),
        (status = 404, description = "No such server"),
        (status = 409, description = "Agents are connected to it; resend with ?confirm=true")
    )
)]
pub async fn delete_server(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(id): Path<String>,
    Query(query): Query<DeleteQuery>,
) -> Response {
    match service::delete_server(&svc(&state), &user, &id, query.confirm).await {
        Ok(deleted) => ok(StatusCode::OK, deleted),
        Err(e) => failure(e, None),
    }
}

/// A policy, whole: what is left out is decided by nobody.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct SetPolicy {
    #[serde(default)]
    pub all: PolicyRule,
    #[serde(default)]
    pub chosen: ChosenRule,
}

impl SetPolicy {
    pub fn about(self, kind: PolicySubjectKind, id: String) -> ConnectionPolicy {
        ConnectionPolicy { subject: PolicySubject { kind, id }, all: self.all, chosen: self.chosen }
    }
}

#[utoipa::path(
    get,
    tag = "install_integrations",
    operation_id = "get_connection_policy",
    path = "/install-integrations/policies/{subject_kind}/{subject}",
    params(
        ("subject_kind" = PolicySubjectKind, Path, description = "`addon` or `server`"),
        ("subject" = String, Path, description = "Addon kind id, or global server id")
    ),
    responses(
        (status = 200, description = "Which agents have it and which settings are decided for them", body = APIResponse<PolicyView>),
        (status = 403, description = "Needs settings:integrations"),
        (status = 404, description = "No such addon or server")
    )
)]
pub async fn get_policy(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path((kind, id)): Path<(PolicySubjectKind, String)>,
) -> Response {
    match service::get_policy(&svc(&state), &user, PolicySubject { kind, id }).await {
        Ok(policy) => ok(StatusCode::OK, policy),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    put,
    tag = "install_integrations",
    operation_id = "set_connection_policy",
    path = "/install-integrations/policies/{subject_kind}/{subject}",
    params(
        ("subject_kind" = PolicySubjectKind, Path, description = "`addon` or `server`"),
        ("subject" = String, Path, description = "Addon kind id, or global server id")
    ),
    request_body = SetPolicy,
    responses(
        (status = 200, description = "Saved; agents have it from their next turn. What they set up themselves is kept", body = APIResponse<PolicyView>),
        (status = 403, description = "Needs settings:integrations, and settings:secrets to share a secret"),
        (status = 404, description = "No such addon or server"),
        (status = 409, description = "needs_setting, turned_off, or name_in_use_on_agents"),
        (status = 422, description = "An unknown setting, a value the addon refuses, or a secret that isn't a reference to a global one")
    )
)]
pub async fn set_policy(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path((kind, id)): Path<(PolicySubjectKind, String)>,
    Json(body): Json<SetPolicy>,
) -> Response {
    match service::set_policy(&svc(&state), &user, body.about(kind, id)).await {
        Ok(policy) => ok(StatusCode::OK, policy),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    post,
    tag = "install_integrations",
    operation_id = "check_connection_policy",
    path = "/install-integrations/policies/{subject_kind}/{subject}/check",
    params(
        ("subject_kind" = PolicySubjectKind, Path, description = "`addon` or `server`"),
        ("subject" = String, Path, description = "Addon kind id, or global server id")
    ),
    request_body = SetPolicy,
    responses(
        (status = 200, description = "What saving it would do. Nothing is changed", body = APIResponse<PolicyCheck>),
        (status = 403, description = "Needs settings:integrations"),
        (status = 404, description = "No such addon or server")
    )
)]
pub async fn check_policy(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path((kind, id)): Path<(PolicySubjectKind, String)>,
    Json(body): Json<SetPolicy>,
) -> Response {
    match service::check_policy(&svc(&state), &user, body.about(kind, id)).await {
        Ok(check) => ok(StatusCode::OK, check),
        Err(e) => failure(e, None),
    }
}

#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct InstallEventsQuery {
    /// The previous page's `next`.
    pub before: Option<i64>,
    /// 1 to 200, 50 by default.
    pub limit: Option<usize>,
}

#[utoipa::path(
    get,
    tag = "install_integrations",
    operation_id = "list_install_integration_events",
    path = "/install-integrations/events",
    params(InstallEventsQuery),
    responses(
        (status = 200, description = "Who turned what on or off and changed which global server, newest first", body = APIResponse<InstallEventPage>),
        (status = 403, description = "Needs settings:integrations")
    )
)]
pub async fn list_events(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(query): Query<InstallEventsQuery>,
) -> Response {
    match service::list_events(&svc(&state), &user, query.before, query.limit).await {
        Ok(page) => ok(StatusCode::OK, page),
        Err(e) => failure(e, None),
    }
}
