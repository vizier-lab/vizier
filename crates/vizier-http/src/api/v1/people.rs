//! People as others see them: names and faces, and the card with the agents two people share.
//! Who may know what is in `vizier_core::service::people`; these handlers translate.

use axum::{
    Extension,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use vizier_core::{
    auth::Principal,
    service::people::{self as service, Person, PersonCard},
};

use crate::{
    api::v1::{auth::services, integrations::ok},
    error::ApiError,
    models::response::APIResponse,
    state::HTTPState,
};

#[derive(Debug, serde::Deserialize)]
pub struct PeopleQuery {
    #[serde(default)]
    pub ids: String,
}

/// The ids of a comma-separated list.
pub fn ids(list: &str) -> Vec<String> {
    list.split(',').map(str::trim).filter(|id| !id.is_empty()).map(str::to_string).collect()
}

#[utoipa::path(
    get,
    tag = "people",
    operation_id = "list_people",
    path = "/people",
    params(("ids" = String, Query, description = "User ids, comma-separated, at most 100")),
    responses(
        (status = 200, description = "Those who exist, in no particular order", body = APIResponse<Vec<Person>>),
        (status = 400, description = "More than 100 ids")
    )
)]
pub async fn list(
    State(state): State<HTTPState>,
    Extension(_): Extension<Principal>,
    Query(query): Query<PeopleQuery>,
) -> Response {
    match service::by_ids(&services(&state), &ids(&query.ids)).await {
        Ok(people) => ok(StatusCode::OK, people),
        Err(e) => ApiError(e).into_response(),
    }
}

#[utoipa::path(
    get,
    tag = "people",
    operation_id = "get_person_card",
    path = "/people/{user_id}/card",
    params(("user_id" = String, Path, description = "The person")),
    responses(
        (status = 200, description = "The person, and the agents both they and the caller may use", body = APIResponse<PersonCard>),
        (status = 404, description = "No such person")
    )
)]
pub async fn card(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(user_id): Path<String>,
) -> Response {
    match service::card(&services(&state), &user, &user_id).await {
        Ok(card) => ok(StatusCode::OK, card),
        Err(e) => ApiError(e).into_response(),
    }
}
