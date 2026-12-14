//! What agents did to other agents on people's behalf.

use axum::{
    Extension,
    extract::{Query, State},
    http::StatusCode,
    response::Response,
};
use serde::Deserialize;
use vizier_core::{
    auth::Principal,
    service::agent_changes::{self as service, AgentChangePage},
};

use crate::{
    api::v1::{auth::services, integrations::ok},
    error::ApiError,
    models::response::APIResponse,
    state::HTTPState,
};

#[derive(Debug, Default, Deserialize)]
pub struct AgentChangesQuery {
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[utoipa::path(
    get,
    tag = "agents",
    operation_id = "list_agent_changes",
    path = "/agent-changes",
    params(
        ("agent" = Option<String>, Query, description = "Only changes to this agent"),
        ("before" = Option<String>, Query, description = "The previous page's `next`"),
        ("limit" = Option<usize>, Query, description = "1 to 100, 50 by default"),
    ),
    responses((status = 200, description = "Changes agents made to the caller's agents, or that the caller asked for, newest first", body = APIResponse<AgentChangePage>))
)]
pub async fn list(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(query): Query<AgentChangesQuery>,
) -> Result<Response, ApiError> {
    let page =
        service::list(&services(&state), &user, query.agent.as_deref(), query.before.as_deref(), query.limit).await?;
    Ok(ok(StatusCode::OK, page))
}
