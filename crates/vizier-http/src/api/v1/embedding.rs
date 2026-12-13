use axum::{Json, Router, extract::State, routing::get};
use reqwest::StatusCode;

use crate::{models::{self, response::api_response}, state::HTTPState};

pub use vizier_core::service::embedding::LocalEmbeddingModel;

pub fn embedding() -> Router<HTTPState> {
    Router::new().route("/local", get(list_local_embedding_models))
}

#[utoipa::path(
    get,
    tag = "catalogue",
    operation_id = "list_local_embedding_models",
    path = "/embedding-models/local",
    responses(
        (status = 200, description = "List of local embedding models", body = models::response::APIResponse<Vec<LocalEmbeddingModel>>)
    )
)]
pub async fn list_local_embedding_models(
    State(_state): State<HTTPState>,
) -> models::response::Response<Vec<LocalEmbeddingModel>> {
    api_response(StatusCode::OK, vizier_core::service::embedding::list_local_models())
}
