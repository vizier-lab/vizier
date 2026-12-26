//! The engine on this computer as a [`Backend`]: requests go through its dispatcher as the
//! desktop principal, with no port and no socket.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::{body::Body, http::Request};
use futures_util::StreamExt;
use serde_json::Value;
use tokio::task::JoinHandle;
use vizier_core::service::ServiceError;
use vizier_http::topic::TopicConnection;

use super::{Backend, ByteStream, Sink, Stream, StreamReply};
use crate::{
    engine::Engine,
    ipc::{self, ApiReply, AssetReply, IpcError, TopicRefused},
};

/// The window's reply for a response of the route table.
async fn answered(response: axum::response::Response) -> Result<ApiReply, IpcError> {
    let status = response.status().as_u16();
    let content_type = response.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .map_err(|e| IpcError::other(e.to_string()))?;
    ipc::api_reply(status, content_type.as_deref(), &bytes)
}

#[async_trait]
impl Backend for Engine {
    async fn api(&self, method: &str, path: &str, content_type: Option<&str>, body: Vec<u8>)
    -> Result<ApiReply, IpcError> {
        let dispatcher = self.dispatcher().await.ok_or_else(IpcError::not_ready)?;
        let mut request = Request::builder()
            .method(method.to_uppercase().as_str())
            .uri(format!("/api/v1{path}"));
        if let Some(ct) = content_type {
            request = request.header("content-type", ct);
        }
        let request = request.body(Body::from(body)).map_err(|e| IpcError::other(e.to_string()))?;
        answered(dispatcher.dispatch(request).await).await
    }

    async fn upload(&self, path: &str, content_type: &str, length: u64, body: ByteStream) -> Result<ApiReply, IpcError> {
        let dispatcher = self.dispatcher().await.ok_or_else(IpcError::not_ready)?;
        let request = Request::builder()
            .method("POST")
            .uri(format!("/api/v1{path}"))
            .header("content-type", content_type)
            .header("content-length", length)
            .body(Body::from_stream(body))
            .map_err(|e| IpcError::other(e.to_string()))?;
        answered(dispatcher.dispatch(request).await).await
    }

    async fn download(&self, uri: &str) -> Result<StreamReply, IpcError> {
        let dispatcher = self.dispatcher().await.ok_or_else(IpcError::not_ready)?;
        let request = Request::builder().uri(uri).body(Body::empty()).map_err(|e| IpcError::other(e.to_string()))?;
        let response = dispatcher.dispatch(request).await;
        let status = response.status().as_u16();
        let body = response.into_body().into_data_stream().map(|chunk| chunk.map_err(std::io::Error::other));
        Ok(StreamReply { status, body: Box::pin(body) })
    }

    async fn get(&self, uri: &str, range: Option<&str>, extra: &[(&str, &str)], keep: &[&str])
    -> Result<AssetReply, IpcError> {
        let dispatcher = self.dispatcher().await.ok_or_else(IpcError::not_ready)?;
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
        let headers = ipc::kept_headers(keep, |name| {
            response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
        });
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .map_err(|e| IpcError::other(e.to_string()))?
            .to_vec();
        Ok(AssetReply { status, headers, body })
    }

    async fn post_for_bytes(&self, uri: &str, json: Vec<u8>, keep: &[&str]) -> Result<AssetReply, IpcError> {
        let dispatcher = self.dispatcher().await.ok_or_else(IpcError::not_ready)?;
        let request = Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(json))
            .map_err(|e| IpcError::other(e.to_string()))?;
        let response = dispatcher.dispatch(request).await;
        let status = response.status().as_u16();
        let headers = ipc::kept_headers(keep, |name| {
            response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
        });
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .map_err(|e| IpcError::other(e.to_string()))?
            .to_vec();
        Ok(AssetReply { status, headers, body })
    }

    async fn open_topic(&self, agent_id: &str, channel_id: &str, topic_id: &str, sink: Sink)
    -> Result<Arc<dyn Stream>, TopicRefused> {
        let dispatcher = self.dispatcher().await.ok_or(TopicRefused { status: 503 })?;
        let (out_tx, out_rx) = flume::unbounded::<Value>();
        let mut connection = dispatcher
            .open_topic(agent_id, channel_id, topic_id, out_tx)
            .await
            .map_err(|e: ServiceError| TopicRefused { status: e.status() })?;
        let mut tasks = vec![];
        if let Some(outbound) = connection.outbound() {
            tasks.push(tokio::spawn(outbound.run()));
        }
        tasks.push(relay(out_rx, sink));
        Ok(Arc::new(LocalStream { connection: Some(connection), tasks: Mutex::new(tasks) }))
    }

    async fn open_inbox(&self, sink: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        let dispatcher = self.dispatcher().await.ok_or(TopicRefused { status: 503 })?;
        let (out_tx, out_rx) = flume::unbounded::<Value>();
        let connection = dispatcher
            .open_inbox(out_tx)
            .await
            .map_err(|e: ServiceError| TopicRefused { status: e.status() })?;
        let tasks = vec![tokio::spawn(connection.run()), relay(out_rx, sink)];
        Ok(Arc::new(LocalStream { connection: None, tasks: Mutex::new(tasks) }))
    }

    /// The workspace's own key, as before client mode, so existing sign-ins are kept.
    fn browser_profile_key(&self) -> String {
        let workspace = &self.settings().workspace;
        let canonical = std::fs::canonicalize(workspace).unwrap_or_else(|_| workspace.clone());
        super::short_key(&canonical.to_string_lossy())
    }

    async fn browser_agents(&self) -> Option<super::BrowserAgents> {
        Some(super::BrowserAgents { all: self.agent_ids().await?, with_browser: self.browser_agent_ids().await? })
    }
}

fn relay(frames: flume::Receiver<Value>, sink: Sink) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Ok(frame) = frames.recv_async().await {
            sink(frame);
        }
    })
}

/// A stream served by the engine in this process. A topic has its connection, to hand client
/// frames to; an inbox only pushes.
struct LocalStream {
    connection: Option<TopicConnection>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

#[async_trait]
impl Stream for LocalStream {
    async fn send(&self, frame: Value) {
        if let Some(connection) = &self.connection {
            connection.handle_inbound(frame).await;
        }
    }

    fn close(&self) {
        if let Some(connection) = &self.connection {
            connection.close();
        }
        if let Ok(tasks) = self.tasks.lock() {
            tasks.iter().for_each(|t| t.abort());
        }
    }
}
