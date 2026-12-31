//! Model collections (`settings:providers`): stored sets of models chosen like a provider.

use axum::{
    Extension, Router,
    extract::{Path, Query, State},
    routing::get,
};
use reqwest::StatusCode;
use serde::Deserialize;

use crate::{
    auth::Principal,
    models::{
        self,
        response::{APIResponse, api_response},
    },
    state::HTTPState,
};
use vizier_core::service::collections as service;

pub use service::{CollectionBody, CollectionDetailResponse, CollectionResponse};

pub fn collections() -> Router<HTTPState> {
    Router::new()
        .route("/", get(list).post(create))
        .route(
            "/{id}",
            get(get_collection).put(update).delete(remove),
        )
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ConfirmQuery {
    /// Go on even though agents use the collection or the model being removed.
    #[serde(default)]
    pub confirm: bool,
}

fn fail<T: serde::Serialize + Clone>(e: vizier_core::service::ServiceError) -> models::response::Response<T> {
    crate::api::v1::auth::err(e)
}

fn fail_data(e: vizier_core::service::ServiceError) -> models::response::Response<serde_json::Value> {
    if let vizier_core::service::ServiceError::Conflict {
        message,
        data: Some(data),
        ..
    } = &e
    {
        return (
            StatusCode::CONFLICT,
            axum::Json(APIResponse {
                status: StatusCode::CONFLICT.as_u16(),
                message: Some(message.clone()),
                data: Some(data.clone()),
            }),
        );
    }
    crate::api::v1::auth::err(e)
}

#[utoipa::path(
    get,
    tag = "collections",
    operation_id = "list_collections",
    path = "/collections",
    responses((status = 200, description = "Every collection, with how many agents use it", body = APIResponse<Vec<CollectionResponse>>))
)]
pub(crate) async fn list(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<Vec<CollectionResponse>> {
    match service::list(&state.deps, &user).await {
        Ok(out) => api_response(StatusCode::OK, out),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    tag = "collections",
    operation_id = "create_collection",
    path = "/collections",
    request_body = CollectionBody,
    responses(
        (status = 201, description = "Created", body = APIResponse<CollectionDetailResponse>),
        (status = 400, description = "A value that breaks a rule; the message names the field", body = APIResponse<String>)
    )
)]
pub(crate) async fn create(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    axum::Json(body): axum::Json<CollectionBody>,
) -> models::response::Response<CollectionDetailResponse> {
    match service::create(&state.deps, &user, body).await {
        Ok(collection) => api_response(StatusCode::CREATED, collection),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    tag = "collections",
    operation_id = "get_collection",
    path = "/collections/{id}",
    params(("id" = String, Path, description = "Collection id")),
    responses(
        (status = 200, description = "The collection, with who uses it", body = APIResponse<CollectionDetailResponse>),
        (status = 404, description = "Collection not found", body = APIResponse<String>)
    )
)]
pub(crate) async fn get_collection(
    Path(id): Path<String>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<CollectionDetailResponse> {
    match service::get(&state.deps, &user, &id).await {
        Ok(collection) => api_response(StatusCode::OK, collection),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    put,
    tag = "collections",
    operation_id = "update_collection",
    path = "/collections/{id}",
    params(("id" = String, Path, description = "Collection id"), ConfirmQuery),
    request_body = CollectionBody,
    responses(
        (status = 200, description = "Updated", body = APIResponse<CollectionDetailResponse>),
        (status = 400, description = "A value that breaks a rule", body = APIResponse<String>),
        (status = 404, description = "Collection not found", body = APIResponse<String>),
        (status = 409, description = "Agents use a model being removed; `data` lists them", body = APIResponse<serde_json::Value>)
    )
)]
pub(crate) async fn update(
    Path(id): Path<String>,
    Query(query): Query<ConfirmQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    axum::Json(body): axum::Json<CollectionBody>,
) -> models::response::Response<CollectionDetailResponse> {
    match service::update(&state.deps, &user, &id, body, query.confirm).await {
        Ok(collection) => api_response(StatusCode::OK, collection),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    delete,
    tag = "collections",
    operation_id = "delete_collection",
    path = "/collections/{id}",
    params(("id" = String, Path, description = "Collection id"), ConfirmQuery),
    responses(
        (status = 204, description = "Deleted", body = APIResponse<String>),
        (status = 404, description = "Collection not found", body = APIResponse<String>),
        (status = 409, description = "Agents use the collection; `data` lists them", body = APIResponse<serde_json::Value>)
    )
)]
pub(crate) async fn remove(
    Path(id): Path<String>,
    Query(query): Query<ConfirmQuery>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<serde_json::Value> {
    match service::remove(&state.deps, &user, &id, query.confirm).await {
        Ok(()) => {
            api_response(StatusCode::NO_CONTENT, serde_json::Value::String(String::new()))
        }
        Err(e) => fail_data(e),
    }
}
