//! The secrets global MCP servers refer to: list, create or replace, delete, and their change log.
//! The rules and views are in `vizier_core::service::global_secrets`; no response carries a value.

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    middleware,
    response::Response,
    routing::{get, put},
};
use reqwest::StatusCode;

use vizier_core::service::global_secrets as service;

use crate::{
    api::v1::{
        agents::secrets::{
            EventsQuery, SecretDeleted, SecretEventList, SecretList, SecretWriteResponse, SetSecretRequest, listed,
        },
        integrations::{failure, ok, svc},
    },
    auth::{
        Principal,
        middleware::{PermissionState, require_auth, require_permission},
    },
    models::{page::ListQuery, response::APIResponse},
    state::HTTPState,
};

/// Both paths, since the change log has one beside the secrets: any name is free for a secret.
pub fn global_secrets(state: HTTPState) -> Router<HTTPState> {
    let permission = PermissionState { permission: vizier_core::access::perm::SETTINGS_SECRETS.to_string() };
    Router::new()
        .route("/global-secrets", get(list))
        .route("/global-secrets/{name}", put(set).delete(remove))
        .route("/global-secret-events", get(events))
        .route_layer(middleware::from_fn_with_state(permission, require_permission))
        .route_layer(middleware::from_fn_with_state(state, require_auth))
}

#[utoipa::path(
    get,
    tag = "global_secrets",
    operation_id = "list_global_secrets",
    path = "/global-secrets",
    params(ListQuery),
    responses(
        (status = 200, description = "Names, masks, last change and the servers that use each, sorted by name. With `limit`, one page with `total` and `counts`. No values", body = APIResponse<SecretList>),
        (status = 403, description = "Needs settings:secrets")
    )
)]
pub async fn list(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(paging): Query<ListQuery>,
) -> Response {
    match service::list(&svc(&state), &user).await {
        Ok(items) => listed(items, &paging),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    get,
    tag = "global_secrets",
    operation_id = "list_global_secret_events",
    path = "/global-secret-events",
    params(("limit" = Option<usize>, Query, description = "How many changes, newest first. Default 20, max 100")),
    responses(
        (status = 200, description = "The change log. No value, mask or hash", body = APIResponse<SecretEventList>),
        (status = 403, description = "Needs settings:secrets")
    )
)]
pub async fn events(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Query(query): Query<EventsQuery>,
) -> Response {
    match service::events(&svc(&state), &user, query.limit).await {
        Ok(items) => ok(StatusCode::OK, SecretEventList { items }),
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    put,
    tag = "global_secrets",
    operation_id = "set_global_secret",
    path = "/global-secrets/{name}",
    params(("name" = String, Path, description = "Secret name")),
    request_body = SetSecretRequest,
    responses(
        (status = 201, description = "Created", body = APIResponse<SecretWriteResponse>),
        (status = 200, description = "Replaced; created_at is preserved. Agents use the new value from their next turn", body = APIResponse<SecretWriteResponse>),
        (status = 403, description = "Needs settings:secrets"),
        (status = 422, description = "The name or value fails validation")
    )
)]
pub async fn set(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(name): Path<String>,
    Json(req): Json<SetSecretRequest>,
) -> Response {
    match service::set(&svc(&state), &user, &name, &req.value).await {
        Ok(write) => {
            let code = if write.status == "created" { StatusCode::CREATED } else { StatusCode::OK };
            ok(code, write)
        }
        Err(e) => failure(e, None),
    }
}

#[utoipa::path(
    delete,
    tag = "global_secrets",
    operation_id = "delete_global_secret",
    path = "/global-secrets/{name}",
    params(("name" = String, Path, description = "Secret name")),
    responses(
        (status = 200, description = "Deleted. A server that refers to it stops working until there is one of that name again", body = APIResponse<SecretDeleted>),
        (status = 403, description = "Needs settings:secrets"),
        (status = 404, description = "No secret with that name")
    )
)]
pub async fn remove(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path(name): Path<String>,
) -> Response {
    match service::delete(&svc(&state), &user, &name).await {
        Ok(deleted) => ok(StatusCode::OK, deleted),
        Err(e) => failure(e, None),
    }
}
