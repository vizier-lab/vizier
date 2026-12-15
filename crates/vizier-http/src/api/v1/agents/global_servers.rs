//! The global MCP servers one agent uses. Nothing here carries a server's address or settings:
//! only those who set up global servers see them, in `install_integrations`.

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    response::Response,
    routing::{get, put},
};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    api::v1::integrations::{failure, integrations_required, ok, svc},
    auth::Principal,
    models::response::APIResponse,
    state::HTTPState,
};
use vizier_core::{integrations::service::AgentGlobalServer, service::integrations as service};

pub use service::AgentGlobalServers;

pub fn global_servers() -> Router<HTTPState> {
    Router::new().route("/", get(list)).route("/{server_id}", put(set))
}

#[utoipa::path(
    get,
    tag = "agent_integrations",
    operation_id = "list_agent_global_servers",
    path = "/agents/{agent_id}/global-servers",
    params(("agent_id" = String, Path, description = "Agent ID")),
    responses(
        (status = 200, description = "The global MCP servers the agent is connected to and, for someone who manages its integrations, those it could be", body = APIResponse<AgentGlobalServers>),
        (status = 404, description = "Agent not found or not visible")
    )
)]
pub async fn list(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(agent_id): Path<String>,
) -> Response {
    match service::list_global_servers(&svc(&state), &user, &agent_id).await {
        Ok(servers) => ok(StatusCode::OK, servers),
        Err(e) => failure(e, Some(integrations_required())),
    }
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct SetAgentGlobalServer {
    pub connected: bool,
}

#[utoipa::path(
    put,
    tag = "agent_integrations",
    operation_id = "set_agent_global_server",
    path = "/agents/{agent_id}/global-servers/{server_id}",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("server_id" = String, Path, description = "Global server id")
    ),
    request_body = SetAgentGlobalServer,
    responses(
        (status = 200, description = "Connected or disconnected, from the agent's next turn", body = APIResponse<AgentGlobalServer>),
        (status = 403, description = "The caller may not manage this agent's integrations"),
        (status = 404, description = "Agent or server not found"),
        (status = 409, description = "turned_off, or name_in_use_on_agent when the agent has a server of its own by that name")
    )
)]
pub async fn set(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path((agent_id, server_id)): Path<(String, String)>,
    Json(body): Json<SetAgentGlobalServer>,
) -> Response {
    match service::set_global_server(&svc(&state), &user, &agent_id, &server_id, body.connected).await {
        Ok(server) => ok(StatusCode::OK, server),
        Err(e) => failure(e, Some(integrations_required())),
    }
}
