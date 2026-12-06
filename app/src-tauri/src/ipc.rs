//! The window's way into the engine, independent of Tauri: one API request, one asset GET and
//! the open topic streams (contracts/ipc-protocol.md §1–§3). The `shell` module wraps these in
//! commands and the `vizier-asset` scheme.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use axum::{body::Body, http::Request};
use serde::Serialize;
use serde_json::Value;
use tokio::task::JoinHandle;
use vizier_core::service::ServiceError;
use vizier_http::topic::TopicConnection;

use crate::engine::Engine;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl IpcError {
    pub fn not_ready() -> Self {
        Self { code: "engine_not_ready".into(), message: "the engine is not ready".into() }
    }
    fn other(message: impl Into<String>) -> Self {
        Self { code: "ipc".into(), message: message.into() }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ApiReply {
    pub status: u16,
    pub body: Value,
}

/// One request through the route table, as the desktop principal. `path` is relative to
/// `/api/v1` and may carry a query. A non-JSON success is `406` with a null body; a non-JSON error keeps its status and text.
pub async fn api(
    engine: &Engine,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> Result<ApiReply, IpcError> {
    let dispatcher = engine.dispatcher().await.ok_or_else(IpcError::not_ready)?;
    if !path.starts_with('/') {
        return Err(IpcError::other("x-path must start with '/'"));
    }
    let mut request = Request::builder()
        .method(method.to_uppercase().as_str())
        .uri(format!("/api/v1{path}"));
    if let Some(ct) = content_type {
        request = request.header("content-type", ct);
    }
    let request = request.body(Body::from(body)).map_err(|e| IpcError::other(e.to_string()))?;
    let response = dispatcher.dispatch(request).await;
    let status = response.status().as_u16();
    let is_json = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_none_or(|v| v.contains("json"));
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .map_err(|e| IpcError::other(e.to_string()))?;
    if bytes.is_empty() {
        return Ok(ApiReply { status, body: Value::Null });
    }
    if !is_json {
        // A refusal from an extractor (bad body, wrong type) is plain text: keep its status and
        // text so the person sees why, instead of an unrelated 406.
        if status >= 400 {
            let message = String::from_utf8_lossy(&bytes).trim().to_string();
            return Ok(ApiReply { status, body: serde_json::json!({ "status": status, "message": message, "data": null }) });
        }
        return Ok(ApiReply { status: 406, body: Value::Null });
    }
    let body = serde_json::from_slice(&bytes).map_err(|e| IpcError::other(e.to_string()))?;
    Ok(ApiReply { status, body })
}

/// The response headers an asset reply forwards. A page frame
/// is sandboxed by its `content-security-policy`, so
/// that header must reach the webview with the document.
pub const ASSET_HEADERS: [&str; 8] = [
    "content-type",
    "content-length",
    "content-range",
    "accept-ranges",
    "content-disposition",
    "content-security-policy",
    "cache-control",
    "referrer-policy",
];

#[derive(Debug, Clone)]
pub struct AssetReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A binary GET. `path_and_query` is the full `/api/v1/...` path of the scheme URL.
pub async fn asset(
    engine: &Engine,
    method: &str,
    path_and_query: &str,
    range: Option<&str>,
) -> Result<AssetReply, IpcError> {
    if !method.eq_ignore_ascii_case("GET") {
        return Ok(AssetReply { status: 405, headers: vec![("allow".into(), "GET".into())], body: vec![] });
    }
    if !path_and_query.starts_with("/api/v1/") {
        return Ok(AssetReply { status: 404, headers: vec![], body: vec![] });
    }
    forward(engine, path_and_query, range, &[], &ASSET_HEADERS).await
}

/// What an app frame's response carries back from the engine: [`ASSET_HEADERS`] without the
/// download name, plus what lets an opaque-origin frame use its files.
pub const APP_FRAME_HEADERS: [&str; 10] = [
    "content-type",
    "content-length",
    "content-range",
    "accept-ranges",
    "content-security-policy",
    "cache-control",
    "referrer-policy",
    "x-content-type-options",
    "access-control-allow-origin",
    "cross-origin-resource-policy",
];

/// The ticket of a `vizier-app` path, `/{ticket}/` or `/{ticket}/{file}`; `None` for any other
/// shape, which is never dispatched.
pub fn app_frame_ticket(path: &str) -> Option<&str> {
    let rest = path.strip_prefix('/')?;
    let (ticket, _file) = rest.split_once('/')?;
    let plain = ticket
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    (!ticket.is_empty() && plain).then_some(ticket)
}

/// The origin the webview gives a `vizier-app` document, which the frame's policy must name.
/// WebView2 and Android serve custom schemes as `http://{scheme}.localhost` and hand the
/// handler the URI rewritten back to `vizier-app://localhost`, so the request URI cannot tell.
pub const APP_FRAME_ORIGIN: &str = if cfg!(any(windows, target_os = "android")) {
    "http://vizier-app.localhost"
} else {
    "vizier-app://localhost"
};

/// A GET of the `vizier-app` scheme: an app frame's document or one of its files, served from
/// `/api/v1/ui-frames/` and nothing else, with a policy naming its folder under
/// [`APP_FRAME_ORIGIN`].
pub async fn app_frame(
    engine: &Engine,
    method: &str,
    path: &str,
    range: Option<&str>,
) -> Result<AssetReply, IpcError> {
    if !method.eq_ignore_ascii_case("GET") {
        return Ok(AssetReply { status: 405, headers: vec![("allow".into(), "GET".into())], body: vec![] });
    }
    let Some(ticket) = app_frame_ticket(path) else {
        return Ok(AssetReply { status: 404, headers: vec![], body: vec![] });
    };
    let base = format!("{APP_FRAME_ORIGIN}/{ticket}/");
    let uri = format!("/api/v1/ui-frames{path}");
    forward(engine, &uri, range, &[("x-vizier-frame-base", &base)], &APP_FRAME_HEADERS).await
}

/// Dispatch a GET of `uri` to the engine and keep the response's `keep` headers.
async fn forward(
    engine: &Engine,
    uri: &str,
    range: Option<&str>,
    extra: &[(&str, &str)],
    keep: &[&str],
) -> Result<AssetReply, IpcError> {
    let dispatcher = engine.dispatcher().await.ok_or_else(IpcError::not_ready)?;
    let mut request = Request::builder().method("GET").uri(uri);
    if let Some(range) = range {
        request = request.header("range", range);
    }
    for (name, value) in extra {
        request = request.header(*name, *value);
    }
    let response = dispatcher
        .dispatch(request.body(Body::empty()).map_err(|e| IpcError::other(e.to_string()))?)
        .await;
    let status = response.status().as_u16();
    let headers = keep
        .iter()
        .filter_map(|name| {
            response
                .headers()
                .get(*name)
                .and_then(|v| v.to_str().ok())
                .map(|v| (name.to_string(), v.to_string()))
        })
        .collect();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .map_err(|e| IpcError::other(e.to_string()))?
        .to_vec();
    Ok(AssetReply { status, headers, body })
}

struct OpenTopic {
    connection: Arc<TopicConnection>,
    tasks: Vec<JoinHandle<()>>,
}

/// The conversation streams a window has open, by id.
#[derive(Default)]
pub struct Topics {
    next: AtomicU64,
    open: Mutex<HashMap<u64, OpenTopic>>,
}

/// Why a topic did not open: the status the WebSocket upgrade would have answered.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TopicRefused {
    pub status: u16,
}

impl Topics {
    /// Opens a stream; every frame the engine pushes goes to `sink`, in order.
    pub async fn open(
        &self,
        engine: &Engine,
        agent_id: &str,
        channel_id: &str,
        topic_id: &str,
        sink: impl Fn(Value) + Send + 'static,
    ) -> Result<u64, TopicRefused> {
        let dispatcher = engine.dispatcher().await.ok_or(TopicRefused { status: 503 })?;
        let (out_tx, out_rx) = flume::unbounded::<Value>();
        let mut connection = dispatcher
            .open_topic(agent_id, channel_id, topic_id, out_tx)
            .await
            .map_err(|e: ServiceError| TopicRefused { status: e.status() })?;
        let mut tasks = vec![];
        if let Some(outbound) = connection.outbound() {
            tasks.push(tokio::spawn(outbound.run()));
        }
        tasks.push(tokio::spawn(async move {
            while let Ok(frame) = out_rx.recv_async().await {
                sink(frame);
            }
        }));
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.open
            .lock()
            .unwrap()
            .insert(id, OpenTopic { connection: Arc::new(connection), tasks });
        Ok(id)
    }

    /// Hands a client frame to the stream; an unknown id is ignored.
    pub async fn send(&self, id: u64, frame: Value) {
        let connection = self.open.lock().unwrap().get(&id).map(|t| t.connection.clone());
        if let Some(connection) = connection {
            connection.handle_inbound(frame).await;
        }
    }

    pub fn close(&self, id: u64) {
        if let Some(topic) = self.open.lock().unwrap().remove(&id) {
            topic.connection.close();
            topic.tasks.iter().for_each(|t| t.abort());
        }
    }

    /// Every stream, e.g. when the window is destroyed or the engine restarts.
    pub fn close_all(&self) {
        let ids: Vec<u64> = self.open.lock().unwrap().keys().copied().collect();
        ids.into_iter().for_each(|id| self.close(id));
    }

    pub fn len(&self) -> usize {
        self.open.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The inbox streams a window has open, by id. The same
/// frames as `GET /api/v1/inbox/stream`, without a socket: the app opens no port.
#[derive(Default)]
pub struct Inboxes {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Vec<JoinHandle<()>>>>,
}

impl Inboxes {
    /// Opens the stream; the `hello` and then every frame go to `sink`, in order. Refused with
    /// `503` while the engine is starting, like a topic.
    pub async fn open(
        &self,
        engine: &Engine,
        sink: impl Fn(Value) + Send + 'static,
    ) -> Result<u64, TopicRefused> {
        let dispatcher = engine.dispatcher().await.ok_or(TopicRefused { status: 503 })?;
        let (out_tx, out_rx) = flume::unbounded::<Value>();
        let connection = dispatcher
            .open_inbox(out_tx)
            .await
            .map_err(|e: ServiceError| TopicRefused { status: e.status() })?;
        let tasks = vec![
            tokio::spawn(connection.run()),
            tokio::spawn(async move {
                while let Ok(frame) = out_rx.recv_async().await {
                    sink(frame);
                }
            }),
        ];
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.open.lock().unwrap().insert(id, tasks);
        Ok(id)
    }

    pub fn close(&self, id: u64) {
        if let Some(tasks) = self.open.lock().unwrap().remove(&id) {
            tasks.iter().for_each(|t| t.abort());
        }
    }

    /// Every stream, e.g. when the window is destroyed or the engine restarts.
    pub fn close_all(&self) {
        let ids: Vec<u64> = self.open.lock().unwrap().keys().copied().collect();
        ids.into_iter().for_each(|id| self.close(id));
    }

    pub fn len(&self) -> usize {
        self.open.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::{APP_FRAME_ORIGIN, app_frame_ticket};

    #[test]
    fn only_a_ticket_folder_is_an_app_frame_path() {
        assert_eq!(app_frame_ticket("/ap_1.2.99.sig-_x/"), Some("ap_1.2.99.sig-_x"));
        assert_eq!(app_frame_ticket("/ap_1.2.99.sig/src/main.js"), Some("ap_1.2.99.sig"));
        for bad in ["", "/", "/ticket", "//x", "/a b/x", "/api%2fv1/x", "ticket/x"] {
            assert_eq!(app_frame_ticket(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_policy_names_the_origin_the_webview_loads_the_frame_from() {
        #[cfg(windows)]
        assert_eq!(APP_FRAME_ORIGIN, "http://vizier-app.localhost");
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        assert_eq!(APP_FRAME_ORIGIN, "vizier-app://localhost");
    }
}
