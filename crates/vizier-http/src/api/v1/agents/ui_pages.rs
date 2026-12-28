//! Interactive pages of a WebUI topic.
//! Read-only: pages are made by the agent. The rules live in `vizier_core::service::ui_pages`.

use axum::{
    Extension, Router,
    extract::{Path, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::get,
};
use reqwest::StatusCode;

use crate::{
    auth::Principal,
    models::{
        self,
        response::{APIResponse, api_response, err_response},
    },
    state::HTTPState,
};
use vizier_core::{
    schema::TopicId,
    service::{
        ServiceError, Services,
        ui_pages::{self, UiFrameTicket, UiPageView},
    },
};

pub fn ui_page_routes() -> Router<HTTPState> {
    Router::new()
        .route("/{channel_id}/topic/{topic_id}/pages/{page_id}", get(get_ui_page))
        .route(
            "/{channel_id}/topic/{topic_id}/pages/{page_id}/versions/{version}",
            get(get_ui_page_version),
        )
        .route(
            "/{channel_id}/topic/{topic_id}/pages/{page_id}/versions/{version}/frame",
            get(get_ui_frame_ticket),
        )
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

#[utoipa::path(
    get,
    tag = "topics",
    operation_id = "get_ui_page",
    path = "/agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/pages/{page_id}",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("channel_id" = String, Path, description = "Channel ID"),
        ("topic_id" = String, Path, description = "Topic ID"),
        ("page_id" = String, Path, description = "Page ID, e.g. pg_3f9K…")
    ),
    responses(
        (status = 200, description = "The page, its versions oldest first and its saved state", body = APIResponse<UiPageView>),
        (status = 404, description = "Page not found", body = APIResponse<String>)
    )
)]
pub async fn get_ui_page(
    Path((agent_id, channel_id, topic_id, page_id)): Path<(String, String, TopicId, String)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<UiPageView> {
    match ui_pages::get_page(&services(&state), &user, &agent_id, &channel_id, &topic_id, &page_id).await {
        Ok(page) => api_response(StatusCode::OK, page),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    tag = "topics",
    operation_id = "get_ui_page_version",
    path = "/agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/pages/{page_id}/versions/{version}",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("channel_id" = String, Path, description = "Channel ID"),
        ("topic_id" = String, Path, description = "Topic ID"),
        ("page_id" = String, Path, description = "Page ID"),
        ("version" = u32, Path, description = "Version number, from 1")
    ),
    responses(
        (status = 200, description = "The version's HTML source as text/plain (it runs only in its frame); a version never changes, so it may be cached for good", body = String, content_type = "text/plain"),
        (status = 404, description = "Page or version not found", body = APIResponse<String>)
    )
)]
pub async fn get_ui_page_version(
    Path((agent_id, channel_id, topic_id, page_id, version)): Path<(String, String, TopicId, String, u32)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> Response {
    match ui_pages::get_version(&services(&state), &user, &agent_id, &channel_id, &topic_id, &page_id, version)
        .await
    {
        Ok(html) => (
            [
                (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
                (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
                // The agent's HTML as text, never as a document of the WebUI's origin: a page
                // runs only in its frame (`ui_frame`).
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (header::CONTENT_SECURITY_POLICY, crate::ui_frame::FRAME_CSP),
            ],
            html,
        )
            .into_response(),
        Err(e) => fail::<String>(e).into_response(),
    }
}

#[utoipa::path(
    get,
    tag = "topics",
    operation_id = "get_ui_page_frame_ticket",
    path = "/agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/pages/{page_id}/versions/{version}/frame",
    params(
        ("agent_id" = String, Path, description = "Agent ID"),
        ("channel_id" = String, Path, description = "Channel ID"),
        ("topic_id" = String, Path, description = "Topic ID"),
        ("page_id" = String, Path, description = "Page ID"),
        ("version" = u32, Path, description = "Version number, from 1")
    ),
    responses(
        (status = 200, description = "Where to load a frame of this version from: a ticket path that carries no credential and lasts ten minutes", body = APIResponse<UiFrameTicket>),
        (status = 404, description = "Page or version not found", body = APIResponse<String>)
    )
)]
pub async fn get_ui_frame_ticket(
    Path((agent_id, channel_id, topic_id, page_id, version)): Path<(String, String, TopicId, String, u32)>,
    State(state): State<HTTPState>,
    Extension(user): Extension<Principal>,
) -> models::response::Response<UiFrameTicket> {
    match ui_pages::frame_ticket(&services(&state), &user, &agent_id, &channel_id, &topic_id, &page_id, version).await {
        Ok(ticket) => api_response(StatusCode::OK, ticket),
        Err(e) => fail(e),
    }
}

/// A page frame: public, because the ticket is the
/// proof. The document is built here with the kit inlined and served with its own policy.
#[utoipa::path(
    get,
    tag = "topics",
    operation_id = "get_ui_frame",
    path = "/ui-frames/{ticket}",
    params(("ticket" = String, Path, description = "A ticket from the frame route")),
    responses(
        (status = 200, description = "The page's frame document (text/html), sandboxed by its Content-Security-Policy header", body = String, content_type = "text/html"),
        (status = 404, description = "Ticket forged, expired, or the version is gone", body = APIResponse<String>)
    )
)]
pub async fn ui_frame(
    Path(ticket): Path<String>,
    State(state): State<HTTPState>,
    headers: HeaderMap,
) -> Response {
    let frame = match ui_pages::frame(&services(&state), &ticket).await {
        Ok(frame) => frame,
        Err(e) => return fail::<String>(e).into_response(),
    };
    let policy = if frame.assets {
        crate::ui_frame::app_frame_csp(&frame_prefix(&headers, &ticket))
    } else {
        crate::ui_frame::FRAME_CSP.to_string()
    };
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            // `no-transform`: a proxy in front (Cloudflare's Web Analytics) may otherwise add a script
            // of its own, which the policy blocks and the page then reports as its problem.
            (header::CACHE_CONTROL, "no-store, no-transform".to_string()),
            (header::CONTENT_SECURITY_POLICY, policy),
            (header::REFERRER_POLICY, "no-referrer".to_string()),
        ],
        frame_document(&frame),
    )
        .into_response()
}

/// The page a frame ticket opens: the agent's HTML with the kit and the boot data.
pub fn frame_document(frame: &vizier_core::ui_pages::frame_source::Frame) -> String {
    let read = |path: &str| crate::webui::kit_text(path);
    let kit = crate::webui::kit_text("manifest.json")
        .and_then(|text| serde_json::from_str(&text).ok())
        .map(|manifest| crate::ui_frame::Kit { manifest, read: &read });
    crate::ui_frame::document(&frame.html, kit.as_ref(), &frame.boot)
}

/// The folder a frame's document is served from, as the frame sees it: what the desktop scheme
/// says it is (`X-Vizier-Frame-Base`), else this server's address of the ticket's folder. Plain
/// `http` also matches `https` in a policy, so a proxy in front changes nothing.
fn frame_prefix(headers: &HeaderMap, ticket: &str) -> String {
    let given = headers
        .get("x-vizier-frame-base")
        .and_then(|value| value.to_str().ok())
        .filter(|base| crate::ui_frame::valid_frame_prefix(base));
    if let Some(base) = given {
        return base.to_string();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("localhost");
    let built = format!("http://{host}/api/v1/ui-frames/{ticket}/");
    if crate::ui_frame::valid_frame_prefix(&built) {
        built
    } else {
        format!("http://localhost/api/v1/ui-frames/{ticket}/")
    }
}

/// A file of an app's frame, beside its document: public, because the ticket is the proof. The
/// frame's origin is opaque, so the file is offered to any origin; it is one file of one saved
/// version, reached only through its ticket.
#[utoipa::path(
    get,
    tag = "topics",
    operation_id = "get_ui_frame_asset",
    path = "/ui-frames/{ticket}/{path}",
    params(
        ("ticket" = String, Path, description = "A ticket from the app's frame-ticket route"),
        ("path" = String, Path, description = "The file's path in the app, e.g. src/main.js")
    ),
    responses(
        (status = 200, description = "The file, with its media type", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 206, description = "The requested byte range of the file", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 404, description = "Ticket forged or of another kind, the version is gone, or no such file", body = APIResponse<String>),
        (status = 416, description = "The range cannot be satisfied")
    )
)]
pub async fn ui_frame_asset(
    Path((ticket, path)): Path<(String, String)>,
    State(state): State<HTTPState>,
    headers: HeaderMap,
) -> Response {
    let asset = match ui_pages::frame_asset(&services(&state), &ticket, &path).await {
        Ok(asset) => asset,
        Err(e) => return fail::<String>(e).into_response(),
    };
    let range = headers.get(header::RANGE).and_then(|value| value.to_str().ok());
    let sent = [
        (header::CONTENT_TYPE, asset.media_type.clone()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".to_string()),
        (header::HeaderName::from_static("cross-origin-resource-policy"), "cross-origin".to_string()),
        // A ticket names one saved version, whose files never change.
        (header::CACHE_CONTROL, "private, max-age=31536000, immutable".to_string()),
        (header::REFERRER_POLICY, "no-referrer".to_string()),
    ];
    match crate::api::v1::range::blob_response(&asset.blob, range, &sent).await {
        Some(response) => response,
        None => fail::<String>(ServiceError::NotFound("file not found".into())).into_response(),
    }
}
