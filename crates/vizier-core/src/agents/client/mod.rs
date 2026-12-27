//! Client tools: tools a WebSocket client declares on a request,
//! offered to that one turn's scripts and answered by the client that declared them.
//!
//! The declaration rides on the request ([`ClientBinding`], research R1), is resolved against
//! the agent's catalogue at turn start ([`ClientTools::resolve`], R4) and reaches scripts
//! through `ToolContext.client` rather than the router. Each call is saved to history
//! when it is made, its history uid being the call id, and goes straight to the declaring
//! connection.

use std::{sync::Arc, time::Duration};


use serde::{Deserialize, Serialize};
use tracing::Instrument;

use crate::{
    agents::tools::{
        CatalogueEntry, CategorySummary, ToolTarget, assign_names, client_category_name,
        execute_tool_span, record_tool_arguments, record_tool_result, with_ends_turn_notice,
    },
    llm::types::ToolDefinition,
    schema::{
        ClientCallOutcome, SessionHistoryContent, VizierAttachment, VizierAttachmentContent,
        VizierResponse, VizierResponseContent, VizierSession,
    },
    storage::{VizierStorage, client_call::ClientCallStorage, session_file::SessionFileStorage},
    transport::{SessionEvent, SessionFrame, VizierTransport},
    utils::get_mime_type,
};

pub mod connection;
pub mod files;
pub mod host;
pub mod relay;

/// The person's client tools as a per-turn source: offered
/// only while `ToolContext.client` is set, answered by the declaring connection.
pub struct ClientSource;

impl ClientSource {
    pub const ID: &'static str = "client";
}

#[async_trait::async_trait]
impl crate::agents::tools::turn_source::TurnToolSource for ClientSource {
    fn id(&self) -> &'static str {
        Self::ID
    }

    async fn entries(
        &self,
        _router: &crate::agents::tools::ToolRouter,
        ctx: &crate::agents::tools::ToolContext,
    ) -> Vec<CatalogueEntry> {
        ctx.client.as_ref().map(|client| client.catalogue().to_vec()).unwrap_or_default()
    }

    fn categories(
        &self,
        _router: &crate::agents::tools::ToolRouter,
        ctx: &crate::agents::tools::ToolContext,
    ) -> Vec<CategorySummary> {
        ctx.client.as_ref().map(|client| client.categories().to_vec()).unwrap_or_default()
    }

    fn output_schema(
        &self,
        ctx: &crate::agents::tools::ToolContext,
        name: &str,
    ) -> Option<serde_json::Value> {
        ctx.client
            .as_ref()
            .and_then(|client| client.declaration(name))
            .and_then(|declaration| declaration.output_schema.clone())
    }

    async fn call(
        &self,
        name: &str,
        arguments: String,
        ctx: &crate::agents::tools::ToolContext,
        env: &crate::agents::tools::turn_source::BridgeEnv<'_>,
    ) -> anyhow::Result<VizierResponse> {
        let Some(client) = ctx.client.clone() else {
            return Err(anyhow::anyhow!("{name} is no longer offered by this client"));
        };
        let arguments = serde_json::from_str(&arguments).map_err(anyhow::Error::from)?;
        let (id, result) = client.call(name, arguments, Some(&ctx.secret_redactor)).await;
        if let Ok(mut slot) = env.call_id.lock() {
            *slot = id;
        }
        // Images the client asked to be seen reach the model as `read_image_file`'s do.
        if let Ok(response) = &result {
            let seen = client.seen(&response.attachments);
            ctx.loaded_images.lock().await.extend(seen);
        }
        result
    }
}
pub mod declare;

pub use connection::{ClientAnswer, ClientConnection, ClientFile};
pub use relay::{ClientLink, RemoteConnection};
pub use declare::{ClientCategoryDeclaration, ClientToolDeclaration};

/// The protocol version `client_tools_resolved` announces.
pub const PROTOCOL_VERSION: u32 = 1;

/// A request's checked declarations and the connection that answers them.
///
/// The connection itself lives in the process that owns the socket; the binding names it
/// (`node` + `connection_id`) so the request stays serialisable. [`ClientConnections::get`]
/// turns the name back into the connection, and a miss reads as "closed".
#[derive(Clone, Serialize, Deserialize)]
pub struct ClientBinding {
    /// The node that owns the socket.
    pub node: String,
    pub connection_id: String,
    pub tools: Vec<ClientToolDeclaration>,
    pub categories: Vec<ClientCategoryDeclaration>,
}

impl std::fmt::Debug for ClientBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientBinding")
            .field("node", &self.node)
            .field("connection_id", &self.connection_id)
            .field("tools", &self.tools.len())
            .field("categories", &self.categories.len())
            .finish()
    }
}

/// The node name of a single-process server.
pub const LOCAL_NODE: &str = "local";

/// The open client sockets of this process, by connection id, and the node they belong to.
#[derive(Clone)]
pub struct ClientConnections {
    inner: Arc<std::sync::Mutex<std::collections::HashMap<String, Arc<ClientConnection>>>>,
    /// Stamped on every binding, so a turn on another node knows where to reach the socket.
    node: Arc<str>,
}

impl Default for ClientConnections {
    fn default() -> Self {
        Self::for_node(LOCAL_NODE)
    }
}

impl ClientConnections {
    /// The sockets of a single-process server.
    pub fn new() -> Self {
        Self::default()
    }

    /// The sockets of the node named `node`.
    pub fn for_node(node: &str) -> Self {
        Self { inner: Default::default(), node: Arc::from(node) }
    }

    /// The node these sockets belong to.
    pub fn node(&self) -> &str {
        &self.node
    }

    fn map(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, Arc<ClientConnection>>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Remember `connection`; closed ones are dropped on the way, so a socket whose owner
    /// forgot to call `remove` cannot accumulate.
    pub fn register(&self, connection: &Arc<ClientConnection>) -> String {
        let mut map = self.map();
        map.retain(|_, c| c.is_open());
        map.insert(connection.id.clone(), connection.clone());
        connection.id.clone()
    }

    /// The connection with this id on this node, if it is still there. `None` means "not here"
    /// and is treated as closed.
    pub fn get(&self, id: &str) -> Option<Arc<ClientConnection>> {
        self.map().get(id).cloned()
    }

    pub fn remove(&self, id: &str) {
        self.map().remove(id);
    }

    /// A binding to `connection` for these declarations.
    pub fn bind(
        &self,
        connection: &Arc<ClientConnection>,
        tools: Vec<ClientToolDeclaration>,
        categories: Vec<ClientCategoryDeclaration>,
    ) -> ClientBinding {
        ClientBinding {
            node: self.node.to_string(),
            connection_id: self.register(connection),
            tools,
            categories,
        }
    }
}

/// One call as the protocol's `client_tool_call` frame carries it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ClientCallFrame {
    pub call_id: String,
    pub name: String,
    pub category: String,
    pub tool: String,
    pub arguments: serde_json::Value,
}

impl ClientCallFrame {
    /// The frame, with `answer` saying whether the receiving socket is the one to answer.
    pub fn wire(&self, answer: bool) -> serde_json::Value {
        self.frame(answer, false, false)
    }

    /// [`ClientCallFrame::wire`] for a call that waited for a client to connect (`deferred`), or
    /// is made for a message from another device (`lent`).
    pub fn frame(&self, answer: bool, deferred: bool, lent: bool) -> serde_json::Value {
        crate::transport::frames::ServerFrame::ClientToolCall(crate::transport::frames::ClientToolCall {
            call: self.clone(),
            answer,
            deferred,
            lent,
        })
        .to_value()
    }
}

/// One connection's tools for a turn.
pub struct Offer {
    pub binding: ClientBinding,
    pub link: ClientLink,
    /// From the conversation's host, not from the connection that sent the message.
    pub lent: bool,
}

struct ClientEntry {
    name: String,
    category_name: String,
    declaration: ClientToolDeclaration,
    /// The connection that answers it.
    link: ClientLink,
    lent: bool,
}

/// One turn's resolved client tools.
pub struct ClientTools {
    entries: Vec<ClientEntry>,
    catalogue: Vec<CatalogueEntry>,
    categories: Vec<CategorySummary>,
    session: VizierSession,
    storage: Arc<VizierStorage>,
    transport: VizierTransport,
    /// The files this turn's answers named, by file id.
    files: std::sync::Mutex<std::collections::HashMap<String, ClientFile>>,
}

impl ClientEntry {
    /// A lent call never waits for the host to return: it would act long after the person asked.
    fn may_defer(&self) -> bool {
        self.declaration.deferrable && !self.lent
    }
}

const HOST_OFFLINE: &str =
    "host_offline: the person's computer, which lends this tool, is not connected; nothing was done";
const HOST_LOST: &str = "host_lost: the person's computer went offline during this call; it may or may not have been done; look before trying again";

const UPLOAD_URL: &str = "/api/v1/files/";
const DESCRIPTION_PREFIX: &str = "(Provided by the person's client.) ";
const DEFERRABLE_PREFIX: &str = "(Provided by the person's client. If no client is connected, the call is kept and runs when one reconnects; you then get {\"status\": \"deferred\"} instead of a result.) ";
/// How long a reconnected client has to answer a deferred call.
const DEFERRED_ANSWER_LIMIT: Duration = Duration::from_secs(declare::DEFAULT_TIMEOUT_SECS);
const CATEGORY_LABEL: &str = "(provided by the person's client)";
const DEFAULT_CATEGORY_DESCRIPTION: &str = "Tools provided by the person's client";

impl ClientTools {
    /// Name the offered tools against the agent's `catalogue`, the way MCP tools are named:
    /// a category clashing with a built-in one or with `reserved` gets `_client`, every name
    /// already in the catalogue is taken first, and collisions get `_2`, `_3`, ….
    ///
    /// Earlier offers are named first, and a lent tool the sender has itself is left out.
    pub fn resolve(
        offers: &[Offer],
        catalogue: &[CatalogueEntry],
        reserved: &[String],
        session: VizierSession,
        storage: Arc<VizierStorage>,
        transport: VizierTransport,
    ) -> Arc<Self> {
        let mut offered: Vec<(&Offer, &ClientToolDeclaration)> = vec![];
        for offer in offers {
            for tool in &offer.binding.tools {
                let same = |(_, other): &(&Offer, &ClientToolDeclaration)| {
                    other.category() == tool.category() && other.name == tool.name
                };
                if !(offer.lent && offered.iter().any(same)) {
                    offered.push((offer, tool));
                }
            }
        }
        let category_names: Vec<String> = offered
            .iter()
            .map(|(_, tool)| client_category_name(tool.category(), reserved))
            .collect();
        let taken: Vec<&str> = catalogue.iter().map(|entry| entry.name.as_str()).collect();
        let pairs: Vec<(&str, &str)> = offered
            .iter()
            .zip(&category_names)
            .map(|((_, tool), category)| (category.as_str(), tool.name.as_str()))
            .collect();
        let names = assign_names(&taken, &pairs);

        let entries: Vec<ClientEntry> = offered
            .iter()
            .zip(category_names)
            .zip(names)
            .map(|(((offer, declaration), category_name), name)| ClientEntry {
                name,
                category_name,
                declaration: (*declaration).clone(),
                link: offer.link.clone(),
                lent: offer.lent,
            })
            .collect();

        let catalogue = entries
            .iter()
            .map(|entry| CatalogueEntry {
                name: entry.name.clone(),
                category: entry.category_name.clone(),
                target: ToolTarget::Turn { source: ClientSource::ID },
                definition: ToolDefinition {
                    name: entry.name.clone(),
                    description: with_ends_turn_notice(
                        format!(
                            "{}{}",
                            if entry.may_defer() {
                                DEFERRABLE_PREFIX
                            } else {
                                DESCRIPTION_PREFIX
                            },
                            entry.declaration.description
                        ),
                        entry.declaration.ends_turn,
                    ),
                    parameters: entry.declaration.input_schema.clone(),
                },
                ends_turn: entry.declaration.ends_turn,
            })
            .collect();

        // One line per category, in the order its first tool was declared. Two declared
        // categories can land on one name (`memory` and `memory_client`); the first wins.
        let mut categories: Vec<CategorySummary> = vec![];
        for entry in &entries {
            if categories.iter().any(|c| c.name == entry.category_name) {
                continue;
            }
            let description = offers
                .iter()
                .filter(|offer| offer.lent == entry.lent)
                .flat_map(|offer| &offer.binding.categories)
                .find(|c| c.name == entry.declaration.category())
                .and_then(|c| c.description.clone())
                .filter(|d| !d.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_CATEGORY_DESCRIPTION.to_string());
            categories.push(CategorySummary {
                name: entry.category_name.clone(),
                description: format!("{CATEGORY_LABEL} {description}"),
            });
        }

        Arc::new(Self {
            entries,
            catalogue,
            categories,
            session,
            storage,
            transport,
            files: Default::default(),
        })
    }

    /// The file behind a tool attachment this client's answer named, if it is one.
    pub fn handed(&self, attachment: &VizierAttachment) -> Option<ClientFile> {
        let VizierAttachmentContent::Local(url) = &attachment.content else {
            return None;
        };
        let id = url.strip_prefix(UPLOAD_URL)?;
        self.files.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }

    /// The attachments the client asked the model to see. Only images can be shown.
    fn seen(&self, attachments: &[VizierAttachment]) -> Vec<VizierAttachment> {
        attachments
            .iter()
            .filter(|attachment| {
                self.handed(attachment).is_some_and(|file| file.see)
                    && get_mime_type(&attachment.filename).starts_with("image/")
            })
            .cloned()
            .collect()
    }

    /// The answer's files as the tool's attachments.
    fn attach(&self, files: Vec<ClientFile>) -> Vec<VizierAttachment> {
        let mut held = self.files.lock().unwrap_or_else(|e| e.into_inner());
        files
            .into_iter()
            .map(|file| {
                let attachment = VizierAttachment {
                    filename: file.filename.clone(),
                    content: VizierAttachmentContent::Local(format!("{UPLOAD_URL}{}", file.file_id)),
                };
                held.insert(file.file_id.clone(), file);
                attachment
            })
            .collect()
    }

    pub fn catalogue(&self) -> &[CatalogueEntry] {
        &self.catalogue
    }

    pub fn categories(&self) -> &[CategorySummary] {
        &self.categories
    }

    /// The declaration behind a catalogue name, for its output schema.
    pub fn declaration(&self, name: &str) -> Option<&ClientToolDeclaration> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| &entry.declaration)
    }

    /// The names the agent calls these tools by.
    pub fn names(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.name.clone()).collect()
    }

    /// The `client_tools_resolved` frame for one connection: the tools it declared.
    pub fn resolved_frame(&self, connection_id: &str) -> serde_json::Value {
        use crate::transport::frames::{ResolvedClientTool, ServerFrame};
        let tools = self
            .entries
            .iter()
            .filter(|entry| entry.link.id() == connection_id)
            .map(|entry| ResolvedClientTool {
                category: entry.declaration.category().to_string(),
                tool: entry.declaration.name.clone(),
                category_name: entry.category_name.clone(),
                name: entry.name.clone(),
                ends_turn: entry.declaration.ends_turn,
            })
            .collect();
        ServerFrame::ClientToolsResolved { protocol: PROTOCOL_VERSION, tools }.to_value()
    }

    /// Tell each declaring connection its tools' final names, before the model runs.
    pub async fn announce(&self) {
        let mut told: Vec<&str> = vec![];
        for link in self.entries.iter().map(|entry| &entry.link) {
            if !told.contains(&link.id()) {
                told.push(link.id());
                link.send(self.resolved_frame(link.id())).await;
            }
        }
    }

    /// Call `name` on the client and wait for its answer. A disconnect, a
    /// timeout or the client's own error comes back as `Err`, which a script can catch; if
    /// the call is dropped first (the turn aborted, the script's time ran out), it is
    /// recorded as cancelled and the client told.
    ///
    /// The call id comes back with the result (`None` only for a name this turn doesn't
    /// have), so the caller can refer to the stored call instead of storing it again.
    pub async fn call(
        &self,
        name: &str,
        arguments: serde_json::Value,
        redactor: Option<&crate::secrets::SecretRedactor>,
    ) -> (Option<String>, anyhow::Result<VizierResponse>) {
        let span = execute_tool_span(name, None);
        if self
            .entries
            .iter()
            .any(|entry| entry.name == name && entry.declaration.ends_turn)
        {
            span.record("vizier.tool.ends_turn", true);
        }
        let recorded = arguments.to_string();
        let (call_id, result) = self
            .round_trip(name, arguments)
            .instrument(span.clone())
            .await;
        record_tool_arguments(&span, &recorded, redactor);
        record_tool_result(&span, &result, redactor);
        (call_id, result)
    }

    async fn round_trip(
        &self,
        name: &str,
        arguments: serde_json::Value,
    ) -> (Option<String>, anyhow::Result<VizierResponse>) {
        let Some(entry) = self.entries.iter().find(|entry| entry.name == name) else {
            return (None, Err(anyhow::anyhow!("{name} not found")));
        };

        let call = ClientCallFrame {
            call_id: String::new(),
            name: entry.name.clone(),
            category: entry.declaration.category().to_string(),
            tool: entry.declaration.name.clone(),
            arguments,
        };

        // Saved now, not with the turn's other entries, so the call survives a failed or
        // aborted turn and has a stable id for saved state and client events.
        let saved = crate::storage::history::save_with_busy_retry(
            &self.storage,
            &self.session,
            SessionHistoryContent::ClientToolCall {
                name: call.name.clone(),
                category: call.category.clone(),
                tool: call.tool.clone(),
                arguments: call.arguments.clone(),
                outcome: None,
                state: None,
            },
        )
        .await;
        let call_id = match saved {
            Ok(uid) => {
                if let Err(e) = self.storage.open_client_call(&uid, &self.session).await {
                    tracing::warn!(call_id = %uid, "failed to record client tool call: {e}");
                }
                uid
            }
            Err(e) => {
                let uid = uuid::Uuid::new_v4().to_string();
                tracing::warn!(call_id = %uid, "failed to save client tool call to history, calling anyway: {e}");
                uid
            }
        };
        let call = ClientCallFrame {
            call_id: call_id.clone(),
            ..call
        };

        let mut pending = PendingCall {
            connection: entry.link.clone(),
            storage: self.storage.clone(),
            transport: self.transport.clone(),
            session: self.session.clone(),
            call_id: call_id.clone(),
            done: false,
        };

        let mut files = vec![];
        let display = SessionEvent {
            session: self.session.clone(),
            frame: SessionFrame::ClientToolCall {
                connection_id: entry.link.id().to_string(),
                call: call.clone(),
            },
        };
        let limit = entry.declaration.timeout();
        let frame = call.frame(true, false, entry.lent);
        let ended = entry
            .link
            .call(&call_id, frame, limit, entry.lent, || self.transport.publish_session_event(display))
            .await;
        // Whether the client may have acted: the agent must look before it tries again.
        let sent = !matches!(ended, relay::CallEnd::Unreachable);
        let outcome = match ended {
            relay::CallEnd::Unreachable => ClientCallOutcome::Disconnected,
            relay::CallEnd::Answered(ClientAnswer::Ok { result, files: named }) => {
                files = named;
                ClientCallOutcome::Ok { result }
            }
            relay::CallEnd::Answered(ClientAnswer::Err(message)) => ClientCallOutcome::Error { message },
            relay::CallEnd::Answered(ClientAnswer::Disconnected) => ClientCallOutcome::Disconnected,
            relay::CallEnd::TimedOut => ClientCallOutcome::Timeout,
        };
        pending.done = true;

        // A deferrable tool's call outlives the connection that should have answered it: it
        // waits for a client to reconnect, and the script is told so.
        if outcome == ClientCallOutcome::Disconnected && entry.may_defer() {
            self.defer(&call_id).await;
            let response = serde_json::json!({
                "status": "deferred",
                "call_id": call_id,
                "message": "The person's client is not connected. This call will run the next time a client opens this conversation; its result will not be reported back to you.",
            });
            return (
                Some(call_id),
                Ok(VizierResponse {
                    timestamp: crate::time::now(),
                    content: VizierResponseContent::ToolResponse { response },
                    ..Default::default()
                }),
            );
        }

        finish(
            &self.storage,
            &self.transport,
            &self.session,
            &call_id,
            &outcome,
        )
        .await;

        let result = match outcome {
            ClientCallOutcome::Ok { result } => Ok(VizierResponse {
                timestamp: crate::time::now(),
                content: VizierResponseContent::ToolResponse { response: result },
                attachments: self.attach(files),
                ..Default::default()
            }),
            ClientCallOutcome::Error { message } => Err(anyhow::anyhow!(message)),
            ClientCallOutcome::Timeout => Err(anyhow::anyhow!(
                "timeout: the client did not answer within {}s",
                entry.declaration.timeout().as_secs()
            )),
            _ if entry.lent && !sent => Err(anyhow::anyhow!(HOST_OFFLINE)),
            _ if entry.lent => Err(anyhow::anyhow!(HOST_LOST)),
            _ => Err(anyhow::anyhow!(
                "client_disconnected: the client that provides this tool is no longer connected"
            )),
        };
        (Some(call_id), result)
    }
}

impl ClientTools {
    async fn defer(&self, call_id: &str) {
        if let Err(e) = self.storage.defer_client_call(call_id).await {
            tracing::warn!(
                call_id,
                "failed to record client tool call as deferred: {e}"
            );
        }
        for frame in [
            SessionFrame::ClientCallOutcome {
                call_id: call_id.to_string(),
                outcome: ClientCallOutcome::Deferred,
            },
            // Any socket already open on the session (another tab) picks it up at once.
            SessionFrame::ClientCallDeferred {
                call_id: call_id.to_string(),
            },
        ] {
            self.transport.publish_session_event(SessionEvent {
                session: self.session.clone(),
                frame,
            });
        }
    }
}

/// How long a delivery claim is held before it lapses: a gateway that dies mid-delivery
/// must not keep the call for ever. Longer than [`DEFERRED_ANSWER_LIMIT`], so a delivery
/// waiting for an answer is never taken over.
const CLAIM_TIMEOUT: chrono::Duration = chrono::Duration::seconds(120);

/// Deliver one deferred call to `connection` and record its answer. Does
/// nothing if another gateway is delivering it, or it is no longer a deferred call of
/// `session`. A connection that closes before answering leaves it deferred for the next one.
pub async fn deliver_deferred(
    storage: &VizierStorage,
    transport: &VizierTransport,
    session: &VizierSession,
    connection: &ClientConnection,
    call_id: &str,
) {
    // The claim is a lease on the stored row:
    // one conditional update, so exactly one gateway's statement changes the row and
    // exactly one of them delivers the call.
    let claimant = connection.id.clone();
    match storage.claim_client_call(call_id, &claimant, CLAIM_TIMEOUT).await {
        Ok(true) => {}
        // Another gateway is delivering it.
        Ok(false) => return,
        Err(e) => {
            tracing::warn!(call_id, "failed to claim the deferred client tool call: {e}");
            return;
        }
    }
    deliver_claimed(storage, transport, session, connection, call_id).await;
    // The delivery is over: the claim is free again, whether the call was answered or not.
    if let Err(e) = storage.release_client_call_claim(call_id, &claimant).await {
        tracing::warn!(
            call_id,
            "failed to release the deferred client tool call claim: {e}"
        );
    }
}

/// A deferred call's files still join the conversation, though no turn is waiting for them.
async fn keep_files(storage: &VizierStorage, session: &VizierSession, files: Vec<ClientFile>) {
    for file in files {
        let mime_type = get_mime_type(&file.filename);
        if let Err(e) = storage
            .add_session_file(session, &file.filename, &mime_type, file.size, &file.file_id)
            .await
        {
            tracing::warn!(file = %file.filename, "could not keep a deferred call's file: {e}");
        }
    }
}

/// Deliver a call whose claim is already taken, and record its answer. The caller gives
/// the claim back when this returns.
async fn deliver_claimed(
    storage: &VizierStorage,
    transport: &VizierTransport,
    session: &VizierSession,
    connection: &ClientConnection,
    call_id: &str,
) {
    use crate::storage::reaction::ReactionStorage;

    let entry = match storage.get_history_entry(call_id).await {
        Ok(Some(entry)) if &entry.vizier_session == session => entry,
        Ok(_) => return,
        Err(e) => {
            tracing::warn!(call_id, "failed to read deferred client tool call: {e}");
            return;
        }
    };
    let SessionHistoryContent::ClientToolCall {
        name,
        category,
        tool,
        arguments,
        outcome: Some(ClientCallOutcome::Deferred),
        ..
    } = entry.content
    else {
        return;
    };
    let Some(answer) = connection.register(call_id) else {
        return;
    };

    let call = ClientCallFrame {
        call_id: call_id.to_string(),
        name,
        category,
        tool,
        arguments,
    };
    connection.send(call.frame(true, true, false));

    let outcome = match tokio::time::timeout(DEFERRED_ANSWER_LIMIT, answer).await {
        Ok(Ok(ClientAnswer::Ok { result, files })) => {
            keep_files(storage, session, files).await;
            ClientCallOutcome::Ok { result }
        }
        Ok(Ok(ClientAnswer::Err(message))) => ClientCallOutcome::Error { message },
        // Still deferred: the next connection gets it.
        Ok(Ok(ClientAnswer::Disconnected)) | Ok(Err(_)) => return,
        Err(_) => {
            connection.cancel(call_id);
            ClientCallOutcome::Timeout
        }
    };
    finish(storage, transport, session, call_id, &outcome).await;
}

/// Record a call's outcome and tell every socket on the session.
async fn finish(
    storage: &VizierStorage,
    transport: &VizierTransport,
    session: &VizierSession,
    call_id: &str,
    outcome: &ClientCallOutcome,
) {
    let publish = match storage.finish_client_call(call_id, outcome).await {
        Ok(applied) => applied,
        Err(e) => {
            tracing::warn!(call_id, "failed to record client tool call outcome: {e}");
            true
        }
    };
    if publish {
        transport.publish_session_event(SessionEvent {
            session: session.clone(),
            frame: SessionFrame::ClientCallOutcome {
                call_id: call_id.to_string(),
                outcome: outcome.clone(),
            },
        });
    }
}

/// Ends a call abandoned before its outcome: the turn was aborted, or the script running it
/// was cut off, dropping the future that awaited the answer.
struct PendingCall {
    connection: ClientLink,
    storage: Arc<VizierStorage>,
    transport: VizierTransport,
    session: VizierSession,
    call_id: String,
    done: bool,
}

impl Drop for PendingCall {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        self.connection.cancel(&self.call_id);
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (storage, transport, session, call_id) = (
            self.storage.clone(),
            self.transport.clone(),
            self.session.clone(),
            std::mem::take(&mut self.call_id),
        );
        runtime.spawn(async move {
            finish(
                &storage,
                &transport,
                &session,
                &call_id,
                &ClientCallOutcome::Cancelled,
            )
            .await;
        });
    }
}

/// How long a dropped call's cancellation write may take to land, for tests.
#[cfg(test)]
const SETTLE: Duration = Duration::from_millis(200);

#[cfg(test)]
pub(crate) fn test_storage() -> Arc<VizierStorage> {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    crate::storage::sqlite::init_history_schema(&conn).unwrap();
    crate::storage::sqlite::init_reaction_schema(&conn).unwrap();
    crate::storage::sqlite::init_client_call_schema(&conn).unwrap();
    Arc::new(VizierStorage::new(crate::storage::sqlite::SqlStorage::new(
        crate::storage::sql::SqlStore::sqlite(conn),
    )))
}

#[cfg(test)]
impl ClientTools {
    /// One declared tool, resolved against `catalogue`, on a test connection.
    pub fn for_tests(
        catalogue: &[CatalogueEntry],
        reserved: &[String],
        category: &str,
        tool: &str,
    ) -> Arc<Self> {
        let (connection, _rx) = ClientConnection::for_tests();
        let binding = ClientBinding {
            node: LOCAL_NODE.into(),
            connection_id: connection.id.clone(),
            tools: vec![ClientToolDeclaration {
                name: tool.into(),
                category: Some(category.into()),
                description: "test tool".into(),
                input_schema: serde_json::json!({ "type": "object" }),
                output_schema: None,
                timeout_secs: None,
                deferrable: false,
                ends_turn: false,
            }],
            categories: vec![],
        };
        Self::resolve(
            &[Offer { binding, link: connection.into(), lent: false }],
            catalogue,
            reserved,
            VizierSession("a".into(), crate::schema::VizierChannelId::System, None),
            test_storage(),
            VizierTransport::new(),
        )
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::sync::mpsc;

    use super::*;
    use crate::{schema::VizierChannelId, storage::history::HistoryStorage};

    fn declaration(name: &str, category: Option<&str>) -> ClientToolDeclaration {
        ClientToolDeclaration {
            name: name.into(),
            category: category.map(str::to_string),
            description: format!("{name} does a thing"),
            input_schema: json!({ "type": "object" }),
            output_schema: None,
            timeout_secs: None,
            deferrable: false,
            ends_turn: false,
        }
    }

    fn native(name: &str, category: &str) -> CatalogueEntry {
        CatalogueEntry {
            name: name.into(),
            category: category.into(),
            target: ToolTarget::Native(name.into()),
            definition: ToolDefinition {
                name: name.into(),
                description: String::new(),
                parameters: json!({}),
            },
            ends_turn: false,
        }
    }

    fn session() -> VizierSession {
        VizierSession(
            "agent-1".into(),
            VizierChannelId::HTTP("alice".into(), "webui".into()),
            Some("t".into()),
        )
    }

    struct Setup {
        tools: Arc<ClientTools>,
        connection: Arc<ClientConnection>,
        rx: mpsc::Receiver<serde_json::Value>,
        storage: Arc<VizierStorage>,
        transport: VizierTransport,
    }

    fn setup(
        declarations: Vec<ClientToolDeclaration>,
        categories: Vec<ClientCategoryDeclaration>,
    ) -> Setup {
        let (connection, rx) = ClientConnection::for_tests();
        let storage = test_storage();
        let transport = VizierTransport::new();
        let binding = ClientBinding {
            node: "local".into(),
            connection_id: connection.id.clone(),
            tools: declarations,
            categories,
        };
        let tools = ClientTools::resolve(
            &[Offer { binding, link: connection.clone().into(), lent: false }],
            &[
                native("memory_search", "memory"),
                native("github_create_issue", "github"),
            ],
            &["github".to_string()],
            session(),
            storage.clone(),
            transport.clone(),
        );
        Setup {
            tools,
            connection,
            rx,
            storage,
            transport,
        }
    }

    fn resolved(setup: &Setup) -> Vec<(String, String)> {
        setup.tools.resolved_frame(&setup.connection.id)["client_tools_resolved"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["category_name"].as_str().unwrap().into(),
                    t["name"].as_str().unwrap().into(),
                )
            })
            .collect()
    }

    #[test]
    fn names_follow_the_category_rules() {
        let s = setup(
            vec![
                declaration("echo", None),
                declaration("search", Some("memory")),
                declaration("create_issue", Some("github")),
                declaration("pick_color", Some("palette")),
            ],
            vec![ClientCategoryDeclaration {
                name: "palette".into(),
                description: Some("Colour pickers".into()),
            }],
        );
        assert_eq!(
            resolved(&s),
            [
                ("client".to_string(), "client_echo".to_string()),
                ("memory_client".into(), "memory_client_search".into()),
                ("github_client".into(), "github_client_create_issue".into()),
                ("palette".into(), "palette_pick_color".into()),
            ]
        );
        assert_eq!(
            s.tools.resolved_frame(&s.connection.id)["client_tools_resolved"]["protocol"],
            1
        );

        let lines: Vec<(String, String)> = s
            .tools
            .categories()
            .iter()
            .map(|c| (c.name.clone(), c.description.clone()))
            .collect();
        assert_eq!(
            lines[0],
            (
                "client".into(),
                "(provided by the person's client) Tools provided by the person's client".into()
            )
        );
        assert_eq!(
            lines[3],
            (
                "palette".into(),
                "(provided by the person's client) Colour pickers".into()
            )
        );

        let described = &s.tools.catalogue()[3].definition.description;
        assert_eq!(
            described,
            "(Provided by the person's client.) pick_color does a thing"
        );
    }

    #[test]
    fn a_name_already_taken_gets_a_number() {
        // `memory_client_search` would be free, so take it in the catalogue too.
        let (connection, _rx) = ClientConnection::for_tests();
        let binding = ClientBinding {
            node: "local".into(),
            connection_id: connection.id.clone(),
            tools: vec![declaration("b_c", Some("a")), declaration("c", Some("a_b"))],
            categories: vec![],
        };
        let tools = ClientTools::resolve(
            &[Offer { binding, link: connection.clone().into(), lent: false }],
            &[native("a_b_c", "x")],
            &[],
            session(),
            test_storage(),
            VizierTransport::new(),
        );
        let names: Vec<&str> = tools.catalogue().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a_b_c_2", "a_b_c_3"]);
    }

    #[test]
    fn the_same_declaration_resolves_the_same_way() {
        let make = || {
            setup(
                vec![
                    declaration("echo", None),
                    declaration("pick", Some("palette")),
                ],
                vec![],
            )
        };
        let (a, b) = (make(), make());
        assert_eq!(a.tools.resolved_frame(&a.connection.id), b.tools.resolved_frame(&b.connection.id));
        assert_eq!(a.tools.categories(), b.tools.categories());
    }

    async fn outcome_of(storage: &VizierStorage, uid: &str) -> Option<ClientCallOutcome> {
        let history = storage
            .list_session_history(session(), None, None, None)
            .await
            .unwrap();
        history
            .into_iter()
            .find(|e| e.uid == uid)
            .and_then(|e| match e.content {
                SessionHistoryContent::ClientToolCall { outcome, .. } => outcome,
                _ => None,
            })
    }

    async fn next_call(rx: &mut mpsc::Receiver<serde_json::Value>) -> serde_json::Value {
        loop {
            let frame = rx.recv().await.unwrap();
            if frame.get("client_tool_call").is_some() {
                return frame["client_tool_call"].clone();
            }
        }
    }

    #[tokio::test]
    async fn an_answered_call_returns_the_result() {
        let mut s = setup(vec![declaration("pick", Some("palette"))], vec![]);
        let mut events = s.transport.subscribe_session_events();
        let tools = s.tools.clone();
        let call = tokio::spawn(async move {
            tools
                .call("palette_pick", json!({ "prompt": "x" }), None)
                .await
                .1
        });

        let frame = next_call(&mut s.rx).await;
        assert_eq!(frame["answer"], true);
        assert_eq!(frame["tool"], "pick");
        assert_eq!(frame["arguments"]["prompt"], "x");
        let id = frame["call_id"].as_str().unwrap().to_string();
        assert!(
            s.connection
                .answer(&id, ClientAnswer::ok(json!({ "hex": "#3366ff" })))
        );

        let response = call.await.unwrap().unwrap();
        assert!(
            matches!(response.content, VizierResponseContent::ToolResponse { ref response } if response["hex"] == "#3366ff")
        );
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Ok {
                result: json!({ "hex": "#3366ff" })
            })
        );
        // The display copy went out, then the outcome.
        assert!(matches!(
            events.recv().await.unwrap().frame,
            SessionFrame::ClientToolCall { .. }
        ));
        assert!(matches!(
            events.recv().await.unwrap().frame,
            SessionFrame::ClientCallOutcome { .. }
        ));
    }

    #[tokio::test]
    async fn a_client_error_is_an_error() {
        let mut s = setup(vec![declaration("pick", None)], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await.1 });
        let id = next_call(&mut s.rx).await["call_id"]
            .as_str()
            .unwrap()
            .to_string();
        s.connection.answer(&id, ClientAnswer::Err("closed".into()));
        assert_eq!(call.await.unwrap().unwrap_err().to_string(), "closed");
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Error {
                message: "closed".into()
            })
        );
    }

    #[tokio::test]
    async fn closing_the_connection_mid_call_disconnects_it() {
        let mut s = setup(vec![declaration("pick", None)], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await.1 });
        let id = next_call(&mut s.rx).await["call_id"]
            .as_str()
            .unwrap()
            .to_string();
        s.connection.close();
        let err = call.await.unwrap().unwrap_err().to_string();
        assert!(err.starts_with("client_disconnected"), "{err}");
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Disconnected)
        );
    }

    #[tokio::test]
    async fn an_unanswered_call_times_out_and_is_cancelled() {
        let mut timed = declaration("pick", None);
        timed.timeout_secs = Some(1);
        let mut s = setup(vec![timed], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await.1 });
        let id = next_call(&mut s.rx).await["call_id"]
            .as_str()
            .unwrap()
            .to_string();

        let err = call.await.unwrap().unwrap_err().to_string();
        assert!(err.starts_with("timeout"), "{err}");
        let cancelled = s.rx.recv().await.unwrap();
        assert_eq!(cancelled["client_tool_cancelled"]["call_id"], id.as_str());
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Timeout)
        );
        // A late answer is not pending.
        assert!(!s.connection.answer(&id, ClientAnswer::ok(json!(1))));
    }

    #[tokio::test]
    async fn a_dropped_call_is_cancelled() {
        let mut s = setup(vec![declaration("pick", None)], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await.1 });
        let id = next_call(&mut s.rx).await["call_id"]
            .as_str()
            .unwrap()
            .to_string();

        call.abort();
        let _ = call.await;
        let cancelled = s.rx.recv().await.unwrap();
        assert_eq!(cancelled["client_tool_cancelled"]["call_id"], id.as_str());
        tokio::time::sleep(SETTLE).await;
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Cancelled)
        );
        assert!(!s.connection.answer(&id, ClientAnswer::ok(json!(1))));
    }

    fn deferrable(name: &str) -> ClientToolDeclaration {
        ClientToolDeclaration {
            deferrable: true,
            ..declaration(name, None)
        }
    }

    #[tokio::test]
    async fn a_deferrable_call_without_a_client_is_deferred_then_delivered() {
        let s = setup(vec![deferrable("pick")], vec![]);
        assert!(
            s.tools.catalogue()[0]
                .definition
                .description
                .contains("deferred")
        );
        let mut events = s.transport.subscribe_session_events();
        s.connection.close();

        let (call_id, result) = s
            .tools
            .call("client_pick", json!({ "prompt": "x" }), None)
            .await;
        let call_id = call_id.unwrap();
        let response = result.unwrap();
        assert!(
            matches!(response.content, VizierResponseContent::ToolResponse { ref response } if response["status"] == "deferred")
        );
        assert_eq!(
            outcome_of(&s.storage, &call_id).await,
            Some(ClientCallOutcome::Deferred)
        );
        assert!(matches!(
            events.recv().await.unwrap().frame,
            SessionFrame::ClientCallOutcome {
                outcome: ClientCallOutcome::Deferred,
                ..
            }
        ));
        assert!(matches!(
            events.recv().await.unwrap().frame,
            SessionFrame::ClientCallDeferred { .. }
        ));
        assert_eq!(
            s.storage.deferred_client_calls(&session()).await.unwrap(),
            std::slice::from_ref(&call_id)
        );

        // A connection that drops before answering leaves it deferred.
        let (dropped, mut dropped_rx) = ClientConnection::for_tests();
        let delivery = {
            let (storage, transport, dropped, call_id) = (
                s.storage.clone(),
                s.transport.clone(),
                dropped.clone(),
                call_id.clone(),
            );
            tokio::spawn(async move {
                deliver_deferred(&storage, &transport, &session(), &dropped, &call_id).await
            })
        };
        let frame = next_call(&mut dropped_rx).await;
        assert_eq!(frame["deferred"], true);
        assert_eq!(frame["arguments"]["prompt"], "x");
        // Claimed: another gateway does not get it meanwhile.
        assert!(
            !s.storage
                .claim_client_call(&call_id, "another-gateway", CLAIM_TIMEOUT)
                .await
                .unwrap()
        );
        dropped.close();
        delivery.await.unwrap();
        assert_eq!(
            outcome_of(&s.storage, &call_id).await,
            Some(ClientCallOutcome::Deferred)
        );

        // The next connection answers it.
        let (next, mut next_rx) = ClientConnection::for_tests();
        let task = {
            let (storage, transport, next, call_id) = (
                s.storage.clone(),
                s.transport.clone(),
                next.clone(),
                call_id.clone(),
            );
            tokio::spawn(async move {
                deliver_deferred(&storage, &transport, &session(), &next, &call_id).await
            })
        };
        next_call(&mut next_rx).await;
        assert!(next.answer(&call_id, ClientAnswer::ok(json!({ "hex": "#fff" }))));
        task.await.unwrap();
        assert_eq!(
            outcome_of(&s.storage, &call_id).await,
            Some(ClientCallOutcome::Ok {
                result: json!({ "hex": "#fff" })
            })
        );
        assert!(
            s.storage
                .deferred_client_calls(&session())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_deferrable_call_whose_client_drops_mid_call_is_deferred() {
        let mut s = setup(vec![deferrable("pick")], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await });
        let id = next_call(&mut s.rx).await["call_id"]
            .as_str()
            .unwrap()
            .to_string();
        s.connection.close();
        let (_, result) = call.await.unwrap();
        assert!(
            matches!(result.unwrap().content, VizierResponseContent::ToolResponse { ref response } if response["status"] == "deferred")
        );
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Deferred)
        );
    }

    #[tokio::test]
    async fn a_call_on_a_closed_connection_fails_at_once() {
        let s = setup(vec![declaration("pick", None)], vec![]);
        s.connection.close();
        let err = s
            .tools
            .call("client_pick", json!({}), None)
            .await
            .1
            .unwrap_err()
            .to_string();
        assert!(err.starts_with("client_disconnected"), "{err}");
    }

    #[test]
    fn a_flagged_client_tool_carries_the_notice_once_after_the_prefix_and_echoes_the_flag() {
        let s = setup(
            vec![
                ClientToolDeclaration {
                    ends_turn: true,
                    ..declaration("render", Some("ui"))
                },
                declaration("plain", Some("ui")),
            ],
            vec![],
        );
        let catalogue = s.tools.catalogue();
        assert_eq!(
            catalogue[0].definition.description,
            format!(
                "{DESCRIPTION_PREFIX}render does a thing {}",
                crate::agents::tools::ENDS_TURN_NOTICE
            )
        );
        assert!(catalogue[0].ends_turn);
        assert!(
            !catalogue[1]
                .definition
                .description
                .contains(crate::agents::tools::ENDS_TURN_NOTICE)
        );
        assert!(!catalogue[1].ends_turn);

        let frame = s.tools.resolved_frame(&s.connection.id);
        let tools = frame["client_tools_resolved"]["tools"].as_array().unwrap();
        assert_eq!(tools[0]["ends_turn"], true);
        assert_eq!(tools[1]["ends_turn"], false);
    }

    /// The 2 KB limit is on the author's own text: the notice vizier adds afterwards does not
    /// make a description that just fit a refusal.
    #[test]
    fn a_description_at_the_limit_is_accepted_and_still_gets_the_notice() {
        let tool = ClientToolDeclaration {
            description: "x".repeat(2048),
            ends_turn: true,
            ..declaration("render", Some("ui"))
        };
        assert_eq!(declare::validate(std::slice::from_ref(&tool), &[]), Ok(()));
        let s = setup(vec![tool], vec![]);
        let described = &s.tools.catalogue()[0].definition.description;
        assert!(described.len() > 2048);
        assert!(described.ends_with(crate::agents::tools::ENDS_TURN_NOTICE));
    }

    #[test]
    fn a_registered_socket_resolves_and_an_unknown_id_reads_as_not_here() {
        let registry = ClientConnections::new();
        let (connection, _rx) = ClientConnection::for_tests();
        let binding = registry.bind(&connection, vec![declaration("render", Some("ui"))], vec![]);
        assert_eq!(binding.node, LOCAL_NODE);
        assert!(registry.get(&binding.connection_id).is_some_and(|c| c.is_open()));

        // A binding that arrived from another node (or after a restart) names nothing here.
        assert!(registry.get("someone-elses-socket").is_none());

        registry.remove(&binding.connection_id);
        assert!(registry.get(&binding.connection_id).is_none());
    }

    #[test]
    fn a_socket_that_closed_without_being_removed_is_dropped_by_the_next_register() {
        let registry = ClientConnections::new();
        let (stale, _rx) = ClientConnection::for_tests();
        let stale_id = registry.register(&stale);
        stale.close();
        let (fresh, _rx2) = ClientConnection::for_tests();
        registry.register(&fresh);
        assert!(registry.get(&stale_id).is_none());
        assert!(registry.get(&fresh.id).is_some());
    }

    #[test]
    fn a_binding_survives_json() {
        let registry = ClientConnections::new();
        let (connection, _rx) = ClientConnection::for_tests();
        let binding = registry.bind(&connection, vec![declaration("render", Some("ui"))], vec![]);
        let back: ClientBinding = serde_json::from_str(&serde_json::to_string(&binding).unwrap()).unwrap();
        assert_eq!(back.connection_id, binding.connection_id);
        assert_eq!(back.tools, binding.tools);
    }

    /// A sender and a host on one turn. `host` lends `lent`.
    struct Two {
        tools: Arc<ClientTools>,
        sender: (Arc<ClientConnection>, mpsc::Receiver<serde_json::Value>),
        host: (Arc<ClientConnection>, mpsc::Receiver<serde_json::Value>),
        storage: Arc<VizierStorage>,
    }

    fn two(own: Vec<ClientToolDeclaration>, lent: Vec<ClientToolDeclaration>) -> Two {
        let (sender, host) = (ClientConnection::for_tests(), ClientConnection::for_tests());
        host.0.lend();
        let storage = test_storage();
        let offer = |connection: &Arc<ClientConnection>, tools, lent| Offer {
            binding: ClientBinding {
                node: LOCAL_NODE.into(),
                connection_id: connection.id.clone(),
                tools,
                categories: vec![],
            },
            link: connection.clone().into(),
            lent,
        };
        let offers = [offer(&sender.0, own, false), offer(&host.0, lent, true)];
        let tools = ClientTools::resolve(&offers, &[], &[], session(), storage.clone(), VizierTransport::new());
        Two { tools, sender, host, storage }
    }

    #[tokio::test]
    async fn each_connection_is_told_and_asked_only_for_its_own_tools() {
        let mut t = two(
            vec![declaration("theme", Some("interface")), declaration("open", Some("browser"))],
            vec![declaration("open", Some("browser")), declaration("read", Some("browser"))],
        );
        let names: Vec<&str> = t.tools.catalogue().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["interface_theme", "browser_open", "browser_read"], "the sender's own tool wins");

        t.tools.announce().await;
        let told = |frame: serde_json::Value| {
            let tools = frame["client_tools_resolved"]["tools"].as_array().unwrap().clone();
            tools.iter().map(|t| t["tool"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(told(t.sender.1.recv().await.unwrap()), ["theme", "open"]);
        assert_eq!(told(t.host.1.recv().await.unwrap()), ["read"]);

        let tools = t.tools.clone();
        let call = tokio::spawn(async move { tools.call("browser_read", json!({}), None).await.1 });
        let frame = next_call(&mut t.host.1).await;
        assert_eq!((&frame["answer"], &frame["lent"]), (&json!(true), &json!(true)));
        assert!(t.host.0.answer(frame["call_id"].as_str().unwrap(), ClientAnswer::ok(json!("page"))));
        assert!(call.await.unwrap().is_ok());

        let tools = t.tools.clone();
        tokio::spawn(async move { tools.call("browser_open", json!({}), None).await });
        assert!(next_call(&mut t.sender.1).await.get("lent").is_none());
    }

    #[tokio::test]
    async fn a_lent_call_says_whether_the_host_may_have_acted() {
        let mut t = two(vec![], vec![deferrable("open")]);
        assert!(!t.tools.catalogue()[0].definition.description.contains("deferred"));
        let tools = t.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_open", json!({}), None).await });
        next_call(&mut t.host.1).await;
        t.host.0.close();
        let (id, lost) = call.await.unwrap();
        assert!(lost.unwrap_err().to_string().starts_with("host_lost: "));
        // Never deferred, although the tool allows it.
        assert_eq!(outcome_of(&t.storage, &id.unwrap()).await, Some(ClientCallOutcome::Disconnected));

        let offline = t.tools.call("client_open", json!({}), None).await.1.unwrap_err().to_string();
        assert!(offline.starts_with("host_offline: ") && offline.ends_with("nothing was done"), "{offline}");
    }

    #[tokio::test]
    async fn turning_remote_mode_off_ends_the_running_lent_call_and_refuses_the_next() {
        let mut t = two(vec![], vec![declaration("open", None)]);
        let tools = t.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_open", json!({}), None).await.1 });
        next_call(&mut t.host.1).await;
        t.host.0.revoke();
        for ended in [call.await.unwrap(), t.tools.call("client_open", json!({}), None).await.1] {
            assert!(ended.unwrap_err().to_string().starts_with("remote_off: "));
        }
    }

    fn named(file_id: &str, filename: &str, see: bool) -> ClientFile {
        ClientFile {
            file_id: file_id.into(),
            filename: filename.into(),
            size: 3,
            see,
        }
    }

    #[tokio::test]
    async fn a_results_files_become_the_tools_attachments() {
        let mut s = setup(vec![declaration("pick", None)], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await.1 });
        let id = next_call(&mut s.rx).await["call_id"].as_str().unwrap().to_string();
        assert!(s.connection.answer(
            &id,
            ClientAnswer::Ok {
                result: json!({ "page": 1 }),
                files: vec![
                    named("f1", "page.png", true),
                    named("f2", "report.pdf", true),
                    named("f3", "kept.png", false),
                ],
            },
        ));

        let response = call.await.unwrap().unwrap();
        let urls: Vec<(&str, &VizierAttachmentContent)> = response
            .attachments
            .iter()
            .map(|a| (a.filename.as_str(), &a.content))
            .collect();
        assert_eq!(urls.len(), 3);
        assert!(matches!(urls[0], ("page.png", VizierAttachmentContent::Local(url)) if url == "/api/v1/files/f1"));
        assert_eq!(s.tools.handed(&response.attachments[1]).unwrap().file_id, "f2");

        // Only a seen image reaches the model.
        let seen = s.tools.seen(&response.attachments);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].filename, "page.png");

        // The recorded outcome is the result alone.
        assert_eq!(
            outcome_of(&s.storage, &id).await,
            Some(ClientCallOutcome::Ok { result: json!({ "page": 1 }) })
        );
    }

    #[tokio::test]
    async fn a_result_without_files_has_no_attachments() {
        let mut s = setup(vec![declaration("pick", None)], vec![]);
        let tools = s.tools.clone();
        let call = tokio::spawn(async move { tools.call("client_pick", json!({}), None).await.1 });
        let id = next_call(&mut s.rx).await["call_id"].as_str().unwrap().to_string();
        assert!(s.connection.answer(&id, ClientAnswer::ok(json!("done"))));
        let response = call.await.unwrap().unwrap();
        assert!(response.attachments.is_empty());
    }
}
