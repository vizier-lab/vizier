//! One agent's MCP servers (#53).
//!
//! A server that crashes, restarts or stops answering must cost the agent that server's tools
//! and nothing else. Each `McpServer` keeps its connection and its tool list, lists tools only
//! when the cached list is old or the server said it changed, bounds every connect and listing
//! by a timeout, and when the connection drops, rebuilds it from config in the background,
//! with backoff.

use std::{
    collections::HashMap,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::Result;

use crate::llm::types::ToolDefinition;
use tokio::{process::Command, sync::Mutex, time::Instant};

use rmcp::{
    ClientHandler, RoleClient, ServiceError, ServiceExt,
    model::{CallToolRequestParams, ClientCapabilities, ClientConfig, ContentBlock, Implementation},
    service::{NotificationContext, RunningService},
    transport::{
        ConfigureCommandExt, StreamableHttpClientTransport, TokioChildProcess,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use reqwest::header::{HeaderName, HeaderValue};

use crate::{
    config::tools::mcp::McpClientConfig,
    schema::{VizierAttachment, VizierAttachmentContent, VizierResponse, VizierResponseContent},
    secrets::SecretRedactor,
};

/// Long enough for a stdio server started through `npx`/`uvx` to fetch its package.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
/// A turn can't start until every server has listed its tools or given up.
const LIST_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a tool list is trusted without the server saying it changed.
const TOOLS_TTL: Duration = Duration::from_secs(300);
const RECONNECT_BASE: Duration = Duration::from_secs(2);
const RECONNECT_MAX: Duration = Duration::from_secs(300);

type McpClient = RunningService<RoleClient, McpHandler>;

/// Our side of the connection: identifies the client, and marks the cached tool list stale
/// when the server announces `notifications/tools/list_changed`.
#[derive(Clone)]
struct McpHandler {
    info: ClientConfig,
    tools_stale: Arc<AtomicBool>,
}

impl ClientHandler for McpHandler {
    fn get_info(&self) -> ClientConfig {
        self.info.clone()
    }

    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        self.tools_stale.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct ServerState {
    client: Option<Arc<McpClient>>,
    tools: Option<(Vec<ToolDefinition>, Instant)>,
    /// Failures since the last successful connect, which sets the reconnect backoff.
    failures: u32,
    retry_at: Option<Instant>,
    last_error: Option<String>,
}

/// Why a server has no connection, in the words someone who may not see its settings gets.
/// A transport's own message can carry the address, and some servers take their key there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unavailable {
    NeedsAuthentication,
    Unreachable,
    NoAnswer,
    Closed,
    NotStarted,
}

impl Unavailable {
    fn text(self) -> &'static str {
        match self {
            Self::NeedsAuthentication => "it needs authentication",
            Self::Unreachable => "it cannot be reached",
            Self::NoAnswer => "it did not answer in time",
            Self::Closed => "it closed the connection",
            Self::NotStarted => "it could not be started",
        }
    }

    fn connecting(config: &McpClientConfig, error: &str) -> Self {
        match config {
            McpClientConfig::Local { .. } => Self::NotStarted,
            McpClientConfig::Http { .. } if needs_authentication(error) => Self::NeedsAuthentication,
            McpClientConfig::Http { .. } => Self::Unreachable,
        }
    }
}

/// What an agent and its people are told of a global server that can't be used as it is set up.
pub(crate) const NOT_SET_UP: &str = "it isn't set up correctly; an administrator can fix it";

pub struct McpServer {
    /// Lets `disconnect` schedule the reconnect without keeping the server alive once the
    /// agent that owns it is gone.
    me: Weak<Self>,
    name: String,
    config: McpClientConfig,
    /// Report only [`Unavailable`] reasons, in the log too.
    private: bool,
    /// Knows the secrets filled into `config`, which a server may repeat in its errors.
    redactor: SecretRedactor,
    state: Mutex<ServerState>,
    tools_stale: Arc<AtomicBool>,
}

impl McpServer {
    /// A server that is not connected yet: it connects on `warm_up` or its first call.
    pub fn new(name: String, config: McpClientConfig, secrets: &[String]) -> Arc<Self> {
        Self::build(name, config, false, secrets)
    }

    /// A connection to a server somebody else set up: why it is down is told only in general.
    pub fn private(name: String, config: McpClientConfig, secrets: &[String]) -> Arc<Self> {
        Self::build(name, config, true, secrets)
    }

    fn build(name: String, config: McpClientConfig, private: bool, secrets: &[String]) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            name,
            config,
            private,
            redactor: SecretRedactor::with_values(secrets.iter().cloned()),
            state: Mutex::new(ServerState::default()),
            tools_stale: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Connect and list tools in the background, so no turn waits on a connect.
    pub fn warm_up(self: &Arc<Self>) {
        let server = self.clone();
        tokio::spawn(async move {
            let mut state = server.state.lock().await;
            if server.connect(&mut state).await.is_some() {
                server.list(&mut state).await;
            }
        });
    }

    /// This agent's connection to the server, read without connecting or waiting: a server
    /// busy connecting or listing reports `Connecting`.
    pub fn status(&self) -> crate::schema::IntegrationStatus {
        use crate::schema::IntegrationStatus;
        let Ok(state) = self.state.try_lock() else {
            return IntegrationStatus::Connecting;
        };
        match (&state.client, &state.last_error) {
            (Some(client), _) if !client.is_closed() && !client.is_transport_closed() => {
                IntegrationStatus::Running {
                    tools: state.tools.as_ref().map(|(tools, _)| tools.len()),
                }
            }
            (_, Some(last_error)) => IntegrationStatus::Unreachable {
                last_error: last_error.clone(),
            },
            _ => IntegrationStatus::Connecting,
        }
    }

    /// The server's tools, or none while it is unreachable. Never fails, and never holds a
    /// turn longer than `LIST_TIMEOUT` waiting for the server plus one listing: a server
    /// that isn't connected is reconnected in the background and its tools return on a later
    /// turn.
    pub async fn tools(self: &Arc<Self>) -> Vec<ToolDefinition> {
        let Ok(mut state) = tokio::time::timeout(LIST_TIMEOUT, self.state.lock()).await else {
            tracing::warn!(server = %self.name, "MCP server busy connecting, its tools are left out of this turn");
            return vec![];
        };

        if self.live_client(&mut state).is_none() {
            if !state.retry_at.is_some_and(|at| Instant::now() < at) {
                self.warm_up();
            }
            return vec![];
        }

        let fresh = state
            .tools
            .as_ref()
            .is_some_and(|(_, listed_at)| listed_at.elapsed() < TOOLS_TTL)
            && !self.tools_stale.load(Ordering::SeqCst);
        if fresh {
            return state
                .tools
                .as_ref()
                .map(|(t, _)| t.clone())
                .unwrap_or_default();
        }
        self.list(&mut state).await
    }

    /// List the connected server's tools into the cache.
    async fn list(&self, state: &mut ServerState) -> Vec<ToolDefinition> {
        let Some(client) = state.client.clone() else {
            return vec![];
        };

        self.tools_stale.store(false, Ordering::SeqCst);
        match tokio::time::timeout(LIST_TIMEOUT, client.list_all_tools()).await {
            Ok(Ok(tools)) => {
                let defs: Vec<ToolDefinition> = tools
                    .iter()
                    .filter_map(|tool| {
                        Some(ToolDefinition {
                            name: tool.name.to_string(),
                            description: tool.description.clone().unwrap_or_default().to_string(),
                            parameters: serde_json::to_value(tool.input_schema.clone()).ok()?,
                        })
                    })
                    .collect();
                if state.failures > 0 {
                    tracing::info!(server = %self.name, "MCP server reconnected");
                }
                state.tools = Some((defs.clone(), Instant::now()));
                state.failures = 0;
                state.last_error = None;
                defs
            }
            // The server answered with an error: it is up, so keep what it listed before.
            Ok(Err(ServiceError::McpError(e))) => {
                if self.private {
                    tracing::warn!(server = %self.name, "MCP server failed to list tools");
                } else {
                    tracing::warn!(server = %self.name, "MCP server failed to list tools: {}", self.redactor.text(&e.to_string()));
                }
                state
                    .tools
                    .as_ref()
                    .map(|(t, _)| t.clone())
                    .unwrap_or_default()
            }
            Ok(Err(e)) => {
                self.disconnect(state, Unavailable::Closed, format!("listing tools failed: {e}"));
                vec![]
            }
            // A hung server is dropped, which for a stdio server ends its process, and is
            // started afresh on a later use.
            Err(_) => {
                self.disconnect(
                    state,
                    Unavailable::NoAnswer,
                    format!("no answer to tools/list within {LIST_TIMEOUT:?}"),
                );
                vec![]
            }
        }
    }

    pub async fn call(
        &self,
        tool_name: String,
        args: serde_json::Map<String, serde_json::Value>,
    ) -> Result<VizierResponse> {
        let client = {
            let mut state = self.state.lock().await;
            match self.connect(&mut state).await {
                Some(client) => client,
                None => return Err(self.unavailable(state.last_error.as_deref().unwrap_or("not connected"))),
            }
        };

        let result = match client
            .call_tool(CallToolRequestParams::new(tool_name).with_arguments(args))
            .await
        {
            Ok(result) => result,
            Err(e) => {
                if is_connection_error(&e) {
                    let mut state = self.state.lock().await;
                    // Only if nobody has reconnected in the meantime.
                    if state
                        .client
                        .as_ref()
                        .is_some_and(|c| Arc::ptr_eq(c, &client))
                    {
                        self.disconnect(&mut state, Unavailable::Closed, format!("tool call failed: {e}"));
                    }
                }
                // What the server itself answered is passed on; the rest is the transport's.
                return Err(match &e {
                    ServiceError::McpError(_) => self.told(e),
                    _ if !self.private => self.told(e),
                    ServiceError::Timeout { .. } => self.unavailable(Unavailable::NoAnswer.text()),
                    _ => self.unavailable(Unavailable::Closed.text()),
                });
            }
        };

        let mut contents = vec![];
        let mut attachments = vec![];
        for content in result.content {
            match content {
                ContentBlock::Text(text) => {
                    contents.push(serde_json::Value::String(text.text));
                }
                ContentBlock::Image(image) => {
                    let ext = image.mime_type.replace("image/", "");
                    attachments.push(VizierAttachment {
                        filename: format!("{}.{}", uuid::Uuid::new_v4(), ext),
                        content: VizierAttachmentContent::Base64(image.data),
                    });
                }
                // Audio, embedded resources and resource links: handed to the model as the
                // server sent them rather than failing the call.
                other => contents.push(serde_json::to_value(&other)?),
            }
        }

        Ok(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::ToolResponse {
                response: serde_json::Value::Array(contents),
            },
            attachments,
            ..Default::default()
        })
    }

    /// The current client if its connection is still open; a closed one is dropped and
    /// counted as a failure.
    fn live_client(&self, state: &mut ServerState) -> Option<Arc<McpClient>> {
        match &state.client {
            Some(client) if !client.is_closed() && !client.is_transport_closed() => {
                Some(client.clone())
            }
            Some(_) => {
                self.disconnect(state, Unavailable::Closed, "connection closed".into());
                None
            }
            None => None,
        }
    }

    /// A live client, connecting if there is none and the backoff allows another attempt.
    async fn connect(&self, state: &mut ServerState) -> Option<Arc<McpClient>> {
        if let Some(client) = self.live_client(state) {
            return Some(client);
        }
        if state.retry_at.is_some_and(|at| Instant::now() < at) {
            return None;
        }

        let handler = McpHandler {
            info: ClientConfig::new(
                ClientCapabilities::default(),
                Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
            ),
            tools_stale: self.tools_stale.clone(),
        };
        match tokio::time::timeout(CONNECT_TIMEOUT, self.config.connect(handler)).await {
            // The failure count stays until the server lists its tools, so one that connects
            // but never answers still backs off.
            Ok(Ok(client)) => {
                let client = Arc::new(client);
                state.client = Some(client.clone());
                state.tools = None;
                state.retry_at = None;
                Some(client)
            }
            Ok(Err(e)) => {
                let raw = e.to_string();
                let reason = Unavailable::connecting(&self.config, &raw);
                self.disconnect(state, reason, format!("connect failed: {}", describe_connect_error(&raw)));
                None
            }
            Err(_) => {
                self.disconnect(
                    state,
                    Unavailable::NoAnswer,
                    format!("connect timed out after {CONNECT_TIMEOUT:?}"),
                );
                None
            }
        }
    }

    /// An error as the caller gets it, without the secrets this server was given.
    fn told(&self, error: ServiceError) -> anyhow::Error {
        match self.redactor.is_armed() {
            true => anyhow::anyhow!(self.redactor.text(&error.to_string())),
            false => error.into(),
        }
    }

    fn unavailable(&self, reason: &str) -> anyhow::Error {
        anyhow::anyhow!("MCP server '{}' is unavailable: {reason}", self.name)
    }

    /// Drop the connection and schedule the next attempt. `detail` is told only of an agent's
    /// own server.
    fn disconnect(&self, state: &mut ServerState, reason: Unavailable, detail: String) {
        let reason = if self.private { reason.text().to_string() } else { self.redactor.text(&detail) };
        state.client = None;
        state.tools = None;
        state.failures += 1;
        let wait = RECONNECT_BASE
            .saturating_mul(1u32 << (state.failures - 1).min(16))
            .min(RECONNECT_MAX);
        state.retry_at = Some(Instant::now() + wait);
        tracing::warn!(
            server = %self.name,
            failures = state.failures,
            retry_in_secs = wait.as_secs(),
            "MCP server unavailable, its tools are left out until it reconnects: {reason}"
        );
        state.last_error = Some(reason);

        let me = self.me.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            if let Some(server) = me.upgrade() {
                server.warm_up();
            }
        });
    }
}

/// rmcp's connect errors carry the transport's full Rust type in brackets
/// (`Transport [rmcp::transport::worker::WorkerTransport<…>] error: …`), which a person can't
/// read and which overflows the status column. Drop the type, and name the one cause people
/// hit most: a remote server that wants credentials, which vizier cannot send yet.
fn describe_connect_error(raw: &str) -> String {
    if needs_authentication(raw) {
        return "the server requires authentication: add its key or token under Headers (OAuth sign-in isn't supported yet)".into();
    }
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for c in raw.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// rmcp says "Auth required" when the 401 carries `WWW-Authenticate`, and reports a bare one as
/// an unexpected response.
fn needs_authentication(raw: &str) -> bool {
    raw.contains("Auth required") || raw.contains("401 Unauthorized")
}

/// Errors that mean the connection itself is gone, as opposed to the server answering a call
/// with an error.
fn is_connection_error(e: &ServiceError) -> bool {
    matches!(
        e,
        ServiceError::TransportSend(_)
            | ServiceError::TransportClosed
            | ServiceError::Cancelled { .. }
    )
}

impl McpClientConfig {
    async fn connect(&self, handler: McpHandler) -> Result<McpClient> {
        match self {
            Self::Local { command, args, env } => {
                let command = Command::new(command).configure(|cmd| {
                    cmd.args(args).envs(env.clone().unwrap_or(HashMap::new()));
                    crate::process::no_window(cmd);
                });
                let transport = TokioChildProcess::new(command)?;
                Ok(handler.serve(transport).await?)
            }
            Self::Http { uri, headers } => {
                // Validated on save, so a header that still fails to parse is skipped, not fatal.
                let custom_headers: HashMap<HeaderName, HeaderValue> = headers
                    .iter()
                    .flatten()
                    .filter_map(|(k, v)| Some((HeaderName::from_bytes(k.trim().as_bytes()).ok()?, HeaderValue::from_str(v).ok()?)))
                    .collect();
                let config = StreamableHttpClientTransportConfig::with_uri(uri.as_str()).custom_headers(custom_headers);
                let transport = StreamableHttpClientTransport::from_config(config);
                Ok(handler.serve(transport).await?)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A remote server answers 401 to whatever it gets; the request it saw is returned.
    async fn first_request_to_a_401_server(config: impl FnOnce(String) -> McpClientConfig) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let uri = format!("http://{}/mcp", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 16 * 1024];
            let n = socket.read(&mut buf).await.unwrap();
            socket
                .write_all(b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                .await
                .unwrap();
            String::from_utf8_lossy(&buf[..n]).to_lowercase()
        });
        let handler = McpHandler {
            info: ClientConfig::new(ClientCapabilities::default(), Implementation::new("test", "0")),
            tools_stale: Arc::new(AtomicBool::new(false)),
        };
        let result = config(uri).connect(handler).await;
        let request = server.await.unwrap();
        let error = result.err().expect("a 401 must fail the connect").to_string();
        assert!(describe_connect_error(&error).starts_with("the server requires authentication"), "{error}");
        request
    }

    #[tokio::test]
    async fn configured_headers_are_sent_to_a_remote_server() {
        let request = first_request_to_a_401_server(|uri| McpClientConfig::Http {
            uri,
            headers: Some(HashMap::from([
                ("Authorization".to_string(), "Bearer t0ken".to_string()),
                ("X-API-Key".to_string(), "k3y".to_string()),
            ])),
        })
        .await;
        assert!(request.contains("authorization: bearer t0ken"), "{request}");
        assert!(request.contains("x-api-key: k3y"), "{request}");
    }

    /// What a failed call of `config` as a global server says, and its status.
    async fn private_failure(config: McpClientConfig) -> (String, String) {
        let server = McpServer::private("github".into(), config, &[]);
        let call = server.call("search".into(), Default::default()).await.expect_err("it is down").to_string();
        let crate::schema::IntegrationStatus::Unreachable { last_error } = server.status() else {
            panic!("{:?}", server.status());
        };
        (call, last_error)
    }

    #[tokio::test]
    async fn install_integrations_say_only_in_general_why_a_global_server_is_down() {
        let closed_port = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap()
        };
        let remote = McpClientConfig::Http { uri: format!("http://{closed_port}/mcp?key=s3cret"), headers: None };
        let local = McpClientConfig::Local {
            command: "no-such-command-s3cret".into(),
            args: vec!["--token=s3cret".into()],
            env: None,
        };
        for (config, reason) in [(remote, "it cannot be reached"), (local, "it could not be started")] {
            let (call, status) = private_failure(config).await;
            assert_eq!(call, format!("MCP server 'github' is unavailable: {reason}"));
            assert_eq!(status, reason);
        }

        let auth = "Send message error: Auth required, when send initialize request";
        let http = McpClientConfig::Http { uri: "http://x".into(), headers: None };
        assert_eq!(Unavailable::connecting(&http, auth), Unavailable::NeedsAuthentication);
    }

    #[tokio::test]
    async fn an_agents_own_server_keeps_its_detailed_error() {
        let config = McpClientConfig::Local { command: "no-such-command-here".into(), args: vec![], env: None };
        let error = McpServer::new("fs".into(), config, &[]).call("x".into(), Default::default()).await.err().unwrap();
        assert!(error.to_string().contains("connect failed: "), "{error}");
    }

    #[test]
    fn an_auth_failure_is_named() {
        let raw = "Send message error Transport [rmcp::transport::worker::WorkerTransport<rmcp::transport::streamable_http_client::StreamableHttpClientWorker<reqwest::Client>>] error: Auth required, when send initialize request";
        assert!(describe_connect_error(raw).starts_with("the server requires authentication"));
    }

    #[test]
    fn the_transport_type_is_dropped() {
        let raw = "Send message error Transport [a::B<c::D>] error: connection refused";
        assert_eq!(describe_connect_error(raw), "Send message error Transport error: connection refused");
        assert_eq!(describe_connect_error("plain"), "plain");
    }
}
