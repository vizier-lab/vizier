//! The public webhook address: outside
//! `require_auth`, authenticated by the trigger's own secret.
//!
//! An unknown trigger, an inactive one, a pull kind, a wrong secret and a bad signature all get the
//! same `404` (decided in `vizier_core::service::triggers::receive_hook`), and misses are rate
//! limited per address. The sender is answered at once; the
//! run happens later. Neither the address nor its secret is logged.

use std::net::SocketAddr;

use axum::{
    Extension,
    body::Bytes,
    extract::{ConnectInfo, Path, State, rejection::BytesRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
};
use vizier_core::{
    service::triggers::{self as service, HookRefusal},
    triggers::PushRequest,
};

use crate::{
    api::v1::{
        integrations::{fail, ok},
        shares::client_address,
    },
    state::HTTPState,
};

/// What axum reads before the kind looks at it. Larger than the kind's own cap, so the size is
/// refused only after the sender is authenticated, but bounded so nothing reads without end.
pub const READ_LIMIT: usize = 512 * 1024;

pub use service::Accepted;

#[utoipa::path(
    post,
    tag = "triggers",
    operation_id = "receive_trigger_hook",
    path = "/hooks/{trigger_id}",
    params(("trigger_id" = String, Path, description = "The trigger's address")),
    request_body(content = Vec<u8>, content_type = "application/octet-stream", description = "The event as the sender posts it: JSON, form-encoded or text, up to 256 KiB"),
    responses(
        (status = 202, description = "Recorded; the run happens later", body = crate::models::response::APIResponse<Accepted>),
        (status = 404, description = "Unknown, inactive, or not authenticated (one body)"),
        (status = 413, description = "The body is over 256 KiB"),
        (status = 415, description = "Not JSON, form-encoded or text"),
        (status = 429, description = "Too many misses from this address"),
        (status = 503, description = "Storage is unavailable")
    ),
    security(("bearer" = []))
)]
pub async fn receive(
    State(state): State<HTTPState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    Path(trigger_id): Path<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    handle(state, peer, trigger_id, None, headers, body).await
}

/// The same, with the secret in the address for senders that cannot set a header.
pub async fn receive_with_secret(
    State(state): State<HTTPState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    Path((trigger_id, secret)): Path<(String, String)>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    handle(state, peer, trigger_id, Some(secret), headers, body).await
}

async fn handle(
    state: HTTPState,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    trigger_id: String,
    path_secret: Option<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let miss = || {
        let client = client_address(
            peer.as_ref().map(|Extension(ConnectInfo(a))| a.ip()),
            &headers,
            &state.config.trusted_proxies,
        );
        // Shares and webhooks count misses in one bucket per address.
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
        fail(StatusCode::NOT_FOUND, "Not found", serde_json::json!({ "error": "not_found" }))
    };

    let (body, unread) = match body {
        Ok(body) => (body.to_vec(), false),
        Err(_) => (vec![], true),
    };
    let request = PushRequest {
        headers: headers
            .iter()
            .filter_map(|(name, value)| Some((name.as_str().to_ascii_lowercase(), value.to_str().ok()?.to_string())))
            .collect(),
        body,
        path_secret,
        received_at: vizier_core::time::now(),
    };
    match service::receive_hook(&state.deps, &trigger_id, request, unread).await {
        Ok(accepted) => ok(StatusCode::ACCEPTED, accepted),
        Err(HookRefusal::Miss) => miss(),
        Err(HookRefusal::TooLarge) => {
            fail(StatusCode::PAYLOAD_TOO_LARGE, "Too large", serde_json::json!({ "error": "too_large" }))
        }
        Err(HookRefusal::UnsupportedType) => fail(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Send JSON, form-encoded or text",
            serde_json::json!({ "error": "unsupported_type" }),
        ),
        Err(HookRefusal::Unavailable) => {
            fail(StatusCode::SERVICE_UNAVAILABLE, "Unavailable", serde_json::json!({ "error": "unavailable" }))
        }
    }
}
