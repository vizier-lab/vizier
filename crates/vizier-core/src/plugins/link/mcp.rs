//! What a local and a remote plugin have in common: MCP with Vizier's own requests on top.

use std::{sync::Arc, time::Duration};

use rmcp::{
    ClientHandler, ErrorData, RoleClient, ServiceError, ServiceExt,
    model::{
        CallToolRequest, CallToolRequestParams, CallToolResult, CancelledNotificationParam, ClientCapabilities,
        ClientConfig, ClientRequest, ContentBlock, CustomNotification, CustomRequest, CustomResult, ErrorCode,
        Implementation, MetaObject, RequestMetaObject, ServerResult,
    },
    service::{NotificationContext, Peer, PeerRequestOptions, RequestContext, RunningService},
    transport::IntoTransport,
};
use serde_json::{Map, Value, json};
use tokio::sync::Notify;

use super::{Inbound, LinkError, META, PROTOCOL, PluginTool, Refusal, ToolAnswer};
use crate::schema::{VizierAttachment, VizierAttachmentContent};

#[derive(Clone)]
struct Handler {
    inbound: Arc<dyn Inbound>,
    tools_changed: Arc<Notify>,
}

impl ClientHandler for Handler {
    fn get_info(&self) -> ClientConfig {
        let version = json!({ "version": PROTOCOL });
        let mut capabilities = ClientCapabilities::default();
        capabilities.extensions =
            Some([(META.to_string(), version.as_object().cloned().unwrap_or_default())].into());
        ClientConfig::new(capabilities, Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")))
    }

    async fn on_tool_list_changed(&self, _: NotificationContext<RoleClient>) {
        self.tools_changed.notify_one();
    }

    async fn on_custom_request(
        &self,
        request: CustomRequest,
        _: RequestContext<RoleClient>,
    ) -> Result<CustomResult, ErrorData> {
        match self.inbound.asked(&request.method, request.params.unwrap_or_default()).await {
            Ok(answer) => Ok(CustomResult::new(answer)),
            Err(Refusal { kind, message }) => {
                Err(ErrorData::new(ErrorCode::INVALID_REQUEST, message, Some(json!({ "kind": kind }))))
            }
        }
    }

    async fn on_custom_notification(&self, notice: CustomNotification, _: NotificationContext<RoleClient>) {
        self.inbound.told(&notice.method, notice.params.unwrap_or_default()).await;
    }
}

/// Tells the plugin, when dropped before the answer came, that nobody waits for it.
struct Waiting {
    peer: Peer<RoleClient>,
    id: Option<rmcp::model::RequestId>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let (Some(id), Ok(runtime)) = (self.id.take(), tokio::runtime::Handle::try_current()) {
            let peer = self.peer.clone();
            runtime.spawn(async move {
                let _ = peer.notify_cancelled(CancelledNotificationParam::new(Some(id), None)).await;
            });
        }
    }
}

pub(super) struct Client {
    service: RunningService<RoleClient, Handler>,
    tools_changed: Arc<Notify>,
}

impl Client {
    pub(super) async fn connect<T, E, A>(transport: T, inbound: Arc<dyn Inbound>) -> Result<Self, String>
    where
        T: IntoTransport<RoleClient, E, A>,
        E: std::error::Error + Send + Sync + 'static,
    {
        let tools_changed = Arc::new(Notify::new());
        let handler = Handler { inbound, tools_changed: tools_changed.clone() };
        let service = handler.serve(transport).await.map_err(|e| e.to_string())?;
        Ok(Self { service, tools_changed })
    }

    pub(super) fn is_closed(&self) -> bool {
        self.service.is_closed() || self.service.is_transport_closed()
    }

    pub(super) fn end(&self) {
        self.service.cancellation_token().cancel();
    }

    pub(super) async fn tools_changed(&self) {
        self.tools_changed.notified().await;
    }

    pub(super) async fn tools(&self, timeout: Duration) -> Result<Vec<PluginTool>, LinkError> {
        let tools = tokio::time::timeout(timeout, self.service.list_all_tools())
            .await
            .map_err(|_| LinkError::TooLate)?
            .map_err(error)?;
        let value = |schema: &Map<String, Value>| Value::Object(schema.clone());
        Ok(tools
            .into_iter()
            .map(|tool| PluginTool {
                name: tool.name.into_owned(),
                description: tool.description.unwrap_or_default().into_owned(),
                input: value(&tool.input_schema),
                output: tool.output_schema.map(|schema| value(&schema)),
            })
            .collect())
    }

    async fn request(&self, request: ClientRequest, meta: Value, timeout: Duration) -> Result<ServerResult, LinkError> {
        let mut object = MetaObject::default();
        object.0.insert(META.to_string(), meta);
        let options = PeerRequestOptions::with_timeout(timeout).with_meta(RequestMetaObject(object));
        let handle = self.service.send_cancellable_request(request, options).await.map_err(error)?;
        let mut waiting = Waiting { peer: self.service.peer().clone(), id: Some(handle.id.clone()) };
        let answer = handle.await_response().await;
        // It answered, or was told already that it was too late.
        waiting.id = None;
        answer.map_err(error)
    }

    pub(super) async fn call_tool(
        &self,
        name: &str,
        input: Map<String, Value>,
        meta: Value,
        timeout: Duration,
    ) -> Result<ToolAnswer, LinkError> {
        let params = CallToolRequestParams::new(name.to_string()).with_arguments(input);
        match self.request(ClientRequest::CallToolRequest(CallToolRequest::new(params)), meta, timeout).await? {
            ServerResult::CallToolResult(result) => tool_answer(result),
            _ => Err(LinkError::Answered { message: "it answered with something that isn't a tool's result".into(), data: None }),
        }
    }

    pub(super) async fn ask(&self, method: &str, params: Value, meta: Value, timeout: Duration) -> Result<Value, LinkError> {
        let request = ClientRequest::CustomRequest(CustomRequest::new(method, Some(params)));
        let answer = self.request(request, meta, timeout).await?;
        match answer {
            ServerResult::CustomResult(result) => Ok(result.0),
            // An answer that happens to have the shape of one of MCP's own.
            other => serde_json::to_value(other).map_err(|e| LinkError::Answered { message: e.to_string(), data: None }),
        }
    }
}

fn error(e: ServiceError) -> LinkError {
    match e {
        ServiceError::McpError(e) => LinkError::Answered { message: e.message.into_owned(), data: e.data },
        ServiceError::Timeout { .. } => LinkError::TooLate,
        _ => LinkError::Closed("it stopped".into()),
    }
}

fn tool_answer(result: CallToolResult) -> Result<ToolAnswer, LinkError> {
    let (mut texts, mut images) = (vec![], vec![]);
    for block in result.content {
        match block {
            ContentBlock::Text(text) => texts.push(Value::String(text.text)),
            ContentBlock::Image(image) => images.push(VizierAttachment {
                filename: format!("{}.{}", uuid::Uuid::new_v4(), image.mime_type.trim_start_matches("image/")),
                content: VizierAttachmentContent::Base64(image.data),
            }),
            other => texts.push(serde_json::to_value(&other).unwrap_or_default()),
        }
    }
    if result.is_error == Some(true) {
        let message = texts.iter().map(|t| t.as_str().map_or_else(|| t.to_string(), str::to_string)).collect::<Vec<_>>();
        return Err(LinkError::Answered { message: message.join("\n"), data: result.structured_content });
    }
    let value = match (result.structured_content, texts.len()) {
        (Some(value), _) => value,
        (None, 1) => texts.remove(0),
        (None, _) => Value::Array(texts),
    };
    Ok(ToolAnswer { value, images })
}
