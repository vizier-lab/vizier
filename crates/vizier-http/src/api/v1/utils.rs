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
}

/// What this host offers beyond the usual, and what its build was compiled with.
#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct Capabilities {
    /// The API version: `major` is the `N` of `/api/vN`, `minor` rises with every addition.
    /// A client built against `M.m` works with any server reporting `M.n` where `n >= m`.
    pub api_version: crate::ApiVersion,
    /// The capability names this build has, sorted: a Cargo flag with its first `-` made `/`
    /// (`channel/discord`, `addon/docker`, `role/worker`).
    pub features: Vec<String>,
    /// The server's version.
    pub version: String,
    /// `full` (every optional flag), `default` (the shipped default build) or `custom`.
    pub flavour: vizier_core::build::Flavour,
    /// The largest file `POST /files/upload` accepts, in bytes; null for no limit.
    pub max_upload_bytes: Option<u64>,
    /// Where Vizier's own speech models run: on the server, or in each person's desktop app.
    pub local_speech: vizier_core::config::LocalSpeech,
}

#[utoipa::path(
    get,
    tag = "server",
    operation_id = "get_capabilities",
    path = "/utils/capabilities",
    responses(
        (status = 200, description = "What this host offers and what its build was compiled with. Public: it holds nothing sensitive, and the sign-in page may read it. The WebUI hides what needs a capability absent from `features`", body = APIResponse<Capabilities>)
    )
)]
pub async fn capabilities(State(state): State<HTTPState>) -> (StatusCode, axum::Json<APIResponse<Capabilities>>) {
    let build = vizier_core::build::BuildCapabilities::current();
    api_response(
        StatusCode::OK,
        Capabilities {
            api_version: crate::API_VERSION,
            features: build.features,
            version: build.version,
            flavour: build.flavour,
            max_upload_bytes: vizier_core::service::files::max_bytes(&super::auth::services(&state)),
            local_speech: state.config.local_speech,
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
