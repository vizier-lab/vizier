//! The conversation picker's list. The rules live in
//! `vizier_core::service::conversations`.

use axum::{
    Extension, Router,
    extract::{Path, Query, State},
    routing::{get, put},
};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    auth::Principal,
    models::{
        self,
        response::{APIResponse, api_response, err_response},
    },
    state::HTTPState,
};
use vizier_core::service::{Services, conversations};

pub use vizier_core::service::conversations::{
    ConversationCounts, ConversationItem, ConversationKind, ConversationPage, ConversationPlace,
};

pub fn conversations() -> Router<HTTPState> {
    Router::new().route("/", get(list)).route("/pin", put(pin))
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ConversationQuery {
    /// Matches titles and message text; with `channel` `discord` or `telegram`, channel and
    /// server names too.
    pub q: Option<String>,
    pub channel: Option<ConversationKind>,
    /// Only conversations in this server, as `places` names it. With `channel` `discord`.
    // Documented on the operation: the derive calls these path parameters, which are required,
    // and moving the older ones would break the locked API.
    #[param(ignore)]
    pub place: Option<String>,
    /// The `next` of the previous page.
    pub cursor: Option<String>,
    /// 1–100; default 25.
    pub limit: Option<usize>,
    /// Only the conversations the caller pinned.
    pub pinned: Option<bool>,
}

#[utoipa::path(
    get,
    tag = "agents",
    operation_id = "list_agent_conversations",
    path = "/agents/{agent_id}/conversations",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ConversationQuery,
        ("place" = Option<String>, Query, description = "Only conversations in this server, as `places` names it. With `channel` `discord`."),
    ),
    description = "The agent's conversations on the WebUI (the caller's own), Discord, Telegram and WhatsApp, newest first. `q` searches titles and message text, and for one platform its channel and server names.",
    responses(
        (status = 200, description = "One page of conversations", body = APIResponse<ConversationPage>),
        (status = 400, description = "A cursor that isn't one", body = APIResponse<String>),
        (status = 403, description = "The caller can't see this agent"),
        (status = 404, description = "No such agent")
    )
)]
pub async fn list(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(agent_id): Path<String>,
    Query(query): Query<ConversationQuery>,
) -> models::response::Response<ConversationPage> {
    let services = Services::new(state.deps.clone());
    match conversations::list_where(
        &services,
        &user,
        &agent_id,
        query.q.as_deref(),
        query.channel,
        query.place.as_deref(),
        query.cursor.as_deref(),
        query.limit,
        query.pinned.unwrap_or(false),
    )
    .await
    {
        Ok(page) => api_response(StatusCode::OK, page),
        Err(e) => err_response(
            StatusCode::from_u16(e.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            e.message().to_string(),
        ),
    }
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct PinRequest {
    /// The conversation's channel slug, as the list gives it.
    pub channel: String,
    /// The conversation's `latest_topic`, as the list gives it. Required for a WebUI or app
    /// conversation, which is one topic of its channel; ignored elsewhere.
    pub topic: Option<String>,
    /// `true` pins it to the top of the caller's list, `false` unpins it.
    pub pinned: bool,
}

#[utoipa::path(
    put,
    tag = "agents",
    operation_id = "pin_agent_conversation",
    path = "/agents/{agent_id}/conversations/pin",
    params(("agent_id" = String, Path, description = "Agent ID")),
    request_body = PinRequest,
    description = "Pins one of the agent's conversations to the top of the caller's list, or unpins it. A pin is the caller's own: nobody else sees it.",
    responses(
        (status = 204, description = "Pinned or unpinned"),
        (status = 400, description = "A WebUI or app conversation named without its topic"),
        (status = 403, description = "The caller can't see this agent"),
        (status = 404, description = "No such agent, or a conversation the caller can't list")
    )
)]
pub async fn pin(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(agent_id): Path<String>,
    axum::Json(body): axum::Json<PinRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let services = Services::new(state.deps.clone());
    match conversations::set_pin(&services, &user, &agent_id, &body.channel, body.topic.as_deref(), body.pinned).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => err_response::<String>(
            StatusCode::from_u16(e.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            e.message().to_string(),
        )
        .into_response(),
    }
}
