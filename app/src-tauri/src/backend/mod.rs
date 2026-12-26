//! Where the window's requests go. The four IPC paths (`api`, the `vizier-asset` and
//! `vizier-app` schemes, topic and inbox streams) are answered by whichever backend the active
//! account has: the engine on this computer ([`embedded`]) or a server edition reached over the
//! network ([`remote`]). Callers hold a `&dyn Backend` and never ask which one it is.

use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use axum::body::Bytes;
use serde_json::Value;

use crate::ipc::{ApiReply, AssetReply, IpcError, TopicRefused};

pub mod embedded;
mod kept;
pub mod remote;
pub mod tls;

/// Where a stream's frames go, in order.
pub type Sink = Box<dyn Fn(Value) + Send + Sync + 'static>;

/// A body that is read as it is sent, in either direction.
pub type ByteStream = futures_util::stream::BoxStream<'static, std::io::Result<Bytes>>;

/// An answer whose body is still arriving.
pub struct StreamReply {
    pub status: u16,
    pub body: ByteStream,
}

/// One open topic or inbox stream.
#[async_trait]
pub trait Stream: Send + Sync {
    /// Hands a client frame to the stream. An inbox ignores it.
    async fn send(&self, frame: Value);
    /// Stops the stream; no frame reaches the sink after this returns.
    fn close(&self);
}

#[async_trait]
pub trait Backend: Send + Sync {
    /// One request through the route table. `path` is relative to `/api/v1` and may carry a
    /// query; it has already been checked to start with `/`.
    async fn api(&self, method: &str, path: &str, content_type: Option<&str>, body: Vec<u8>)
    -> Result<ApiReply, IpcError>;

    /// A GET of `uri` (a full `/api/v1/...` path and query) keeping only the `keep` headers of the
    /// response, with `range` and `extra` sent as request headers.
    async fn get(&self, uri: &str, range: Option<&str>, extra: &[(&str, &str)], keep: &[&str])
    -> Result<AssetReply, IpcError>;

    /// A POST of `length` bytes read from `body`, for a file too big to hold. `path` is as for
    /// [`Self::api`].
    async fn upload(&self, path: &str, content_type: &str, length: u64, body: ByteStream) -> Result<ApiReply, IpcError>;

    /// A GET of `uri` (a full `/api/v1/...` path and query), read as it arrives.
    async fn download(&self, uri: &str) -> Result<StreamReply, IpcError>;

    /// A POST of `json` to `uri` (a full `/api/v1/...` path) whose answer may be a file, keeping
    /// only the `keep` headers.
    async fn post_for_bytes(&self, uri: &str, json: Vec<u8>, keep: &[&str]) -> Result<AssetReply, IpcError>;

    /// Opens a conversation stream. Refused with the status a WebSocket upgrade would answer.
    async fn open_topic(&self, agent_id: &str, channel_id: &str, topic_id: &str, sink: Sink)
    -> Result<Arc<dyn Stream>, TopicRefused>;

    /// Opens the inbox stream: the `hello`, then every frame.
    async fn open_inbox(&self, sink: Sink) -> Result<Arc<dyn Stream>, TopicRefused>;

    /// Names this account's browser profiles apart from every other account's, so an agent on
    /// one server never shares sign-ins with an agent of the same id elsewhere (FR-020).
    fn browser_profile_key(&self) -> String;

    /// Every agent, and those with the Web browser connection; `None` when the account can't be
    /// asked right now, so nothing is removed on a guess (FR-021).
    async fn browser_agents(&self) -> Option<BrowserAgents>;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrowserAgents {
    pub all: Vec<String>,
    pub with_browser: Vec<String>,
}

/// The first 6 bytes of a SHA-256, in hex: short enough for a folder name, and stable.
pub fn short_key(text: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(text.as_bytes())[..6].iter().map(|b| format!("{b:02x}")).collect()
}

/// [`Backend::browser_agents`] through the API, as the signed-in person sees it.
pub async fn browser_agents_over_api(backend: &dyn Backend) -> Option<BrowserAgents> {
    use vizier_core::integrations::kinds::web_browser::ID;
    let listed = backend.api("GET", "/agents", None, vec![]).await.ok()?;
    if listed.status != 200 {
        return None;
    }
    let data = &listed.body["data"];
    let rows = data.as_array().or_else(|| data["items"].as_array())?;
    let all: Vec<String> = rows.iter().filter_map(|a| a["agent_id"].as_str().map(str::to_owned)).collect();
    let mut with_browser = vec![];
    for agent in &all {
        let seg: String = url::form_urlencoded::byte_serialize(agent.as_bytes()).collect();
        let reply = backend.api("GET", &format!("/agents/{seg}/integrations?family=addon"), None, vec![]).await.ok()?;
        if reply.status != 200 {
            return None;
        }
        let items = reply.body["data"]["items"].as_array().cloned().unwrap_or_default();
        if items.iter().any(|i| i["kind"] == ID) {
            with_browser.push(agent.clone());
        }
    }
    Some(BrowserAgents { all, with_browser })
}

/// The backend of the active account, swapped when the person switches accounts. Each request
/// reads it once, so a request in flight finishes on the backend it started on.
pub struct ActiveBackend(RwLock<Arc<dyn Backend>>);

impl ActiveBackend {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self(RwLock::new(backend))
    }

    pub fn get(&self) -> Arc<dyn Backend> {
        match self.0.read() {
            Ok(b) => b.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn set(&self, backend: Arc<dyn Backend>) {
        match self.0.write() {
            Ok(mut b) => *b = backend,
            Err(poisoned) => *poisoned.into_inner() = backend,
        }
    }
}

/// A backend for an account that can't serve right now (a server account never connected, or
/// one whose session is gone): every request is a `503`, which the WebUI shows as offline.
pub struct Unavailable;

#[async_trait]
impl Backend for Unavailable {
    async fn api(&self, _: &str, _: &str, _: Option<&str>, _: Vec<u8>) -> Result<ApiReply, IpcError> {
        Err(IpcError::not_ready())
    }
    async fn get(&self, _: &str, _: Option<&str>, _: &[(&str, &str)], _: &[&str]) -> Result<AssetReply, IpcError> {
        Err(IpcError::not_ready())
    }
    async fn upload(&self, _: &str, _: &str, _: u64, _: ByteStream) -> Result<ApiReply, IpcError> {
        Err(IpcError::not_ready())
    }
    async fn download(&self, _: &str) -> Result<StreamReply, IpcError> {
        Err(IpcError::not_ready())
    }
    async fn post_for_bytes(&self, _: &str, _: Vec<u8>, _: &[&str]) -> Result<AssetReply, IpcError> {
        Err(IpcError::not_ready())
    }
    async fn open_topic(&self, _: &str, _: &str, _: &str, _: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        Err(TopicRefused { status: 503 })
    }
    async fn open_inbox(&self, _: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        Err(TopicRefused { status: 503 })
    }
    fn browser_profile_key(&self) -> String {
        "unavailable".into()
    }
    async fn browser_agents(&self) -> Option<BrowserAgents> {
        None
    }
}
