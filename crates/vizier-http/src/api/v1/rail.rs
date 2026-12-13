//! The signed-in person's rail arrangement. Validation and storage are in
//! `vizier_core::service::rail`; these handlers translate.

use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use vizier_core::{
    auth::Principal,
    service::rail::{self as service, RailResponse, RailUpdate},
};

use crate::{
    api::v1::{auth::services, integrations::ok},
    error::ApiError,
    models::response::APIResponse,
    state::HTTPState,
};

#[utoipa::path(
    get,
    tag = "auth",
    operation_id = "get_rail",
    path = "/auth/users/me/rail",
    responses((status = 200, description = "The saved arrangement of the rail, or null if never saved", body = APIResponse<RailResponse>))
)]
pub async fn get(State(state): State<HTTPState>, Extension(user): Extension<Principal>) -> Response {
    match service::get(&services(&state), &user).await {
        Ok(rail) => ok(StatusCode::OK, rail),
        Err(e) => ApiError(e).into_response(),
    }
}

#[utoipa::path(
    put,
    tag = "auth",
    operation_id = "update_rail",
    path = "/auth/users/me/rail",
    request_body = RailUpdate,
    responses(
        (status = 200, description = "The arrangement as now stored", body = APIResponse<RailResponse>),
        (status = 422, description = "`rail_invalid` or `rail_empty_update`")
    )
)]
pub async fn put(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Json(update): Json<RailUpdate>,
) -> Response {
    match service::update(&services(&state), &user, update).await {
        Ok(rail) => ok(StatusCode::OK, rail),
        Err(e) => ApiError(e).into_response(),
    }
}
