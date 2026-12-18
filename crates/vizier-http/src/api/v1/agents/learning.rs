use axum::{
    Extension, Router,
    extract::{Path, Query, State},
    routing::get,
};
use chrono::{DateTime, Local};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    models::{
        self,
        response::{APIResponse, api_response, err_response},
    },
    state::HTTPState,
};
use vizier_core::service::{ServiceError, Services, learning};

pub use vizier_core::service::learning::{LearningItem, LearningPage};

pub fn learning() -> Router<HTTPState> {
    Router::new()
        .route("/", get(get_learning))
        .route("/{entry_id}", get(get_learning_entry))
}

fn services(state: &HTTPState) -> Services {
    Services::new(state.deps.clone())
}

fn fail<T: serde::Serialize + Clone>(e: ServiceError) -> models::response::Response<T> {
    err_response(
        StatusCode::from_u16(e.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        e.message().to_string(),
    )
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct LearningQuery {
    /// The `next` of the previous page: an RFC 3339 time; items older than it follow.
    #[serde(default, deserialize_with = "vizier_core::time::deserialize_query_time")]
    pub before: Option<DateTime<Local>>,
    /// 1–50; default 20.
    pub limit: Option<usize>,
}

#[utoipa::path(
    get,
    tag = "agent_learning",
    operation_id = "get_learning",
    path = "/agents/{agent_id}/learning",
    params(("agent_id" = String, Path, description = "Agent ID"), LearningQuery),
    responses(
        (status = 200, description = "What the agent learned from chats and its dreams, newest first", body = APIResponse<LearningPage>),
        (status = 403, description = "Access denied", body = APIResponse<String>),
        (status = 404, description = "Agent not found", body = APIResponse<String>)
    )
)]
pub async fn get_learning(
    Path(agent_id): Path<String>,
    Query(query): Query<LearningQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
) -> models::response::Response<LearningPage> {
    let services = services(&state);
    match learning::page(&services, &user, &agent_id, query.before, query.limit).await {
        Ok(page) => api_response(StatusCode::OK, page),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    tag = "agent_learning",
    operation_id = "get_learning_entry",
    path = "/agents/{agent_id}/learning/{entry_id}",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("entry_id" = String, Path, description = "Entry ID")
    ),
    responses(
        (status = 200, description = "What was learned from one chat", body = APIResponse<LearningItem>),
        (status = 403, description = "Access denied", body = APIResponse<String>),
        (status = 404, description = "Entry not found", body = APIResponse<String>)
    )
)]
pub async fn get_learning_entry(
    Path((agent_id, entry_id)): Path<(String, String)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<crate::auth::Principal>,
) -> models::response::Response<LearningItem> {
    match learning::entry(&services(&state), &user, &agent_id, &entry_id).await {
        Ok(item) => api_response(StatusCode::OK, item),
        Err(e) => fail(e),
    }
}
