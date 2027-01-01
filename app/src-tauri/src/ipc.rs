//! The window's way into the engine, independent of Tauri: one API request, one asset GET and
//! the open topic streams (contracts/ipc-protocol.md §1–§3), answered by the active account's
//! [`Backend`]. The `shell` module wraps these in commands and the `vizier-asset` scheme.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use serde::Serialize;
use serde_json::Value;

use crate::backend::{Backend, Stream};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl IpcError {
    pub fn not_ready() -> Self {
        Self { code: "engine_not_ready".into(), message: "the engine is not ready".into() }
    }
    pub fn other(message: impl Into<String>) -> Self {
        Self { code: "ipc".into(), message: message.into() }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ApiReply {
    pub status: u16,
    pub body: Value,
}

/// One request through the route table, as the active account's person. `path` is relative to
/// `/api/v1` and may carry a query. A non-JSON success is `406` with a null body; a non-JSON error keeps its status and text.
pub async fn api(
    backend: &dyn Backend,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> Result<ApiReply, IpcError> {
    if !path.starts_with('/') {
        return Err(IpcError::other("x-path must start with '/'"));
    }
    backend.api(method, path, content_type, body).await
}

/// The reply the window gets for a response of `status`, `content_type` and `bytes`, whichever
/// backend answered.
pub fn api_reply(status: u16, content_type: Option<&str>, bytes: &[u8]) -> Result<ApiReply, IpcError> {
    if bytes.is_empty() {
        return Ok(ApiReply { status, body: Value::Null });
    }
    if !content_type.is_none_or(|v| v.contains("json")) {
        // A refusal from an extractor (bad body, wrong type) is plain text: keep its status and
        // text so the person sees why, instead of an unrelated 406.
        if status >= 400 {
            let message = String::from_utf8_lossy(bytes).trim().to_string();
            return Ok(ApiReply { status, body: serde_json::json!({ "status": status, "message": message, "data": null }) });
        }
        return Ok(ApiReply { status: 406, body: Value::Null });
    }
    let body = serde_json::from_slice(bytes).map_err(|e| IpcError::other(e.to_string()))?;
    Ok(ApiReply { status, body })
}

/// The `keep` headers a response has, read through `get`.
pub fn kept_headers(keep: &[&str], get: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    keep.iter().filter_map(|name| get(name).map(|v| (name.to_string(), v))).collect()
}

/// The response headers an asset reply forwards. A page frame
/// is sandboxed by its `content-security-policy`, so
/// that header must reach the webview with the document.
pub const ASSET_HEADERS: [&str; 11] = [
    "content-type",
    "content-length",
    "content-range",
    "accept-ranges",
    "content-disposition",
    "content-security-policy",
    "cache-control",
    "referrer-policy",
    "x-content-type-options",
    "etag",
    "vary",
];

/// The most of a file one open-ended range is answered with: a webview takes a reply whole, so a
/// film would otherwise be read into memory from wherever the person seeks to.
const RANGE_PIECE: u64 = 8 * 1024 * 1024;

/// `bytes=N-`, as a player asks, narrowed to one piece; the player asks for the next itself.
/// Any other range is left as it is.
fn narrowed(range: &str) -> Option<String> {
    let start: u64 = range.trim().strip_prefix("bytes=")?.strip_suffix('-')?.parse().ok()?;
    Some(format!("bytes={start}-{}", start.checked_add(RANGE_PIECE - 1)?))
}

#[derive(Debug, Clone)]
pub struct AssetReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A binary GET. `path_and_query` is the full `/api/v1/...` path of the scheme URL.
pub async fn asset(
    backend: &dyn Backend,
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
    let piece = range.and_then(narrowed);
    backend.get(path_and_query, piece.as_deref().or(range), &[], &ASSET_HEADERS).await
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

/// The ticket of a `vizier-app` or `vizier-project` path, `/{ticket}/` or `/{ticket}/{file}`; `None` for any other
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
/// Chromium serves custom schemes as `http://{scheme}.localhost` on every platform.
pub const APP_FRAME_ORIGIN: &str = "http://vizier-app.localhost";

/// The same for `vizier-project`, which shows an HTML file of a project.
pub const PROJECT_FRAME_ORIGIN: &str = "http://vizier-project.localhost";

/// An HTML file of a project opened in an agent's browser, where it is a page like any other.
pub const PROJECT_PAGE_ORIGIN: &str = "http://vizier-page.localhost";

pub fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        if byte == b'%' {
            let hex = std::str::from_utf8(after.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &after[2..];
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

/// The conversation streams a window has open, by id.
#[derive(Default)]
pub struct Topics {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Arc<dyn Stream>>>,
}

/// Why a topic did not open: the status the WebSocket upgrade would have answered.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TopicRefused {
    pub status: u16,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Topics {
    /// Opens a stream; every frame the backend pushes goes to `sink`, in order.
    pub async fn open(
        &self,
        backend: &dyn Backend,
        agent_id: &str,
        channel_id: &str,
        topic_id: &str,
        sink: impl Fn(Value) + Send + Sync + 'static,
    ) -> Result<u64, TopicRefused> {
        let stream = backend.open_topic(agent_id, channel_id, topic_id, Box::new(sink)).await?;
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        lock(&self.open).insert(id, stream);
        Ok(id)
    }

    /// Hands a client frame to the stream; an unknown id is ignored.
    pub async fn send(&self, id: u64, frame: Value) {
        let stream = lock(&self.open).get(&id).cloned();
        if let Some(stream) = stream {
            stream.send(frame).await;
        }
    }

    pub fn close(&self, id: u64) {
        if let Some(stream) = lock(&self.open).remove(&id) {
            stream.close();
        }
    }

    /// Every stream, e.g. when the window is destroyed, the engine restarts or the account changes.
    pub fn close_all(&self) {
        let ids: Vec<u64> = lock(&self.open).keys().copied().collect();
        ids.into_iter().for_each(|id| self.close(id));
    }

    pub fn len(&self) -> usize {
        lock(&self.open).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The inbox streams a window has open, by id. The same
/// frames as `GET /api/v1/inbox/stream`; on this computer without a socket, so the app opens no port.
#[derive(Default)]
pub struct Inboxes {
    next: AtomicU64,
    open: Mutex<HashMap<u64, Arc<dyn Stream>>>,
}

impl Inboxes {
    /// Opens the stream; the `hello` and then every frame go to `sink`, in order. Refused with
    /// `503` while the engine is starting, like a topic.
    pub async fn open(
        &self,
        backend: &dyn Backend,
        category: Option<&str>,
        sink: impl Fn(Value) + Send + Sync + 'static,
    ) -> Result<u64, TopicRefused> {
        let stream = backend.open_inbox(category, Box::new(sink)).await?;
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        lock(&self.open).insert(id, stream);
        Ok(id)
    }

    pub fn close(&self, id: u64) {
        if let Some(stream) = lock(&self.open).remove(&id) {
            stream.close();
        }
    }

    /// Every stream, e.g. when the window is destroyed, the engine restarts or the account changes.
    pub fn close_all(&self) {
        let ids: Vec<u64> = lock(&self.open).keys().copied().collect();
        ids.into_iter().for_each(|id| self.close(id));
    }

    pub fn len(&self) -> usize {
        lock(&self.open).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::{APP_FRAME_ORIGIN, ASSET_HEADERS, app_frame_ticket, narrowed};

    #[test]
    fn only_an_open_ended_range_is_narrowed() {
        assert_eq!(narrowed("bytes=0-").as_deref(), Some("bytes=0-8388607"));
        assert_eq!(narrowed("bytes=100-").as_deref(), Some("bytes=100-8388707"));
        for kept in ["bytes=0-99", "bytes=-500", "bytes=0-,5-", "bytes=-", "bytes=18446744073709551615-", "nonsense"] {
            assert_eq!(narrowed(kept), None, "{kept}");
        }
    }

    /// What keeps a stored file from running in the webview has to reach it.
    #[test]
    fn an_asset_reply_keeps_the_headers_that_make_a_file_safe() {
        for name in ["content-disposition", "content-security-policy", "referrer-policy", "x-content-type-options"] {
            assert!(ASSET_HEADERS.contains(&name), "{name}");
        }
    }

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
        assert_eq!(APP_FRAME_ORIGIN, "http://vizier-app.localhost");
        // A frame is loaded only from the schemes the window's own policy names.
        let config = include_str!("../tauri.conf.json");
        assert!(config.contains(APP_FRAME_ORIGIN) && config.contains(super::PROJECT_FRAME_ORIGIN));
    }
}
