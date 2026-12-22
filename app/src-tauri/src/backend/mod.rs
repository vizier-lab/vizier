//! Where the window's requests go. The four IPC paths (`api`, the `vizier-asset` and
//! `vizier-app` schemes, topic and inbox streams) are answered by whichever backend the active
//! account has: the engine on this computer ([`embedded`]) or a server edition reached over the
//! network ([`remote`]). Callers hold a `&dyn Backend` and never ask which one it is.

use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde_json::Value;

use crate::ipc::{ApiReply, AssetReply, IpcError, TopicRefused};

pub mod embedded;
pub mod remote;
pub mod tls;

/// Where a stream's frames go, in order.
pub type Sink = Box<dyn Fn(Value) + Send + Sync + 'static>;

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

    /// Opens a conversation stream. Refused with the status a WebSocket upgrade would answer.
    async fn open_topic(&self, agent_id: &str, channel_id: &str, topic_id: &str, sink: Sink)
    -> Result<Arc<dyn Stream>, TopicRefused>;

    /// Opens the inbox stream: the `hello`, then every frame.
    async fn open_inbox(&self, sink: Sink) -> Result<Arc<dyn Stream>, TopicRefused>;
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
    async fn open_topic(&self, _: &str, _: &str, _: &str, _: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        Err(TopicRefused { status: 503 })
    }
    async fn open_inbox(&self, _: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        Err(TopicRefused { status: 503 })
    }
}
