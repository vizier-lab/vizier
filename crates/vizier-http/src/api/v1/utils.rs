//! Utility endpoints. `setup-state` is what the WebUI polls to show an agent's build
//! progress (model downloads included) as a single spinner and message.

use axum::{Extension, Router, extract::State, routing::get};
use reqwest::StatusCode;

use crate::{
    auth::Principal,
    models::response::{APIResponse, api_response},
    state::HTTPState,
};
use vizier_core::setup::SetupStates;

pub fn utils() -> Router<HTTPState> {
    Router::new()
        .route("/setup-state", get(setup_state))
        .route("/timezone", get(timezone))
        .route("/capabilities", get(capabilities))
}

/// What this host offers beyond the usual.
#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct Capabilities {
    /// Agent apps: the desktop app and its web access only.
    pub apps: bool,
}

#[utoipa::path(
    get,
    tag = "server",
    operation_id = "get_capabilities",
    path = "/utils/capabilities",
    responses(
        (status = 200, description = "What this host offers; the WebUI shows app surfaces only when `apps` is true", body = APIResponse<Capabilities>)
    )
)]
pub async fn capabilities(
    State(state): State<HTTPState>,
    Extension(_user): Extension<Principal>,
) -> (StatusCode, axum::Json<APIResponse<Capabilities>>) {
    api_response(
        StatusCode::OK,
        Capabilities {
            apps: state.deps.apps.is_some(),
        },
    )
}

#[utoipa::path(
    get,
    tag = "server",
    operation_id = "get_timezone",
    path = "/utils/timezone",
    responses(
        (status = 200, description = "The timezone this instance runs in. Every time it returns is in this zone", body = APIResponse<vizier_core::time::Zone>)
    )
)]
pub async fn timezone(
    Extension(_user): Extension<Principal>,
) -> (StatusCode, axum::Json<APIResponse<vizier_core::time::Zone>>) {
    api_response(StatusCode::OK, vizier_core::time::zone())
}

#[utoipa::path(
    get,
    tag = "server",
    operation_id = "get_setup_state",
    path = "/utils/setup-state",
    responses(
        (status = 200, description = "Every setup in progress, plus recently finished ones, of the agents the caller can view", body = APIResponse<SetupStates>)
    )
)]
pub async fn setup_state(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> (StatusCode, axum::Json<APIResponse<SetupStates>>) {
    match vizier_core::service::setup_state::states(&super::auth::services(&state), &user).await {
        Ok(states) => api_response(StatusCode::OK, states),
        Err(e) => super::auth::err(e),
    }
}
