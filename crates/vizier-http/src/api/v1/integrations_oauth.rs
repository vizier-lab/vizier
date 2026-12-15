//! OAuth routes: the authenticated `start` and the public `callback`.

use std::net::SocketAddr;

use axum::{
    Extension, Json,
    extract::{ConnectInfo, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use vizier_core::{
    integrations::access::Caller,
    service::{ServiceError, oauth as service},
};

use crate::{
    api::v1::{
        integrations::{fail, integrations_required, ok, plain, svc},
        shares::client_address,
    },
    auth::Principal,
    models::response::APIResponse,
    state::HTTPState,
};

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct OAuthStart {
    /// `server` (default) or `loopback`.
    #[serde(default)]
    pub redirect: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct OAuthStartResponse {
    pub authorize_url: String,
    pub expires_at: DateTime<Local>,
}

#[utoipa::path(
    post,
    path = "/agents/{agent_id}/integrations/{integration_id}/oauth/start",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("integration_id" = String, Path, description = "Integration ID")
    ),
    request_body = OAuthStart,
    responses(
        (status = 200, description = "The provider consent URL and when the sign-in link expires", body = APIResponse<OAuthStartResponse>),
        (status = 400, description = "oauth_not_declared, base_url_required, loopback_not_allowed or no_scopes"),
        (status = 403, description = "The caller may not edit this integration"),
        (status = 404, description = "Unknown agent or integration, or not attached")
    )
)]
pub async fn start(
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
    Path((agent_id, integration_id)): Path<(String, String)>,
    Json(body): Json<OAuthStart>,
) -> Response {
    let caller = Caller::from(&user);
    let base_url = state.config.base_url.as_deref();
    match service::start(
        &state.deps,
        caller,
        &agent_id,
        &integration_id,
        body.redirect.as_deref(),
        base_url,
    )
    .await
    {
        Ok(started) => ok(
            StatusCode::OK,
            OAuthStartResponse {
                authorize_url: started.authorize_url,
                expires_at: started.expires_at,
            },
        ),
        Err(e) => start_failure(e),
    }
}

fn start_failure(e: ServiceError) -> Response {
    let status = StatusCode::from_u16(e.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    match &e {
        ServiceError::Invalid { code: Some(code), message, .. } => {
            fail(status, message.clone(), serde_json::json!({ "error": code }))
        }
        ServiceError::Forbidden(message) => fail(
            status,
            message.clone(),
            serde_json::json!({ "error": "forbidden", "required": integrations_required() }),
        ),
        ServiceError::MissingPermission { permission, message } => fail(
            status,
            message.clone(),
            serde_json::json!({ "error": "forbidden", "required": [permission] }),
        ),
        other => plain(status, other.message().to_string()),
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct OAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

fn html_page(status: StatusCode, body: String) -> Response {
    let mut response = (
        status,
        [(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"))],
        body,
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[utoipa::path(
    get,
    path = "/integrations/oauth/callback",
    params(
        ("code" = Option<String>, Query, description = "Authorization code from the provider"),
        ("state" = Option<String>, Query, description = "The single-use state value"),
        ("error" = Option<String>, Query, description = "Provider refusal, if any")
    ),
    responses(
        (status = 200, description = "Connected; a fixed HTML page", content_type = "text/html"),
        (status = 400, description = "One fixed refusal page for every failure", content_type = "text/html"),
        (status = 429, description = "Too many misses from this address")
    )
)]
pub async fn callback(
    State(state): State<HTTPState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Query(query): Query<OAuthCallbackQuery>,
) -> Response {
    let client = client_address(
        peer.as_ref().map(|Extension(ConnectInfo(a))| a.ip()),
        &headers,
        &state.config.trusted_proxies,
    );
    if !state.share_misses.check(&client) {
        let wait = state.share_misses.retry_after(&client).map_or(60, |d| d.as_secs().max(1));
        let mut response = fail(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests; try again later",
            serde_json::json!({ "error": "rate_limited", "retry_after_secs": wait }),
        );
        if let Ok(value) = HeaderValue::from_str(&wait.to_string()) {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        return response;
    }
    let outcome = service::complete(
        &state.deps,
        query.state.as_deref(),
        query.code.as_deref(),
        query.error.as_deref(),
    )
    .await;
    match outcome {
        service::OAuthOutcome::Done { agent_id } => {
            html_page(StatusCode::OK, vizier_core::ui_pages::oauth::oauth_done(&agent_id))
        }
        service::OAuthOutcome::Retry => {
            html_page(StatusCode::BAD_REQUEST, vizier_core::ui_pages::oauth::oauth_retry())
        }
    }
}
