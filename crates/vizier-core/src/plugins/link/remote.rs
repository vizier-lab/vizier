//! A plugin that runs somewhere else, spoken to over streamable HTTP.

use std::{sync::Arc, time::Duration};

use rmcp::transport::{StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig};
use serde_json::{Map, Value};
use tokio::sync::Notify;

use super::{Inbound, LinkError, PluginLink, PluginTool, ToolAnswer, mcp::Client};

/// How often a connection nobody uses is looked at.
const LOOK: Duration = Duration::from_secs(30);

pub struct RemoteLink {
    client: Client,
    lost: Notify,
}

impl RemoteLink {
    pub async fn connect(url: &str, inbound: Arc<dyn Inbound>) -> Result<Self, String> {
        let transport = StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(url));
        Ok(Self { client: Client::connect(transport, inbound).await?, lost: Notify::new() })
    }

    /// A service that can't be reached is only noticed when it is spoken to.
    fn noticed<T>(&self, answer: Result<T, LinkError>) -> Result<T, LinkError> {
        if matches!(answer, Err(LinkError::Closed(_))) {
            self.lost.notify_one();
        }
        answer
    }
}

#[async_trait::async_trait]
impl PluginLink for RemoteLink {
    async fn tools(&self, timeout: Duration) -> Result<Vec<PluginTool>, LinkError> {
        self.noticed(self.client.tools(timeout).await)
    }

    async fn call_tool(&self, name: &str, input: Map<String, Value>, meta: Value, timeout: Duration) -> Result<ToolAnswer, LinkError> {
        self.noticed(self.client.call_tool(name, input, meta, timeout).await)
    }

    async fn ask(&self, method: &str, params: Value, meta: Value, timeout: Duration) -> Result<Value, LinkError> {
        self.noticed(self.client.ask(method, params, meta, timeout).await)
    }

    async fn tools_changed(&self) {
        self.client.tools_changed().await;
    }

    async fn closed(&self) -> String {
        while !self.client.is_closed() {
            tokio::select! {
                _ = self.lost.notified() => break,
                _ = tokio::time::sleep(LOOK) => {}
            }
        }
        "the connection to it was lost".into()
    }

    async fn stop(&self) {
        self.client.end();
    }
}
