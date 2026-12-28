//! Client mode: a server edition reached over the network as a [`Backend`]. Requests carry the
//! account's session as a bearer token, attached here and never handed to the window (FR-007).
//! Nothing in this module depends on Tauri, so it builds and is tested without a webview.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::{self, Message, client::IntoClientRequest, http::HeaderValue};
use vizier_core::service::files::too_large;
use vizier_http::ApiVersion;

use super::{
    Backend, ByteStream, Sink, Stream, StreamReply,
    kept::Kept,
    tls::{Certificate, Refusal, Trust},
};
use crate::{
    accounts,
    ipc::{self, ApiReply, AssetReply, IpcError, TopicRefused},
};

/// The API this app was built against: the server's own version at the app's build, since both
/// come from this repository. A server must report the same major and at least this minor.
pub const REQUIRED_API: ApiVersion = vizier_http::API_VERSION;

/// How long a request may take before the server counts as unreachable. A file transfer is
/// bounded by progress, not by this.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// What an upload may weigh beside its file, as the server allows it.
const FORM_ALLOWANCE: u64 = 64 * 1024;

/// Called when the server answers `401`: the session is gone (revoked, expired, password
/// changed), and the account is now signed out.
pub type OnUnauthorized = Arc<dyn Fn() + Send + Sync>;

/// Told after every request whether the server answered at all, so the account can show
/// Unreachable while it is down and Ready again once it is back.
pub type OnHealth = Arc<dyn Fn(bool) + Send + Sync>;

/// One signed-in server account.
pub struct Remote {
    base_url: String,
    token: String,
    http: reqwest::Client,
    trust: Trust,
    on_unauthorized: OnUnauthorized,
    on_health: OnHealth,
    /// The signed-in person's id, which names their browser profiles with the server's address.
    user_id: String,
    /// Files that never change, already loaded in this window.
    kept: Kept,
}

impl Remote {
    pub fn new(base_url: String, token: String, trust: Trust, on_unauthorized: OnUnauthorized) -> Result<Self, String> {
        let http = client(&trust)?;
        Ok(Self { base_url, token, http, trust, on_unauthorized, on_health: Arc::new(|_| {}), user_id: String::new(), kept: Kept::default() })
    }

    pub fn with_user(mut self, user_id: String) -> Self {
        self.user_id = user_id;
        self
    }

    pub fn with_health(mut self, on_health: OnHealth) -> Self {
        self.on_health = on_health;
        self
    }

    fn answered<T, E>(&self, result: Result<T, E>) -> Result<T, E> {
        (self.on_health)(result.is_ok());
        result
    }

    fn unauthorized(&self, status: u16) {
        if status == 401 {
            (self.on_unauthorized)();
        }
    }

    async fn reply(&self, request: reqwest::RequestBuilder) -> Result<ApiReply, IpcError> {
        let response = self.answered(request.send().await).map_err(|e| unreachable(&e))?;
        let status = response.status().as_u16();
        self.unauthorized(status);
        let content_type = response.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_owned);
        let bytes = response.bytes().await.map_err(|e| unreachable(&e))?;
        ipc::api_reply(status, content_type.as_deref(), &bytes)
    }

    /// The server refuses a file over its limit without reading it, and closing on a sender
    /// that is still writing can lose that answer. It is given here instead.
    async fn refused_for_size(&self, length: u64) -> Option<ApiReply> {
        let url = format!("{}/api/v1/utils/capabilities", self.base_url);
        let reply = self.reply(self.http.get(url).bearer_auth(&self.token)).await.ok()?;
        let limit = reply.body["data"]["max_upload_bytes"].as_u64()?;
        // `length` counts the form around the file too.
        (length > limit + FORM_ALLOWANCE).then(|| {
            let (status, body) = vizier_http::error::envelope(&too_large(Some(limit)));
            ApiReply { status, body }
        })
    }

    fn socket_url(&self, path: &str) -> String {
        let ws = self.base_url.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
        format!("{ws}{path}")
    }

    async fn open_socket(&self, path: &str, sink: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        let mut request = self
            .socket_url(path)
            .into_client_request()
            .map_err(|_| TopicRefused { status: 400 })?;
        let bearer = HeaderValue::from_str(&format!("Bearer {}", self.token)).map_err(|_| TopicRefused { status: 401 })?;
        request.headers_mut().insert("authorization", bearer);
        let connector = tokio_tungstenite::Connector::Rustls(self.trust.config.clone());
        let connect = tokio_tungstenite::connect_async_tls_with_config(request, None, false, Some(connector));
        let (socket, _) = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
            Ok(Ok(ok)) => {
                (self.on_health)(true);
                ok
            }
            Ok(Err(tungstenite::Error::Http(response))) => {
                (self.on_health)(true);
                let status = response.status().as_u16();
                self.unauthorized(status);
                return Err(TopicRefused { status });
            }
            // The WebUI treats 503 as "not now" and retries, as while a local engine starts.
            Ok(Err(_)) | Err(_) => {
                (self.on_health)(false);
                return Err(TopicRefused { status: 503 });
            }
        };
        let (mut write, mut read) = socket.split();
        let (out_tx, out_rx) = flume::unbounded::<Value>();
        let writer = tokio::spawn(async move {
            while let Ok(frame) = out_rx.recv_async().await {
                if write.send(Message::text(frame.to_string())).await.is_err() {
                    return;
                }
            }
            let _ = write.close().await;
        });
        let reader = tokio::spawn(async move {
            while let Some(Ok(message)) = read.next().await {
                let frame = match message {
                    Message::Text(text) => serde_json::from_str::<Value>(&text).ok(),
                    Message::Binary(bytes) => serde_json::from_slice::<Value>(&bytes).ok(),
                    Message::Close(_) => break,
                    _ => None,
                };
                if let Some(frame) = frame {
                    sink(frame);
                }
            }
            // The window's stream reconnects on a close, as it does for a socket in a browser.
            sink(json!({ "__stream_closed": true }));
        });
        Ok(Arc::new(RemoteStream { out: out_tx, tasks: Mutex::new(vec![reader, writer]) }))
    }
}

/// An HTTP client that verifies through the account's trust.
pub fn client(trust: &Trust) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .use_preconfigured_tls((*trust.config).clone())
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(concat!("vizier-app/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

#[async_trait]
impl Backend for Remote {
    async fn api(&self, method: &str, path: &str, content_type: Option<&str>, body: Vec<u8>)
    -> Result<ApiReply, IpcError> {
        let method = reqwest::Method::from_bytes(method.to_uppercase().as_bytes())
            .map_err(|_| IpcError::other(format!("unknown method {method}")))?;
        let mut request = self
            .http
            .request(method, format!("{}/api/v1{path}", self.base_url))
            .bearer_auth(&self.token)
            .body(body);
        if let Some(ct) = content_type {
            request = request.header("content-type", ct);
        }
        self.reply(request).await
    }

    async fn upload(&self, path: &str, content_type: &str, length: u64, body: ByteStream) -> Result<ApiReply, IpcError> {
        let request = self
            .http
            .post(format!("{}/api/v1{path}", self.base_url))
            .bearer_auth(&self.token)
            .header("content-type", content_type)
            .header("content-length", length)
            .body(reqwest::Body::wrap_stream(body));
        match self.reply(request).await {
            Err(e) if e.code == "unreachable" => self.refused_for_size(length).await.ok_or(e),
            reply => reply,
        }
    }

    async fn download(&self, uri: &str) -> Result<StreamReply, IpcError> {
        let request = self.http.get(format!("{}{uri}", self.base_url)).bearer_auth(&self.token);
        let response = self.answered(request.send().await).map_err(|e| unreachable(&e))?;
        let status = response.status().as_u16();
        self.unauthorized(status);
        let body = response.bytes_stream().map(|chunk| chunk.map_err(std::io::Error::other));
        Ok(StreamReply { status, body: Box::pin(body) })
    }

    async fn get(&self, uri: &str, range: Option<&str>, extra: &[(&str, &str)], keep: &[&str])
    -> Result<AssetReply, IpcError> {
        // The page's own files only: another caller asks for other headers.
        let page = range.is_none() && extra.is_empty() && keep == ipc::ASSET_HEADERS;
        if page && let Some(reply) = self.kept.get(uri) {
            return Ok(reply);
        }
        let mut request = self.http.get(format!("{}{uri}", self.base_url)).bearer_auth(&self.token);
        if let Some(range) = range {
            request = request.header("range", range);
        }
        for (name, value) in extra {
            request = request.header(*name, *value);
        }
        let response = self.answered(request.send().await).map_err(|e| unreachable(&e))?;
        let status = response.status().as_u16();
        self.unauthorized(status);
        let headers = ipc::kept_headers(keep, |name| {
            response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
        });
        let body = response.bytes().await.map_err(|e| unreachable(&e))?.to_vec();
        let reply = AssetReply { status, headers, body };
        if page {
            self.kept.keep(uri, &reply);
        }
        Ok(reply)
    }

    async fn post_for_bytes(&self, uri: &str, json: Vec<u8>, keep: &[&str]) -> Result<AssetReply, IpcError> {
        let request = self
            .http
            .post(format!("{}{uri}", self.base_url))
            .bearer_auth(&self.token)
            .header("content-type", "application/json")
            .body(json);
        let response = self.answered(request.send().await).map_err(|e| unreachable(&e))?;
        let status = response.status().as_u16();
        self.unauthorized(status);
        let headers = ipc::kept_headers(keep, |name| {
            response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)
        });
        let body = response.bytes().await.map_err(|e| unreachable(&e))?.to_vec();
        Ok(AssetReply { status, headers, body })
    }

    async fn open_topic(&self, agent_id: &str, channel_id: &str, topic_id: &str, sink: Sink)
    -> Result<Arc<dyn Stream>, TopicRefused> {
        let seg = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        let path = format!(
            "/api/v1/agents/{}/channel/{}/topic/{}/chat",
            seg(agent_id),
            seg(channel_id),
            seg(topic_id)
        );
        self.open_socket(&path, sink).await
    }

    async fn open_inbox(&self, category: Option<&str>, sink: Sink) -> Result<Arc<dyn Stream>, TopicRefused> {
        let query = category.map_or_else(String::new, |names| {
            let names: String = url::form_urlencoded::byte_serialize(names.as_bytes()).collect();
            format!("?category={names}")
        });
        self.open_socket(&format!("/api/v1/inbox/stream{query}"), sink).await
    }

    fn browser_profile_key(&self) -> String {
        profile_key(&self.base_url, &self.user_id)
    }

    async fn agent_ids(&self) -> Option<Vec<String>> {
        super::agent_ids_over_api(self).await
    }
}

/// A server person's profile key: the server and who is signed in on it, never only the agent.
pub fn profile_key(base_url: &str, user_id: &str) -> String {
    super::short_key(&format!("{base_url}\n{user_id}"))
}

fn unreachable(e: &reqwest::Error) -> IpcError {
    IpcError { code: "unreachable".into(), message: format!("the server can't be reached: {e}") }
}

struct RemoteStream {
    out: flume::Sender<Value>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

#[async_trait]
impl Stream for RemoteStream {
    async fn send(&self, frame: Value) {
        let _ = self.out.send_async(frame).await;
    }

    fn close(&self) {
        if let Ok(tasks) = self.tasks.lock() {
            tasks.iter().for_each(|t| t.abort());
        }
    }
}

// ---------------------------------------------------------------- probe and sign-in

/// What an address answered before any credentials are sent (contracts/ipc-accounts.md).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Probe {
    Ok {
        ok: bool,
        base_url: String,
        version: String,
        api_version: ApiVersion,
        insecure_http: bool,
        apps: bool,
        features: Vec<String>,
    },
    Refused(Refused),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refused {
    pub ok: bool,
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_version: Option<ApiVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<ApiVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate: Option<Certificate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_sha256: Option<String>,
}

impl Refused {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Refused {
            ok: false,
            code,
            message: message.into(),
            server_version: None,
            api_version: None,
            required: None,
            certificate: None,
            old_sha256: None,
        }
    }
}

impl Probe {
    fn refused(code: &'static str, message: impl Into<String>) -> Self {
        Probe::Refused(Refused::new(code, message))
    }

    pub fn is_ok(&self) -> bool {
        matches!(self, Probe::Ok { .. })
    }

    pub fn code(&self) -> Option<&'static str> {
        match self {
            Probe::Ok { .. } => None,
            Probe::Refused(r) => Some(r.code),
        }
    }
}

/// What a connection failure means, given the certificate the verifier saw.
fn connect_failure(trust: &Trust, host: &str, e: &reqwest::Error) -> Probe {
    match trust.take_refusal() {
        Some(Refusal::Untrusted(certificate)) => Probe::Refused(Refused {
            certificate: Some(certificate),
            ..Refused::new("certificate_untrusted", format!("{host} showed a certificate this computer doesn't trust"))
        }),
        Some(Refusal::Changed { old, new }) => Probe::Refused(Refused {
            certificate: Some(new),
            old_sha256: Some(old),
            ..Refused::new(
                "certificate_changed",
                format!("{host} showed a different certificate from the one you trusted"),
            )
        }),
        None => {
            tracing::debug!("probe of {host} failed: {e}");
            Probe::refused("unreachable", format!("Nothing answered at {host}"))
        }
    }
}

/// Reads `address`'s capabilities, with no credentials, and checks it is a Vizier this app can
/// use (FR-005, FR-024). `pinned` is a certificate the person trusts for it.
pub async fn probe(address: &str, pinned: Option<String>) -> Probe {
    let base_url = match accounts::normalize_address(address) {
        Ok(url) => url,
        Err(e) => return Probe::refused("unreachable", e.to_string()),
    };
    let host = base_url.split_once("://").map_or(base_url.as_str(), |(_, h)| h).to_owned();
    let trust = match Trust::new(pinned) {
        Ok(t) => t,
        Err(e) => return Probe::refused("unreachable", e),
    };
    let http = match client(&trust) {
        Ok(c) => c,
        Err(e) => return Probe::refused("unreachable", e),
    };
    let response = match http
        .get(format!("{base_url}/api/v1/utils/capabilities"))
        .timeout(CONNECT_TIMEOUT)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return connect_failure(&trust, &host, &e),
    };
    let not_vizier = || Probe::refused("not_vizier", format!("Something answered at {host}, but it isn't Vizier"));
    if !response.status().is_success() {
        return not_vizier();
    }
    let Ok(body) = response.json::<Value>().await else { return not_vizier() };
    let data = &body["data"];
    let Some(version) = data["version"].as_str().map(str::to_owned) else { return not_vizier() };
    let api: Option<ApiVersion> = serde_json::from_value(data["api_version"].clone()).ok();
    match api {
        Some(api) if REQUIRED_API.accepts(api) => Probe::Ok {
            ok: true,
            insecure_http: accounts::insecure_http(&base_url),
            base_url,
            version,
            api_version: api,
            apps: data["apps"].as_bool().unwrap_or(false),
            features: serde_json::from_value(data["features"].clone()).unwrap_or_default(),
        },
        api => {
            let message = incompatible_message(&host, &version, api);
            Probe::Refused(Refused {
                server_version: Some(version),
                api_version: api,
                required: Some(REQUIRED_API),
                ..Refused::new("incompatible_server", message)
            })
        }
    }
}

/// Names both versions and which side to update (FR-024).
fn incompatible_message(host: &str, server_version: &str, api: Option<ApiVersion>) -> String {
    let app = env!("CARGO_PKG_VERSION");
    match api {
        Some(api) if api.major > REQUIRED_API.major => format!(
            "{host} runs Vizier {server_version} (API {api}), newer than this app (Vizier {app}, API {REQUIRED_API}). Update this app."
        ),
        _ => format!(
            "{host} runs Vizier {server_version}; this app (Vizier {app}) needs API {REQUIRED_API} or a later {}.x. Ask whoever runs it to update it.",
            REQUIRED_API.major
        ),
    }
}

/// Who a session belongs to, from `GET /auth/users/me`.
#[derive(Debug, Clone, PartialEq)]
pub struct Me {
    pub user_id: String,
    pub username: String,
    pub role: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignInError {
    pub code: &'static str,
    pub message: String,
}

/// Signs in with the server's own sign-in (FR-006) and reads who that is. Returns the token,
/// which the caller stores in the credential store and nowhere else.
pub async fn sign_in(base_url: &str, trust: &Trust, username: &str, password: &str) -> Result<(String, Me), SignInError> {
    let http = client(trust).map_err(|message| SignInError { code: "unreachable", message })?;
    let failed = |e: reqwest::Error| SignInError { code: "unreachable", message: format!("the server can't be reached: {e}") };
    let response = http
        .post(format!("{base_url}/api/v1/auth/login"))
        .json(&json!({ "username": username, "password": password }))
        .send()
        .await
        .map_err(failed)?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        // The server's own words, as the browser WebUI shows them (US1-4).
        let message = body["message"]
            .as_str()
            .or_else(|| body["data"].as_str())
            .unwrap_or("The server refused the sign-in")
            .to_owned();
        let code = if matches!(status.as_u16(), 401 | 403) { "invalid_credentials" } else { "sign_in_failed" };
        return Err(SignInError { code, message });
    }
    let Some(token) = body["data"]["token"].as_str().map(str::to_owned) else {
        return Err(SignInError { code: "not_vizier", message: "the server's sign-in answered without a session".into() });
    };
    let me = who(&http, base_url, &token).await?;
    Ok((token, me))
}

/// Who `token` belongs to. A `401` means the session is gone.
pub async fn who(http: &reqwest::Client, base_url: &str, token: &str) -> Result<Me, SignInError> {
    let response = http
        .get(format!("{base_url}/api/v1/auth/users/me"))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| SignInError { code: "unreachable", message: format!("the server can't be reached: {e}") })?;
    if response.status().as_u16() == 401 {
        return Err(SignInError { code: "signed_out", message: "the session has ended; sign in again".into() });
    }
    let body: Value = response.json().await.unwrap_or(Value::Null);
    let data = &body["data"];
    match (data["user_id"].as_str(), data["username"].as_str()) {
        (Some(user_id), Some(username)) => Ok(Me {
            user_id: user_id.to_owned(),
            username: username.to_owned(),
            role: data["role_name"].as_str().map(str::to_owned),
        }),
        _ => Err(SignInError { code: "not_vizier", message: "the server didn't say who is signed in".into() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_requires_the_api_it_was_built_with() {
        assert_eq!(REQUIRED_API, vizier_http::API_VERSION);
    }

    #[test]
    fn an_incompatible_server_names_both_versions_and_who_updates() {
        let newer = incompatible_message("x", "9.0.0", Some(ApiVersion { major: REQUIRED_API.major + 1, minor: 0 }));
        assert!(newer.contains("9.0.0") && newer.contains(env!("CARGO_PKG_VERSION")) && newer.contains("Update this app"));
        let older = incompatible_message("x", "0.1.0", None);
        assert!(older.contains("0.1.0") && older.contains("Ask whoever runs it"));
    }

    #[test]
    fn a_refused_probe_serializes_as_the_contract_says() {
        let p = Probe::refused("not_vizier", "nope");
        assert_eq!(serde_json::to_value(&p).unwrap(), json!({ "ok": false, "code": "not_vizier", "message": "nope" }));
    }
}
