//! A small local OpenAI-shaped HTTP server for the collection tests: it answers with a fixed
//! text or tool call, returns a chosen status and body, never answers, or answers with a fixed
//! token, and records every request it got.

#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

/// One scripted answer.
#[derive(Debug, Clone)]
pub enum Reply {
    /// A normal answer with this text.
    Text(String),
    /// One answer with a tool call named `name` and `arguments`.
    Tool {
        name: String,
        arguments: Value,
    },
    /// A response with this status and raw body.
    Status { status: u16, body: String },
    /// Never answers: the request hangs until cancelled.
    Never,
    /// A normal answer that only carries this token, as a reader model gives.
    Token(String),
    /// A raw completion body, for cases that need reasoning or provider data.
    Raw(Value),
    /// A generated image as an OpenAI-shaped image response.
    Image(Vec<u8>),
}

/// A request the server got.
#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub path: String,
    pub headers: HeaderMap,
    pub body: Value,
}

impl RecordedRequest {
    /// The request's `model` field.
    pub fn model(&self) -> Option<&str> {
        self.body.get("model").and_then(Value::as_str)
    }
}

#[derive(Default)]
struct Inner {
    replies: VecDeque<Reply>,
    requests: Vec<RecordedRequest>,
    delay: Duration,
}

type Shared = Arc<Mutex<Inner>>;

/// A running fake provider; the server stops when this handle drops.
pub struct FakeProvider {
    shared: Shared,
    port: u16,
}

impl FakeProvider {
    /// Starts a server with these replies in order; once empty, answers 500.
    pub async fn start(replies: Vec<Reply>) -> Self {
        let shared: Shared = Arc::new(Mutex::new(Inner {
            replies: replies.into(),
            ..Default::default()
        }));
        let app = Router::new().fallback(handle).with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self { shared, port }
    }

    /// A server that always answers with `text`.
    pub async fn always_text(text: &str) -> Self {
        let mut replies = vec![Reply::Text(text.to_string()); 128];
        replies.reverse();
        Self::start(replies.to_vec()).await
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Every request so far, in order.
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.shared.lock().unwrap().requests.clone()
    }

    /// How many requests reached the server.
    pub fn request_count(&self) -> usize {
        self.shared.lock().unwrap().requests.len()
    }

    /// How many requests asked for `model`.
    pub fn requests_for(&self, model: &str) -> usize {
        self.shared
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|r| r.model() == Some(model))
            .count()
    }

    /// Adds replies after any still waiting.
    pub fn push(&self, replies: Vec<Reply>) {
        let mut inner = self.shared.lock().unwrap();
        for reply in replies {
            inner.replies.push_back(reply);
        }
    }

    /// Changes the delay before every answer.
    pub fn set_delay(&self, delay: Duration) {
        self.shared.lock().unwrap().delay = delay;
    }
}

async fn handle(State(s): State<Shared>, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    if uri.path().ends_with("/models") {
        s.lock().unwrap().requests.push(RecordedRequest {
            path: uri.path().to_string(),
            headers,
            body: serde_json::from_slice(&body).unwrap_or_default(),
        });
        return json_response(200, json!({"object": "list", "data": [{"id": "fake", "object": "model"}]}));
    }
    let (reply, delay) = {
        let mut inner = s.lock().unwrap();
        inner.requests.push(RecordedRequest {
            path: uri.path().to_string(),
            headers,
            body: serde_json::from_slice(&body).unwrap_or_default(),
        });
        let reply = inner.replies.pop_front().unwrap_or_else(|| Reply::Status {
            status: 500,
            body: json!({"error": {"message": "script empty"}}).to_string(),
        });
        (reply, inner.delay)
    };
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
    match reply {
        Reply::Text(text) | Reply::Token(text) => json_response(200, chat_body(&text, None)),
        Reply::Raw(body) => json_response(200, body),
        Reply::Image(bytes) => {
            use base64::Engine;
            json_response(
                200,
                json!({"data": [{"b64_json": base64::engine::general_purpose::STANDARD.encode(bytes)}]}),
            )
        }
        Reply::Tool { name, arguments } => {
            let call = json!({
                "id": "call_1",
                "type": "function",
                "function": { "name": name, "arguments": arguments.to_string() }
            });
            json_response(200, chat_body("", Some(call)))
        }
        Reply::Status { status, body } => {
            let mut response = (
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                body,
            )
                .into_response();
            response
                .headers_mut()
                .insert("content-type", "application/json".parse().unwrap());
            response
        }
        Reply::Never => {
            std::future::pending::<()>().await;
            unreachable!("a pending future never resolves")
        }
    }
}

fn chat_body(text: &str, tool_call: Option<Value>) -> Value {
    let mut message = json!({ "role": "assistant", "content": text });
    if let Some(call) = tool_call {
        message["tool_calls"] = json!([call]);
    }
    json!({
        "id": "chatcmpl-1",
        "object": "chat.completion",
        "created": 0,
        "model": "fake",
        "choices": [{
            "index": 0,
            "finish_reason": if message.get("tool_calls").is_some() { "tool_calls" } else { "stop" },
            "message": message
        }],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 5,
            "total_tokens": 15
        }
    })
}

fn json_response(status: u16, body: Value) -> Response {
    let mut response = (
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        body.to_string(),
    )
        .into_response();
    response
        .headers_mut()
        .insert("content-type", "application/json".parse().unwrap());
    response
}
