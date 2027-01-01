use std::fmt::Display;

use crate::llm::types::{Message, Part};
use anyhow::Result;
use base64::Engine;
use chrono::{DateTime, Local};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{error::VizierError, file_manager::UPLOAD_URL, utils::get_mime_type};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PlatformMessageId {
    Discord(u64),
    Telegram(i64),
    #[serde(rename = "whatsapp")]
    WhatsApp(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReactionAction {
    Added,
    Removed,
}

/// Who a reaction is from. Agent ids and usernames are separate namespaces and can be equal.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReactorKind {
    #[default]
    Person,
    Agent,
}

impl ReactorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Agent => "agent",
        }
    }

    pub fn from_stored(text: &str) -> Self {
        match text {
            "agent" => Self::Agent,
            _ => Self::Person,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ReactionEntry {
    /// The person's name, or the agent's id.
    pub user_id: String,
    pub emoji: String,
    /// Whether a person or an agent reacted.
    #[serde(default)]
    pub kind: ReactorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum VizierRequestContent {
    Chat(String),
    Prompt(String),
    SilentRead(String),
    /// A machine wrote this prompt and nobody is waiting on the answer — a
    /// scheduled task run, or a dream cycle's own work. Deliberately not named
    /// `Task`: two of its three construction sites are the dream cycle, and the
    /// old name invited selecting scheduled-run behaviour on the content kind
    /// rather than on the session's channel.
    Unattended(String),
    Command(String),
    AudioChat(VizierAttachment, Option<String>),
    AudioPrompt(VizierAttachment, Option<String>),
    /// A background-job report saved before spec 058, read so old conversations keep their
    /// history; never sent any more. Its text is rendered from the stored JSON. Tracked for
    /// removal in #82.
    BackgroundReport(serde_json::Value),
    /// Background delivery for this conversation: finished detached scripts and
    /// subagent outcomes (spec 059, `agents::delivery`). Sent empty as a poke; whoever handles
    /// it claims from every source and, only if it got something, runs a turn whose request
    /// carries the rendered sections (`[Background work finished] …`, `[Subagent update] …`).
    /// Never journaled: the rows are the durable part, and recovery pokes again. The name is
    /// kept because it is stored in history and read by the WebUI.
    DetachedDelivery(String),
    /// A message a client sent on the person's behalf, such as a click inside a page the
    /// agent drew. It starts a turn like `Chat`.
    ClientEvent(ClientEvent),
    /// An off-the-record `/btw` question: the agent answers it
    /// from the conversation's context, but nothing above, about or around it is saved.
    /// Dispatched beside `checkpoint`/`lobotomy`, never through `handle_request`.
    Btw(SideChat),
    /// A person's answer to a question set. It starts a turn
    /// like `Chat`: same history, same queue, same attribution, no bypass.
    QuestionAnswer(crate::questions::model::QuestionAnswer),
    /// A worker's task from its main agent: the first request of a `Subagent`
    /// conversation. It starts a turn like `Chat`, framed as a worker's.
    SubagentTask(crate::schema::SubagentBrief),
    /// The main agent's answer to a worker's `ask_main_agent` question. It continues
    /// the worker's conversation like `Chat`.
    SubagentReply(crate::schema::SubagentReplyText),
    /// A turn the agent started in this conversation itself. It starts a turn like
    /// `Chat`: same history, same queue, same attribution — but the agent is the one that asked,
    /// and nobody is waiting on the answer.
    Woken(String),
    /// A schedule of an app asking its driver to act, in the schedule's own
    /// conversation. It starts a turn like `Woken`.
    AppScheduled(AppScheduledAsk),
}

/// Which app's page, at which version, sent a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppOrigin {
    pub app_id: String,
    pub version: u32,
}

/// The Vizier user who sent a message, as the code that authenticated them says.
///
/// `VizierRequest::user` is a label for the agent: unlinked platform people share one, and a
/// username can change. Whatever acts with a person's access reads this instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RequestSender {
    pub user_id: String,
    /// The message came with a credential that reaches less than its owner does: a scoped API key.
    #[serde(default, skip_serializing_if = "is_false")]
    pub limited: bool,
}

/// What an app's `ask` schedule asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AppScheduledAsk {
    /// The schedule's name.
    pub schedule: String,
    pub instruction: String,
}

/// One `/btw` side chat carried in each request: the question being asked now and the
/// aside's earlier turns, held between asks only by whoever shows the side chat (the WebUI
/// panel, or a Discord/Telegram reader). Never stored.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SideChat {
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<SideChatTurn>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SideChatTurn {
    pub question: String,
    pub answer: String,
}

/// What a client event carries: the text shown as the person's message, data only the
/// agent sees, and the client tool call it came from.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ClientEvent {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_call_id: Option<String>,
    /// The agent page it came from: the person acted on a page, so the agent
    /// knows which one and which version. Exclusive with `source_call_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PageSource>,
}

/// An agent page and the version a client event came from.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PageSource {
    pub page_id: String,
    pub version: u32,
}

impl Display for ClientEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.text)?;
        if let Some(data) = &self.data {
            let data = serde_json::to_string(data).unwrap_or_default();
            write!(f, "\n\n```json\n{data}\n```")?;
        }
        Ok(())
    }
}

impl VizierRequestContent {
    /// The variant's name, as it serialises.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Chat(_) => "chat",
            Self::Prompt(_) => "prompt",
            Self::SilentRead(_) => "silent_read",
            Self::Unattended(_) => "unattended",
            Self::Command(_) => "command",
            Self::AudioChat(..) => "audio_chat",
            Self::AudioPrompt(..) => "audio_prompt",
            Self::BackgroundReport(_) => "background_report",
            Self::DetachedDelivery(_) => "detached_delivery",
            Self::ClientEvent(_) => "client_event",
            Self::Btw(_) => "btw",
            Self::QuestionAnswer(_) => "question_answer",
            Self::SubagentTask(_) => "subagent_task",
            Self::SubagentReply(_) => "subagent_reply",
            Self::Woken(_) => "woken",
            Self::AppScheduled(_) => "app_scheduled",
        }
    }

    /// The request is an off-the-record side chat. The one place this is decided, so the
    /// agent loop's two trace gates and the docs all test or read it from here.
    pub fn is_side_chat(&self) -> bool {
        matches!(self, Self::Btw(_))
    }
}

impl Default for VizierRequestContent {
    fn default() -> Self {
        Self::Prompt("".to_string())
    }
}

impl Display for VizierRequestContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Chat(content) => write!(f, "{}", content),
            Self::Prompt(content) => write!(f, "{}", content),
            Self::SilentRead(content) => write!(f, "{}", content),
            Self::Unattended(content) => write!(f, "{}", content),
            Self::Command(content) => write!(f, "{}", content),
            Self::AudioChat(att, transcription) => match transcription {
                Some(text) => write!(f, "{}", text),
                None => write!(f, "Voice message ({})", att.filename),
            },
            Self::AudioPrompt(att, transcription) => match transcription {
                Some(text) => write!(f, "{}", text),
                None => write!(f, "Voice message ({})", att.filename),
            },
            Self::BackgroundReport(report) => f.write_str(&legacy_report_text(report)),
            Self::DetachedDelivery(text) => f.write_str(text),
            Self::ClientEvent(event) => write!(f, "{}", event),
            Self::Btw(side_chat) => write!(f, "{}", side_chat.question),
            Self::SubagentTask(brief) => f.write_str(&brief.text),
            Self::SubagentReply(reply) => f.write_str(&reply.text),
            // The work the woken turn was given, and nothing else: the framing that says
            // what kind of turn this is rides the context block, so the request's own text
            // stays exactly what the agent wrote.
            Self::Woken(instruction) => f.write_str(instruction),
            Self::AppScheduled(ask) => f.write_str(&ask.instruction),
            // The readable summary, then the answers as data the agent can read without
            // re-parsing prose — the shape `ClientEvent` already uses.
            Self::QuestionAnswer(answer) => {
                write!(f, "{}", answer.text)?;
                let data = serde_json::json!({
                    "set_id": answer.set_id,
                    "declined": answer.declined,
                    "answerer": answer.answerer,
                    "answers": answer.answers,
                });
                if let Ok(data) = serde_json::to_string(&data) {
                    write!(f, "\n\n```json\n{data}\n```")?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum VizierAttachmentContent {
    Bytes(Vec<u8>),
    Base64(String),
    Url(String),
    Local(String),
    /// An artifact by identity. The bytes are resolved through an
    /// [`AttachmentResolver`]; `available` is read-time only and never stored.
    Artifact {
        agent_id: String,
        artifact_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        available: Option<bool>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct VizierAttachment {
    pub filename: String,
    pub content: VizierAttachmentContent,
}

/// Reads the bytes behind stored attachments: uploads (`/api/v1/files/<id>`) and artifacts.
/// Both live in the [`crate::storage::blob::BlobStore`].
#[async_trait::async_trait]
pub trait AttachmentResolver: Send + Sync {
    /// The bytes of upload `file_id`.
    async fn upload_bytes(&self, file_id: &str) -> Result<Vec<u8>>;

    /// The artifact's current bytes; `None` when its row or its content is gone.
    async fn artifact_bytes(&self, agent_id: &str, artifact_id: &str) -> Result<Option<Vec<u8>>>;

    /// A smaller copy of upload `file_id` for a model, `None` when the original goes as it is.
    async fn upload_image_for_model(&self, _file_id: &str) -> Option<ModelImage> {
        None
    }

    /// [`Self::upload_image_for_model`] for an artifact's current version.
    async fn artifact_image_for_model(
        &self,
        _agent_id: &str,
        _artifact_id: &str,
    ) -> Option<ModelImage> {
        None
    }

    /// The bytes to send for an image that is not stored, and their type if they were remade.
    async fn image_for_model(&self, bytes: Vec<u8>) -> (Vec<u8>, Option<&'static str>) {
        (bytes, None)
    }
}

/// An image remade within what providers take, and its MIME type.
pub type ModelImage = (Vec<u8>, &'static str);

/// A resolver for tests and the offline provider: no uploads, every artifact unavailable.
pub struct NoopAttachmentResolver;

#[async_trait::async_trait]
impl AttachmentResolver for NoopAttachmentResolver {
    async fn upload_bytes(&self, file_id: &str) -> Result<Vec<u8>> {
        Err(VizierError(format!("upload {file_id} is not available here")).into())
    }

    async fn artifact_bytes(
        &self,
        _agent_id: &str,
        _artifact_id: &str,
    ) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
}

impl VizierAttachment {
    /// The attachment as a message part. Whether the model gets it, or a note saying it was
    /// attached, is decided by capability in `llm::prepare`.
    ///
    /// An image too large for providers goes as a smaller copy, whose type may differ from the
    /// file's.
    pub async fn to_part(&self, resolver: &dyn AttachmentResolver) -> Result<Part> {
        let mime = get_mime_type(&self.filename);
        let is_image = mime.starts_with("image/");
        let part = |mime: String, data: Vec<u8>| Part::Attachment {
            mime,
            data,
            name: Some(self.filename.clone()),
        };
        if is_image {
            let copy = match &self.content {
                VizierAttachmentContent::Local(path) => {
                    resolver.upload_image_for_model(path.trim_start_matches(UPLOAD_URL)).await
                }
                VizierAttachmentContent::Artifact { agent_id, artifact_id, .. } => {
                    resolver.artifact_image_for_model(agent_id, artifact_id).await
                }
                _ => None,
            };
            if let Some((data, mime)) = copy {
                return Ok(part(mime.to_string(), data));
            }
        }
        let loose = async |data: Vec<u8>| {
            if !is_image {
                return part(mime.clone(), data);
            }
            let (data, remade) = resolver.image_for_model(data).await;
            part(remade.map_or_else(|| mime.clone(), str::to_string), data)
        };
        let data = match &self.content {
            VizierAttachmentContent::Bytes(bytes) => return Ok(loose(bytes.clone()).await),
            VizierAttachmentContent::Base64(b64) => {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| VizierError(format!("attachment {}: {e}", self.filename)))?;
                return Ok(loose(bytes).await);
            }
            VizierAttachmentContent::Local(path) => {
                let file_id = path.trim_start_matches(UPLOAD_URL);
                resolver.upload_bytes(file_id).await.map_err(|e| {
                    VizierError(format!("failed to read attachment {}: {e}", self.filename))
                })?
            }
            VizierAttachmentContent::Url(url) => {
                return Ok(Part::Text(format!("[attachment {}: {url}]", self.filename)));
            }
            VizierAttachmentContent::Artifact {
                agent_id,
                artifact_id,
                ..
            } => match resolver.artifact_bytes(agent_id, artifact_id).await {
                Ok(Some(bytes)) => bytes,
                // A deleted artifact is a readable note, never a failed turn.
                _ => {
                    return Ok(Part::Text(format!(
                        "[attachment {}: artifact no longer available]",
                        self.filename
                    )));
                }
            },
        };
        Ok(part(mime, data))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ModelOverride {
    pub provider: String,
    pub model: String,
}

/// The command that moves a queued message into the turn in progress, named by the request's
/// `client_timestamp`. An instruction about the present, like an abort: never journaled or saved.
pub const SEND_NOW: &str = "send_now";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Default)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct VizierRequest {
    pub timestamp: DateTime<Local>,
    pub user: String,
    pub content: VizierRequestContent,
    /// Explicit provider/model for this chat turn; absent means the configured agent model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<ModelOverride>,
    /// How hard the model thinks on this chat turn; absent means the agent's setting. May be
    /// sent without `model_override`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort_override: Option<crate::llm::Effort>,
    #[serde(default)]
    pub platform_message_id: Option<PlatformMessageId>,
    pub metadata: serde_json::Value,
    #[serde(default)]
    pub attachments: Vec<VizierAttachment>,
    #[serde(default)]
    pub expect_audio_reply: Option<bool>,
    /// The request came from speech in a live voice session that reads its reply aloud.
    ///
    /// `#[serde(default)]` so a stored request from before this feature loads as `false`, and a
    /// typed turn is unchanged: the only thing it changes is the note the turn is given about how
    /// its answer will be heard. It is never set by the client — the session sets it.
    #[serde(default)]
    pub spoken: bool,
    /// The slug of the task this request is a scheduled run of.
    ///
    /// Set by the scheduler and by nothing else, which is what makes it safe where the
    /// request content kind is not: the dream cycle sends `Unattended` too and must not be
    /// attributed to the scheduler. `Default` leaves it `None` for every other construction
    /// site, so no interactive turn's frontmatter changes.
    #[serde(default)]
    pub scheduled_task: Option<String>,
    /// The slug of the trigger this request is a run of. Set by the
    /// trigger service and by nothing else; cleared from client input on receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    /// How many background hops led to this turn: 0 for anything a person or the scheduler
    /// started, `job.depth + 1` for a background piece or a background report. Carried on the
    /// request rather than the session, because a woken turn runs in the same session as the
    /// turn that launched the job and must still count as one level deeper.
    #[serde(default)]
    pub background_depth: u8,
    /// How many subagent hops led to this turn: 0 for the main agent, the hiring
    /// context's depth + 1 for a worker. The subagent management tools are offered only below
    /// `subagents.max_depth`. Independent of `background_depth`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub subagent_depth: u8,
    /// The consulting agents above this turn, oldest first:
    /// empty for anything a person or the scheduler started, the consulting turn's chain plus
    /// the consulting agent for a consultation. Its length is the consultation depth, which
    /// offers the consultation tools only below `MAX_CONSULTATION_DEPTH`; a target already in
    /// it is refused. Serialised with the durable turn row; never taken from a client.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consultation_chain: Vec<crate::schema::AgentId>,
    /// The person chose to run this message as a turn of its own after the running one rather
    /// than steer the running turn: Ctrl/Cmd+Enter in the
    /// WebUI, or `/queue` on any channel (stripped on receipt). Rides the journal row, so the
    /// choice survives a restart. Ignored while the agent is idle.
    #[serde(default, skip_serializing_if = "is_false")]
    pub queue: bool,
    /// The time the client itself gave this message, exactly as it wrote it: `timestamp` is the
    /// server's. It is the client's name for the message, in a refusal and in `send_now`, and
    /// rides the stored request so the page can tell which message was stored. On a
    /// [`SEND_NOW`] command it names the message to send. Set on receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub client_timestamp: Option<String>,
    /// Engine-only: this request was read by a turn already running, at a round boundary.
    /// Set only by the boundary's save; cleared from client
    /// input on receipt and before a request is queued. A `mid_turn` request never opens a turn.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mid_turn: bool,
    /// Whether the sender is a Vizier user proven by a linked platform account.
    /// Set only by `platform_links::sender::stamp`, so it
    /// is `None` for every request that did not come from a Discord or Telegram person, and for
    /// requests stored before that feature. Cleared from client input on receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    /// What the client that sent this request says about itself: what it renders, what it
    /// offers, how it is being used. The WebUI says it draws mermaid diagrams and LaTeX.
    ///
    /// A note for the turn that sent it. It is rendered into the turn's context block
    /// (`system_prompt::context::client_context_note`) and deliberately left out of
    /// [`VizierRequest::to_prompt`]: the block rides the newest user message and is never
    /// stored, so a replayed request cannot restate a note from a client that may have gone,
    /// and no later turn inherits it in the person's voice. It stays on the stored request so
    /// a resumed turn rebuilds the same block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub client_context: Vec<String>,
    /// The app whose page sent this message on the person's behalf. Set
    /// only by the app's chat route, journaled, and cleared from client input on receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_origin: Option<AppOrigin>,
    /// Who sent this, when they were authenticated. Set only by the code that authenticated
    /// them, journaled so a resumed turn keeps it, cleared from client input on receipt, and
    /// never shown to the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(read_only))]
    pub sender: Option<RequestSender>,
    /// A request that belongs to a blocking piece and must not survive a restart.
    /// Blocking pieces are never journaled or resumed; only their conversation history
    /// remains for inspection.
    #[serde(skip)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub transient: bool,
    /// The trace this request continues (`crate::telemetry`); in-process only.
    #[serde(skip)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub trace: crate::telemetry::RequestTrace,
    /// The detached script whose sub-agent turn this is, so a script that turn
    /// launches records its parent. Set only by `spawn_subagents` inside a detached script;
    /// in-process only and never accepted from a client.
    #[serde(skip)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub parent_detached_id: Option<String>,
    /// Tools the sending client offers for this one turn. Read
    /// off the WebSocket frame and moved into `client` once checked, so they never reach a
    /// stored request.
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub client_tools: Vec<crate::agents::client::ClientToolDeclaration>,
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub client_categories: Vec<crate::agents::client::ClientCategoryDeclaration>,
    /// The checked declarations and the connection that answers them; in-process only.
    #[serde(skip)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub client: Option<crate::agents::client::ClientBinding>,
    /// Whose lent client tools this one turn may use (remote mode). Set on receipt, only for a
    /// person signed in on a device of their own; never stored, so a resumed turn has none.
    #[serde(skip)]
    #[schemars(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub borrower: Option<Borrower>,
}

/// The person and connection a message came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Borrower {
    pub user_id: String,
    pub connection_id: String,
}

/// The `# Attached Files` block for a request's attachments: what reached the conversation's
/// session files, and which tool reads each kind. `None` when the request carries none.
///
/// The leading blank line is part of the block: the offline provider cuts the user message at
/// `"\n\n# Attached Files\n"` (`dummyplug/src/protocol.mjs`), so the block has to read the same
/// wherever it is rendered. It has two callers: `to_prompt`, for a request that still carries its
/// attachments (a replayed turn), and the turn itself, which moves them into the session files
/// and then says so on the model's message — otherwise the model is handed a request whose files
/// were just taken off it and never learns they exist.
/// `skip_serializing_if` for a depth that is still zero.
fn is_zero(value: &u8) -> bool {
    *value == 0
}

/// `skip_serializing_if` for a flag that is still off.
fn is_false(value: &bool) -> bool {
    !*value
}

pub fn attachments_note(attachments: &[VizierAttachment]) -> Option<String> {
    if attachments.is_empty() {
        return None;
    }
    let list = attachments
        .iter()
        .map(|a| format!("- {} ({})", a.filename, get_mime_type(&a.filename)))
        .collect::<Vec<_>>()
        .join("\n");
    Some(format!(
        "\n\n# Attached Files\n{list}\nThe following files were added to your session files.\nUse `read_document_file` for text documents and PDFs, `read_image_file` for images, and the `office_*` tools for Word and Excel files."
    ))
}

impl VizierRequest {
    /// Whether the request is journaled so a restart can pick it up again. An abort is an
    /// instruction about the present, and a dream cycle is rescheduled on its own.
    pub fn is_durable(&self, session: &crate::schema::VizierSession) -> bool {
        if self.transient {
            return false;
        }
        // The `detached_script` rows are the durable part of a delivery.
        if matches!(self.content, VizierRequestContent::DetachedDelivery(_)) {
            return false;
        }
        if matches!(&self.content, VizierRequestContent::Command(cmd) if cmd == "abort" || cmd == "dream" || cmd == SEND_NOW)
        {
            return false;
        }
        !matches!(
            session.1,
            crate::schema::VizierChannelId::Dream(..)
                | crate::schema::VizierChannelId::Reflection(_)
        )
    }

    /// Whether this request starts a turn of its own in the record. A delivery saved at a round
    /// boundary and a message read mid-turn are steps of the turn that
    /// read them, so every search for "where this turn started" skips them.
    pub fn opens_turn(&self) -> bool {
        !(self.mid_turn || matches!(self.content, VizierRequestContent::DetachedDelivery(_)))
    }

    pub fn to_prompt(&self) -> anyhow::Result<String> {
        let mut prompt = format!(
            "---\n{}\n---\n\n{}",
            self.generate_frontmatter()?,
            self.content
        );

        if let Some(note) = attachments_note(&self.attachments) {
            prompt.push_str(&note);
        }

        Ok(prompt)
    }

    /// Whether a person wrote this as a message, rather than a machine or a click.
    pub fn is_person_message(&self) -> bool {
        self.scheduled_task.is_none()
            && self.trigger.is_none()
            && matches!(
                self.content,
                VizierRequestContent::Chat(_)
                    | VizierRequestContent::AudioChat(..)
                    | VizierRequestContent::Prompt(_)
                    | VizierRequestContent::AudioPrompt(..)
            )
    }

    /// When the message arrived, in the instance's local time to the second. The server stamps
    /// `timestamp` on receipt, so this is the one time a message has.
    pub fn sent_at(&self) -> String {
        self.timestamp.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
    }

    /// The metadata an agent is shown. Older rows carry a `sent_at` (Discord and Telegram, in UTC) or
    /// a `timestamp` (scheduled runs) of their own; both are the message's time, which `sent_at`
    /// already shows, so they are left out rather than shown twice. Tracked for removal in #82.
    fn shown_metadata(&self) -> serde_json::Value {
        match &self.metadata {
            serde_json::Value::Object(map) => serde_json::Value::Object(
                map.iter()
                    .filter(|(key, _)| !matches!(key.as_str(), "sent_at" | "timestamp"))
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    pub fn generate_frontmatter(&self) -> anyhow::Result<String> {
        // A scheduled run is attributed to the scheduler on behalf of the requester. It
        // used to emit the task's stored `user` as `sender`, so the run arrived looking
        // like a message a named person had just sent — and with BOOT.md directive 4
        // telling the agent to check the channel metadata to understand the interaction,
        // that name was the only social cue in the request. Models read it correctly and
        // answered conversationally.
        //
        // Who the work is *for* is kept: a report written for a specific person can be
        // written for them. What is dropped is the false claim that they sent it.
        if let Some(task) = &self.scheduled_task {
            return Ok(serde_yaml::to_string(&json!({
                "sender": "scheduler",
                "task": task,
                "requested_by": self.user,
                "sent_at": self.sent_at(),
                "metadata": self.shown_metadata(),
            }))?);
        }

        // A trigger run: started by a trigger on behalf of the person who set it up.
        if let Some(trigger) = &self.trigger {
            return Ok(serde_yaml::to_string(&json!({
                "sender": "trigger",
                "trigger": trigger,
                "requested_by": self.user,
                "sent_at": self.sent_at(),
                "metadata": self.shown_metadata(),
            }))?);
        }

        // Finished background work is machine-written too: its `user` is the agent's own id, and
        // nobody sent it (spec 058; a pre-058 report reads the same way).
        if let VizierRequestContent::DetachedDelivery(_) | VizierRequestContent::BackgroundReport(_) =
            &self.content
        {
            return Ok(serde_yaml::to_string(&json!({
                "sender": "background",
                "sent_at": self.sent_at(),
                "metadata": self.shown_metadata(),
            }))?);
        }

        // A worker's task and the main agent's reply to it: sent by the main agent,
        // so `sender` is its id, and `via` says the reader is a worker, not a conversation.
        match &self.content {
            // A consultation: sent by the consulting agent, read by a real agent
            // that answers as itself.
            VizierRequestContent::SubagentTask(brief) if brief.consultation.is_some() => {
                let frame = brief.consultation.as_ref();
                return Ok(serde_yaml::to_string(&json!({
                    "sender": self.user,
                    "via": "consultation",
                    "consultation": format!("{} of {}", brief.position, brief.group_size),
                    "consultation_id": brief.subagent_id,
                    "on_behalf_of": frame.and_then(|f| f.on_behalf_of.clone()).unwrap_or_else(|| "none".into()),
                    "sent_at": self.sent_at(),
                    "metadata": self.shown_metadata(),
                }))?);
            }
            VizierRequestContent::SubagentReply(reply) if reply.consultation.is_some() => {
                let via = match reply.consultation {
                    Some(crate::schema::ConsultationReplyKind::FollowUp) => "consultation_followup",
                    _ => "consultation_reply",
                };
                return Ok(serde_yaml::to_string(&json!({
                    "sender": self.user,
                    "via": via,
                    "consultation_id": reply.subagent_id,
                    "sent_at": self.sent_at(),
                    "metadata": self.shown_metadata(),
                }))?);
            }
            VizierRequestContent::SubagentTask(brief) => {
                return Ok(serde_yaml::to_string(&json!({
                    "sender": self.user,
                    "via": "subagent",
                    "subagent": brief.subagent_id,
                    "task": format!("{} of {}", brief.position, brief.group_size),
                    "sent_at": self.sent_at(),
                    "metadata": self.shown_metadata(),
                }))?);
            }
            VizierRequestContent::SubagentReply(reply) => {
                return Ok(serde_yaml::to_string(&json!({
                    "sender": self.user,
                    "via": "subagent_reply",
                    "subagent": reply.subagent_id,
                    "sent_at": self.sent_at(),
                    "metadata": self.shown_metadata(),
                }))?);
            }
            _ => {}
        }

        // A woken turn: the agent started it itself, in a conversation of its own.
        // `sender` is that agent's id — the request's `user` — and `via` says the request is
        // not from the person.
        if let VizierRequestContent::Woken(_) = &self.content {
            let mut frontmatter = serde_json::Map::new();
            frontmatter.insert("sender".into(), json!(self.user));
            frontmatter.insert("via".into(), json!("wake"));
            frontmatter.insert("sent_at".into(), json!(self.sent_at()));
            frontmatter.insert("metadata".into(), self.shown_metadata());
            return Ok(serde_yaml::to_string(&frontmatter)?);
        }

        // An app's schedule: nobody typed it and nobody is waiting.
        if let VizierRequestContent::AppScheduled(ask) = &self.content {
            let mut frontmatter = serde_json::Map::new();
            frontmatter.insert("sender".into(), json!("scheduler"));
            frontmatter.insert("via".into(), json!("app_schedule"));
            frontmatter.insert("schedule".into(), json!(ask.schedule));
            frontmatter.insert("sent_at".into(), json!(self.sent_at()));
            frontmatter.insert("metadata".into(), self.shown_metadata());
            return Ok(serde_yaml::to_string(&frontmatter)?);
        }

        // A message an app's page sent is the person's own (they pressed for it), said to come
        // from the app.
        if let Some(origin) = &self.app_origin {
            let mut frontmatter = serde_json::Map::new();
            frontmatter.insert("sender".into(), json!(self.user));
            frontmatter.insert("via".into(), json!("app"));
            frontmatter.insert("app".into(), json!(format!("{} v{}", origin.app_id, origin.version)));
            frontmatter.insert("sent_at".into(), json!(self.sent_at()));
            frontmatter.insert("metadata".into(), self.shown_metadata());
            return Ok(serde_yaml::to_string(&frontmatter)?);
        }

        // A client event is still the person's message (they clicked it), so `sender` stays
        // theirs; `via` says it did not come from typing.
        if let VizierRequestContent::ClientEvent(event) = &self.content {
            let mut frontmatter = serde_json::Map::new();
            frontmatter.insert("sender".into(), json!(self.user));
            frontmatter.insert("via".into(), json!("client_event"));
            if let Some(source) = &event.source_call_id {
                frontmatter.insert("source_call".into(), json!(source));
            }
            if let Some(page) = &event.page {
                frontmatter.insert("page".into(), json!(format!("{} v{}", page.page_id, page.version)));
            }
            self.insert_verified(&mut frontmatter);
            frontmatter.insert("sent_at".into(), json!(self.sent_at()));
            frontmatter.insert("metadata".into(), self.shown_metadata());
            return Ok(serde_yaml::to_string(&frontmatter)?);
        }

        // A question answer is still the person's reply, so `sender` stays theirs; `via` and the
        // set say it answered the agent's questions rather than being typed.
        if let VizierRequestContent::QuestionAnswer(answer) = &self.content {
            let mut frontmatter = serde_json::Map::new();
            frontmatter.insert("sender".into(), json!(self.user));
            frontmatter.insert("via".into(), json!("question_answer"));
            frontmatter.insert("question_set".into(), json!(answer.set_id));
            self.insert_verified(&mut frontmatter);
            frontmatter.insert("sent_at".into(), json!(self.sent_at()));
            frontmatter.insert("metadata".into(), self.shown_metadata());
            return Ok(serde_yaml::to_string(&frontmatter)?);
        }

        // A message the person sent while the agent was working, read at a round boundary of
        // that turn (`specs/062-steer-busy-turn` contracts/steering.md S5).
        if self.mid_turn {
            let mut frontmatter = serde_json::Map::new();
            frontmatter.insert("sender".into(), json!(self.user));
            frontmatter.insert("via".into(), json!("mid_turn"));
            self.insert_verified(&mut frontmatter);
            frontmatter.insert("sent_at".into(), json!(self.sent_at()));
            frontmatter.insert("metadata".into(), self.shown_metadata());
            return Ok(serde_yaml::to_string(&frontmatter)?);
        }

        let mut frontmatter = serde_json::Map::new();
        frontmatter.insert("sender".into(), json!(self.user));
        self.insert_verified(&mut frontmatter);
        frontmatter.insert("sent_at".into(), json!(self.sent_at()));
        frontmatter.insert("metadata".into(), self.shown_metadata());
        Ok(serde_yaml::to_string(&frontmatter)?)
    }

    /// `verified` beside a platform sender; nothing for any other request.
    fn insert_verified(&self, frontmatter: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(verified) = self.verified {
            frontmatter.insert("verified".into(), json!(verified));
        }
    }

    pub async fn to_message(&self, resolver: &dyn AttachmentResolver) -> Result<Message> {
        let mut contents = vec![Part::Text(
            self.to_prompt()
                .map_err(|err| VizierError(err.to_string()))?,
        )];
        for attachment in self.attachments.iter() {
            contents.push(attachment.to_part(resolver).await?);
        }
        Ok(Message::User(contents))
    }
}

/// The text of a pre-058 background report, from its stored JSON: one paragraph per entry.
fn legacy_report_text(report: &serde_json::Value) -> String {
    let mut out = String::from("[Background report]");
    for entry in report.get("entries").and_then(|e| e.as_array()).into_iter().flatten() {
        let prompt = entry.get("prompt").and_then(|v| v.as_str()).unwrap_or_default();
        let state = entry.get("state").and_then(|v| v.as_str()).unwrap_or_default();
        let text = entry.get("text").and_then(|v| v.as_str()).unwrap_or_default();
        out.push_str(&format!("

{prompt} ({state})
{text}"));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sender_is_stored_but_never_told_to_the_model() {
        let old: VizierRequest = serde_json::from_value(serde_json::json!({
            "timestamp": "2026-11-04T00:00:00Z",
            "user": "alice",
            "content": { "chat": "hello" },
            "metadata": {}
        }))
        .unwrap();
        assert_eq!(old.sender, None, "a request stored before the field");
        assert!(serde_json::to_value(&old).unwrap().get("sender").is_none());

        let sent = VizierRequest {
            sender: Some(RequestSender { user_id: "user-id-1".into(), limited: true }),
            ..old
        };
        let back: VizierRequest = serde_json::from_value(serde_json::to_value(&sent).unwrap()).unwrap();
        assert_eq!(back.sender, sent.sender);
        assert!(!sent.to_prompt().unwrap().contains("user-id-1"));
    }

    /// spec 062: both flags are off unless set, and an older row without them reads that way.
    #[test]
    fn queue_and_mid_turn_default_off_and_round_trip() {
        let old: VizierRequest = serde_json::from_value(serde_json::json!({
            "timestamp": "2026-11-04T00:00:00Z",
            "user": "alice",
            "content": { "chat": "hello" },
            "metadata": {}
        }))
        .unwrap();
        assert!(!old.queue && !old.mid_turn);
        let plain = serde_json::to_value(&old).unwrap();
        assert!(plain.get("queue").is_none() && plain.get("mid_turn").is_none());

        let set = VizierRequest {
            queue: true,
            mid_turn: true,
            ..old
        };
        let back: VizierRequest =
            serde_json::from_value(serde_json::to_value(&set).unwrap()).unwrap();
        assert!(back.queue && back.mid_turn);
    }

    #[test]
    fn only_a_request_that_starts_a_turn_opens_one() {
        let chat = VizierRequest {
            content: VizierRequestContent::Chat("x".into()),
            ..Default::default()
        };
        assert!(chat.opens_turn());
        let read_mid_turn = VizierRequest {
            mid_turn: true,
            ..chat.clone()
        };
        assert!(!read_mid_turn.opens_turn());
        let delivery = VizierRequest {
            content: VizierRequestContent::DetachedDelivery("done".into()),
            ..Default::default()
        };
        assert!(!delivery.opens_turn());
    }

    /// contracts/steering.md S5: the sender stays the person, `via` says it was read mid-turn.
    #[test]
    fn a_mid_turn_message_says_so_in_its_frontmatter() {
        let request = VizierRequest {
            user: "dana".into(),
            content: VizierRequestContent::Chat("keep the old token format".into()),
            mid_turn: true,
            metadata: serde_json::json!({}),
            ..Default::default()
        };
        let prompt = request.to_prompt().unwrap();
        assert!(prompt.contains("sender: dana"), "{prompt}");
        assert!(prompt.contains("via: mid_turn"), "{prompt}");
        assert!(prompt.ends_with("keep the old token format"), "{prompt}");
    }

    #[test]
    fn model_override_is_optional_and_preserves_slashes_in_model_ids() {
        let legacy: VizierRequest = serde_json::from_value(serde_json::json!({
            "timestamp": "2026-11-04T00:00:00Z",
            "user": "alice",
            "content": { "chat": "hello" },
            "metadata": {}
        }))
        .unwrap();
        assert!(legacy.model_override.is_none());

        let request = VizierRequest {
            content: VizierRequestContent::Chat("hello".into()),
            model_override: Some(ModelOverride {
                provider: "opencode".into(),
                model: "deepseek/deepseek-flash".into(),
            }),
            ..Default::default()
        };
        let round_trip: VizierRequest = serde_json::from_value(serde_json::to_value(&request).unwrap()).unwrap();
        assert_eq!(round_trip.model_override, request.model_override);
        assert_eq!(round_trip.model_override.unwrap().model, "deepseek/deepseek-flash");
    }

    #[test]
    fn btw_serialises_with_its_question_and_earlier_turns() {
        let content = VizierRequestContent::Btw(SideChat {
            question: "what did I just say?".into(),
            turns: vec![SideChatTurn {
                question: "first".into(),
                answer: "first answer".into(),
            }],
        });
        let out = serde_json::to_value(&content).unwrap();
        assert_eq!(
            out,
            serde_json::json!({
                "btw": {
                    "question": "what did I just say?",
                    "turns": [{ "question": "first", "answer": "first answer" }],
                }
            })
        );
        // An empty turns list is omitted.
        let bare = VizierRequestContent::Btw(SideChat {
            question: "q".into(),
            turns: vec![],
        });
        assert_eq!(
            serde_json::to_value(&bare).unwrap(),
            serde_json::json!({ "btw": { "question": "q" } })
        );
    }

    #[test]
    fn the_btw_variant_is_named_btw_and_reads_as_its_question() {
        let side_chat = VizierRequestContent::Btw(SideChat {
            question: "off the record?".into(),
            turns: vec![],
        });
        assert_eq!(side_chat.kind(), "btw");
        assert_eq!(side_chat.to_string(), "off the record?");
        assert!(side_chat.is_side_chat());
    }

    /// The one predicate: every other content kind is an ordinary, recorded kind of turn.
    #[test]
    fn is_side_chat_is_true_only_for_btw() {
        for other in [
            VizierRequestContent::Chat("hi".into()),
            VizierRequestContent::Prompt("p".into()),
            VizierRequestContent::SilentRead("s".into()),
            VizierRequestContent::Unattended("u".into()),
            VizierRequestContent::Command("checkpoint".into()),
            VizierRequestContent::DetachedDelivery("[Background work finished]".into()),
            VizierRequestContent::ClientEvent(ClientEvent {
                text: "x".into(),
                data: None,
                source_call_id: None,
                page: None,
            }),
            VizierRequestContent::Btw(SideChat {
                question: "q".into(),
                turns: vec![],
            }),
        ] {
            assert_eq!(other.is_side_chat(), matches!(other, VizierRequestContent::Btw(_)));
        }
    }

    /// A side chat is always sent transient (the one thing `side_chat::ask` builds), so no
    /// `session_turn` row is journaled for it.
    #[test]
    fn a_btw_request_is_not_durable() {
        use crate::schema::{VizierChannelId, VizierSession};
        let session = VizierSession("a".into(), VizierChannelId::System, None);
        let req = VizierRequest {
            content: VizierRequestContent::Btw(SideChat {
                question: "q".into(),
                turns: vec![],
            }),
            transient: true,
            ..Default::default()
        };
        assert!(!req.is_durable(&session));
    }

    #[test]
    fn abort_dream_and_dream_sessions_are_not_durable() {
        use crate::schema::{DreamStage, VizierChannelId, VizierSession};
        let session = VizierSession("a".into(), VizierChannelId::System, None);
        let req = |content| VizierRequest {
            content,
            ..Default::default()
        };
        assert!(req(VizierRequestContent::Chat("hi".into())).is_durable(&session));
        assert!(req(VizierRequestContent::Command("checkpoint".into())).is_durable(&session));
        assert!(!req(VizierRequestContent::Command("abort".into())).is_durable(&session));
        assert!(!req(VizierRequestContent::Command(SEND_NOW.into())).is_durable(&session));
        assert!(!req(VizierRequestContent::Command("dream".into())).is_durable(&session));
        let dream = VizierSession(
            "a".into(),
            VizierChannelId::Dream(Box::new(session.clone()), DreamStage::Extraction),
            None,
        );
        assert!(!req(VizierRequestContent::Chat("x".into())).is_durable(&dream));
    }

    #[test]
    fn a_transient_request_is_not_durable() {
        use crate::schema::{VizierChannelId, VizierSession};
        let session = VizierSession("a".into(), VizierChannelId::Subagent, None);
        let mut req = VizierRequest {
            content: VizierRequestContent::Prompt("piece".into()),
            transient: true,
            ..Default::default()
        };
        assert!(!req.is_durable(&session));
        req.transient = false;
        assert!(req.is_durable(&session));
    }

    use super::*;
    use crate::file_manager::FileManager;
    use crate::previews::tests::{jpeg, noise, png};
    use crate::storage::blob::LocalBlobStore;
    use std::sync::Arc;

    fn scheduled() -> VizierRequest {
        VizierRequest {
            timestamp: crate::time::now(),
            user: "@dani (DiscordId: 182)".to_string(),
            content: VizierRequestContent::Unattended("Summarise merged PRs".to_string()),
            metadata: serde_json::json!({ "timestamp": "2026-10-04T09:00:00Z" }),
            scheduled_task: Some("daily-report".to_string()),
            ..Default::default()
        }
    }

    /// A scheduled run is attributed to the scheduler on behalf of the requester. Before
    /// this, the frontmatter emitted the task's stored `user` as `sender`, so the run
    /// arrived looking like a message a named person had just sent — the only social cue in
    /// a request that otherwise offers nothing to check.
    #[test]
    fn a_scheduled_run_is_sent_by_the_scheduler_on_someones_behalf() {
        let frontmatter = scheduled().generate_frontmatter().unwrap();

        assert!(frontmatter.contains("sender: scheduler"), "{frontmatter}");
        assert!(frontmatter.contains("task: daily-report"), "{frontmatter}");
        // Who the work is *for* is kept: a report written for a specific person can be
        // written for them. What is dropped is the claim that they sent it.
        assert!(
            frontmatter.contains("requested_by: '@dani (DiscordId: 182)'"),
            "{frontmatter}"
        );
        assert!(
            !frontmatter.contains("sender: '@dani"),
            "the requester must not appear as the sender: {frontmatter}"
        );
    }

    /// Spec 059: a worker's request says it came from its main agent, as a worker task.
    #[test]
    fn a_worker_task_and_reply_are_sent_by_the_main_agent() {
        let task = VizierRequest {
            timestamp: crate::time::now(),
            user: "oz".into(),
            content: VizierRequestContent::SubagentTask(crate::schema::SubagentBrief {
                subagent_id: "s_1".into(),
                position: 2,
                group_size: 4,
                text: "compare prices".into(),
                consultation: None,
            }),
            metadata: serde_json::json!({}),
            ..Default::default()
        };
        let frontmatter = task.generate_frontmatter().unwrap();
        for line in ["sender: oz", "via: subagent", "subagent: s_1", "task: 2 of 4"] {
            assert!(frontmatter.contains(line), "{line} in {frontmatter}");
        }
        assert_eq!(task.content.kind(), "subagent_task");

        let reply = VizierRequest {
            content: VizierRequestContent::SubagentReply(crate::schema::SubagentReplyText {
                subagent_id: "s_1".into(),
                text: "EU retail".into(),
                consultation: None,
            }),
            ..task
        };
        let frontmatter = reply.generate_frontmatter().unwrap();
        for line in ["sender: oz", "via: subagent_reply", "subagent: s_1"] {
            assert!(frontmatter.contains(line), "{line} in {frontmatter}");
        }
        assert!(!frontmatter.contains("task:"));
        assert_eq!(reply.content.to_string(), "EU retail");
    }

    /// Spec 064 FR-003: a consultation says who sent it, that it is a consultation, which one of
    /// how many, and on whose behalf; its replies say whether they answer a question or follow up.
    #[test]
    fn a_consultation_says_who_asks_and_for_whom() {
        let task = VizierRequest {
            timestamp: crate::time::now(),
            user: "support".into(),
            content: VizierRequestContent::SubagentTask(crate::schema::SubagentBrief {
                subagent_id: "c_1".into(),
                position: 1,
                group_size: 2,
                text: "what did we invoice Acme?".into(),
                consultation: Some(crate::schema::ConsultationFrame {
                    on_behalf_of: Some("Dani".into()),
                }),
            }),
            ..Default::default()
        };
        let frontmatter = task.generate_frontmatter().unwrap();
        for line in [
            "sender: support",
            "via: consultation",
            "consultation: 1 of 2",
            "consultation_id: c_1",
            "on_behalf_of: Dani",
        ] {
            assert!(frontmatter.contains(line), "{line} in {frontmatter}");
        }
        assert!(!frontmatter.contains("via: subagent"));

        for (kind, via) in [
            (crate::schema::ConsultationReplyKind::Reply, "via: consultation_reply"),
            (crate::schema::ConsultationReplyKind::FollowUp, "via: consultation_followup"),
        ] {
            let reply = VizierRequest {
                user: "support".into(),
                content: VizierRequestContent::SubagentReply(crate::schema::SubagentReplyText {
                    subagent_id: "c_1".into(),
                    text: "eu".into(),
                    consultation: Some(kind),
                }),
                ..Default::default()
            };
            let frontmatter = reply.generate_frontmatter().unwrap();
            assert!(frontmatter.contains(via), "{via} in {frontmatter}");
        }

        let unattended = VizierRequest {
            content: VizierRequestContent::SubagentTask(crate::schema::SubagentBrief {
                subagent_id: "c_2".into(),
                position: 1,
                group_size: 1,
                text: "x".into(),
                consultation: Some(crate::schema::ConsultationFrame { on_behalf_of: None }),
            }),
            ..Default::default()
        };
        assert!(unattended.generate_frontmatter().unwrap().contains("on_behalf_of: none"));
    }

    fn at_known_time(content: VizierRequestContent) -> VizierRequest {
        VizierRequest {
            timestamp: "2026-11-07T09:00:00+07:00".parse().unwrap(),
            user: "alice".into(),
            content,
            ..Default::default()
        }
    }

    /// Spec 052: every kind of request shows the one time it has, as `sent_at`, local to the
    /// second, and shows it once.
    #[test]
    fn every_request_kind_shows_one_sent_at() {
        let expected = at_known_time(VizierRequestContent::Chat("hi".into())).timestamp;
        let expected = expected.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        let kinds = [
            VizierRequestContent::Chat("hi".into()),
            VizierRequestContent::Unattended("run".into()),
        ];
        for content in kinds {
            let frontmatter = at_known_time(content).generate_frontmatter().unwrap();
            assert_eq!(frontmatter.matches("sent_at").count(), 1, "{frontmatter}");
            assert!(frontmatter.contains(&format!("sent_at: {expected}")), "{frontmatter}");
        }
        let scheduled = scheduled().generate_frontmatter().unwrap();
        assert_eq!(scheduled.matches("sent_at").count(), 1, "{scheduled}");
    }

    /// A row written before this carries its own UTC `sent_at` (Discord, Telegram) or `timestamp`
    /// (scheduled runs) in metadata. They are the message's time, which `sent_at` already shows.
    #[test]
    fn an_old_rows_own_time_is_not_shown_twice() {
        let mut old = at_known_time(VizierRequestContent::Chat("hi".into()));
        old.metadata = serde_json::json!({
            "sent_at": "2026-11-07 02:00:00 UTC",
            "timestamp": "2026-11-07T02:00:00Z",
            "is_dm": true,
        });
        let frontmatter = old.generate_frontmatter().unwrap();
        assert_eq!(frontmatter.matches("sent_at").count(), 1, "{frontmatter}");
        assert!(!frontmatter.contains("UTC"), "{frontmatter}");
        assert!(!frontmatter.contains("timestamp"), "{frontmatter}");
        assert!(frontmatter.contains("is_dm: true"), "other metadata is kept: {frontmatter}");
        assert!(scheduled().generate_frontmatter().unwrap().find("2026-10-04").is_none());
    }

    /// The text replayed from history is the same every time it is rebuilt, so a stored message
    /// never changes a prompt cache's prefix.
    #[test]
    fn the_same_request_renders_the_same_text() {
        let request = at_known_time(VizierRequestContent::Chat("hi".into()));
        assert_eq!(request.to_prompt().unwrap(), request.to_prompt().unwrap());
    }

    /// An agent's own initiative renders as `self`, which is what `Requester::Agent` maps to.
    #[test]
    fn an_agents_own_initiative_is_requested_by_self() {
        let mut req = scheduled();
        req.user = "self".to_string();

        let frontmatter = req.generate_frontmatter().unwrap();
        assert!(frontmatter.contains("requested_by: self"), "{frontmatter}");
    }

    /// Every other turn's frontmatter is untouched. `scheduled_task` is `None` by `Default`
    /// and set only by the scheduler, so no interactive turn and no dream request can reach
    /// the scheduled branch — which is the same reason the framing is selected on the
    /// session's channel rather than on this request's content kind.
    #[test]
    fn an_interactive_turn_still_names_its_sender() {
        let req = VizierRequest {
            timestamp: crate::time::now(),
            user: "someone".to_string(),
            content: VizierRequestContent::Chat("hey".to_string()),
            ..Default::default()
        };

        let frontmatter = req.generate_frontmatter().unwrap();
        assert!(frontmatter.contains("sender: someone"), "{frontmatter}");
        assert!(!frontmatter.contains("scheduler"), "{frontmatter}");
        assert!(!frontmatter.contains("requested_by"), "{frontmatter}");
    }

    /// A delivery is sent by the background machinery, never by a person: its `user` is the
    /// agent's own id and must not appear as the sender.
    #[test]
    fn a_delivery_is_sent_by_the_background() {
        let req = VizierRequest {
            timestamp: crate::time::now(),
            user: "agent-1".to_string(),
            content: VizierRequestContent::DetachedDelivery("[Background work finished]".into()),
            metadata: serde_json::json!({}),
            background_depth: 1,
            ..Default::default()
        };

        let frontmatter = req.generate_frontmatter().unwrap();
        assert!(frontmatter.contains("sender: background"), "{frontmatter}");
        assert!(!frontmatter.contains("agent-1"), "{frontmatter}");
        assert!(!req.is_durable(&crate::schema::VizierSession(
            "agent-1".into(),
            crate::schema::VizierChannelId::System,
            None
        )));
    }

    /// A report saved before spec 058 still reads, so old conversations keep their history
    /// (#82).
    #[test]
    fn a_pre_058_background_report_still_reads() {
        let stored = serde_json::json!({
            "background_report": {
                "job_id": "b-7f3a9c", "kind": "batch", "delegated_to": null,
                "entries": [{"ordinal": 0, "prompt": "check x", "state": "answered", "text": "x is fine", "truncated": false}]
            }
        });
        let content: VizierRequestContent = serde_json::from_value(stored).unwrap();
        let text = content.to_string();
        assert!(text.starts_with("[Background report]") && text.contains("x is fine"), "{text}");
    }

    /// A dream request carries `Unattended` too, and must not be attributed to the
    /// scheduler — the content kind is not the discriminator anywhere in this feature.
    #[test]
    fn a_dream_request_is_not_attributed_to_the_scheduler() {
        let req = VizierRequest {
            timestamp: crate::time::now(),
            user: "agent-1".to_string(),
            content: VizierRequestContent::Unattended("extract insights".to_string()),
            ..Default::default()
        };

        let frontmatter = req.generate_frontmatter().unwrap();
        assert!(frontmatter.contains("sender: agent-1"), "{frontmatter}");
        assert!(!frontmatter.contains("scheduler"), "{frontmatter}");
    }

    fn client_event(source: Option<&str>, data: Option<serde_json::Value>) -> VizierRequest {
        VizierRequest {
            timestamp: crate::time::now(),
            user: "alice".to_string(),
            content: VizierRequestContent::ClientEvent(ClientEvent {
                text: "Submitted filters".into(),
                data,
                source_call_id: source.map(str::to_string),
                page: None,
            }),
            metadata: serde_json::json!({}),
            ..Default::default()
        }
    }

    /// The person stays the sender of a client event; `via` and `source_call` say where it
    /// came from.
    #[test]
    fn a_client_event_is_the_persons_message_via_the_client() {
        let frontmatter = client_event(Some("call-1"), None)
            .generate_frontmatter()
            .unwrap();
        assert!(frontmatter.contains("sender: alice"), "{frontmatter}");
        assert!(frontmatter.contains("via: client_event"), "{frontmatter}");
        assert!(frontmatter.contains("source_call: call-1"), "{frontmatter}");

        let frontmatter = client_event(None, None).generate_frontmatter().unwrap();
        assert!(!frontmatter.contains("source_call"), "{frontmatter}");
        assert!(!frontmatter.contains("page:"), "{frontmatter}");

        // Spec 063: an event from a page names the page and its version.
        let mut from_page = client_event(None, None);
        if let VizierRequestContent::ClientEvent(event) = &mut from_page.content {
            event.page = Some(PageSource { page_id: "pg_1".into(), version: 3 });
        }
        let frontmatter = from_page.generate_frontmatter().unwrap();
        assert!(frontmatter.contains("page: pg_1 v3"), "{frontmatter}");
    }

    #[test]
    fn a_client_event_reads_as_its_text_then_its_data() {
        let req = client_event(None, Some(serde_json::json!({ "quarter": 3 })));
        assert_eq!(
            req.content.to_string(),
            "Submitted filters\n\n```json\n{\"quarter\":3}\n```"
        );
        assert_eq!(req.content.kind(), "client_event");
        assert_eq!(
            client_event(None, None).content.to_string(),
            "Submitted filters"
        );
    }

    /// Declarations and the binding are never written out, so no stored request holds them.
    #[test]
    fn a_serialised_request_omits_the_client_fields() {
        let req: VizierRequest = serde_json::from_value(serde_json::json!({
            "timestamp": "2026-10-17T12:00:00Z",
            "user": "alice",
            "content": { "chat": "hi" },
            "metadata": {},
            "client_tools": [{ "name": "pick", "description": "d", "input_schema": { "type": "object" } }],
            "client_categories": [{ "name": "client" }],
        }))
        .unwrap();
        assert_eq!(req.client_tools.len(), 1);
        assert_eq!(req.client_categories.len(), 1);
        let out = serde_json::to_value(&req).unwrap();
        for key in ["client_tools", "client_categories", "client"] {
            assert!(out.get(key).is_none(), "{key} was serialised: {out}");
        }
    }

    /// What the next turn reads for an answered set: it is attributed to the person, marked as an
    /// answer to the set, and carries each question, the answer, the option's label and value, and
    /// who answered — different from the same words typed (FR-062, US6 #5).
    #[test]
    fn a_question_answer_reads_as_an_answer_not_as_typing() {
        use crate::questions::model::{Answer, AnswerState, AnswerValue, QuestionAnswer};

        let answer = QuestionAnswer {
            set_id: "set-123".into(),
            text: "Database: SQLite · Name: skipped".into(),
            answers: vec![
                Answer {
                    question_id: "db".into(),
                    state: AnswerState::Answered,
                    value: Some(AnswerValue::Text("sqlite".into())),
                    label: Some("SQLite".into()),
                },
                Answer::skipped("name"),
            ],
            answerer: Some("alice".into()),
            declined: false,
        };
        let request = VizierRequest {
            user: "alice".into(),
            content: VizierRequestContent::QuestionAnswer(answer),
            ..Default::default()
        };
        let prompt = request.to_prompt().unwrap();
        for needle in [
            "sender: alice",
            "via: question_answer",
            "question_set: set-123",
            "Database: SQLite",
            "\"question_id\":\"db\"",
            "\"value\":\"sqlite\"",
            "\"label\":\"SQLite\"",
            "\"state\":\"skipped\"",
            "\"answerer\":\"alice\"",
            "\"declined\":false",
        ] {
            assert!(prompt.contains(needle), "the prompt lacks {needle:?}:\n{prompt}");
        }

        // The same words typed by the person carry none of that.
        let typed = VizierRequest {
            user: "alice".into(),
            content: VizierRequestContent::Chat("Database: SQLite".into()),
            ..Default::default()
        };
        let typed = typed.to_prompt().unwrap();
        assert!(!typed.contains("question_answer") && !typed.contains("set-123"), "{typed}");
    }

    fn attached(filename: &str) -> VizierAttachment {
        VizierAttachment {
            filename: filename.into(),
            content: VizierAttachmentContent::Local(format!("/api/v1/files/{filename}")),
        }
    }

    #[test]
    fn a_request_without_attachments_has_no_note() {
        assert_eq!(attachments_note(&[]), None);
    }

    /// The block the turn puts on the model's message is the same one a replayed request
    /// carries in its prompt, so neither can drift from the other.
    #[test]
    fn the_note_names_every_attachment_with_its_mime_type() {
        let note = attachments_note(&[attached("notes.txt"), attached("cat.png")]).unwrap();
        assert!(note.starts_with("\n\n# Attached Files\n"), "{note}");
        assert!(note.contains("- notes.txt (text/plain)"), "{note}");
        assert!(note.contains("- cat.png (image/png)"), "{note}");
        assert!(note.contains("`read_document_file`") && note.contains("`read_image_file`"));
    }

    /// A replayed turn's request still carries its attachments, so its prompt already ends
    /// with this block — unchanged bytes, from the one function the live turn also uses.
    #[test]
    fn to_prompt_ends_with_the_note_for_a_request_that_holds_its_attachments() {
        let request = VizierRequest {
            user: "alice".into(),
            content: VizierRequestContent::Chat("summarise this".into()),
            attachments: vec![attached("notes.txt")],
            ..Default::default()
        };
        let prompt = request.to_prompt().unwrap();
        assert!(
            prompt.ends_with(&attachments_note(&request.attachments).unwrap()),
            "{prompt}"
        );

        let bare = VizierRequest {
            attachments: vec![],
            ..request
        };
        assert!(!bare.to_prompt().unwrap().contains("# Attached Files"));
    }

    /// Client context is for the turn that sent it and for no other. It rides the turn's context
    /// block (`system_prompt::context`), so the request text — which is what a later turn
    /// replays — must not mention it, in any spelling.
    #[test]
    fn to_prompt_never_carries_the_client_context() {
        let request = VizierRequest {
            user: "alice".into(),
            content: VizierRequestContent::Chat("draw me a diagram".into()),
            client_context: vec!["This client renders mermaid diagrams.".into()],
            ..Default::default()
        };
        let prompt = request.to_prompt().unwrap();
        assert!(prompt.contains("draw me a diagram"), "{prompt}");
        assert!(!prompt.contains("mermaid"), "{prompt}");
        assert!(!prompt.contains("Client Context"), "{prompt}");

        // The field is not stored away either: it stays on the request, so a resumed turn
        // rebuilds the same block and a round trip keeps it.
        let wire = serde_json::to_value(&request).unwrap();
        assert_eq!(wire["client_context"], serde_json::json!(["This client renders mermaid diagrams."]));
        let back: VizierRequest = serde_json::from_value(wire).unwrap();
        assert_eq!(back.client_context, request.client_context);
    }

    /// Every other request site, and every client that predates the field, sends none: the
    /// default is empty and an empty list is not serialised.
    #[test]
    fn client_context_defaults_to_none_and_is_omitted_when_empty() {
        let request = VizierRequest {
            user: "alice".into(),
            content: VizierRequestContent::Chat("hi".into()),
            ..Default::default()
        };
        assert!(request.client_context.is_empty());
        let wire = serde_json::to_value(&request).unwrap();
        assert!(wire.get("client_context").is_none(), "{wire}");
    }

    /// Spec 069: a platform request says whether its sender is proven.
    #[test]
    fn a_platform_request_says_whether_its_sender_is_verified() {
        for (verified, sender) in [(true, "rin"), (false, "Unregistered User")] {
            let request = VizierRequest {
                user: sender.into(),
                content: VizierRequestContent::Chat("hi".into()),
                verified: Some(verified),
                metadata: serde_json::json!({ "platform_user_id": "1" }),
                ..Default::default()
            };
            let frontmatter = request.generate_frontmatter().unwrap();
            assert!(frontmatter.contains(&format!("sender: {sender}")), "{frontmatter}");
            assert!(frontmatter.contains(&format!("verified: {verified}")), "{frontmatter}");

            // It survives the journal, so a resumed turn reads the same.
            let wire = serde_json::to_value(&request).unwrap();
            let back: VizierRequest = serde_json::from_value(wire).unwrap();
            assert_eq!(back.verified, Some(verified));

            let mid_turn = VizierRequest { mid_turn: true, ..request.clone() };
            let frontmatter = mid_turn.generate_frontmatter().unwrap();
            assert!(frontmatter.contains(&format!("verified: {verified}")), "{frontmatter}");
        }
    }

    /// Spec 069: every request that is not from a platform person reads as it always did,
    /// including one stored before the field existed.
    #[test]
    fn other_requests_carry_no_verified_line() {
        let old: VizierRequest = serde_json::from_value(serde_json::json!({
            "timestamp": "2026-11-04T00:00:00Z",
            "user": "@rin (DiscordId: 1)",
            "content": { "chat": "hello" },
            "metadata": {}
        }))
        .unwrap();
        assert_eq!(old.verified, None);
        assert!(serde_json::to_value(&old).unwrap().get("verified").is_none());

        let web = VizierRequest {
            user: "rin".into(),
            content: VizierRequestContent::Chat("hi".into()),
            ..Default::default()
        };
        let delivery = VizierRequest {
            content: VizierRequestContent::DetachedDelivery("done".into()),
            ..web.clone()
        };
        let woken = VizierRequest {
            content: VizierRequestContent::Woken("do it".into()),
            ..web.clone()
        };
        for request in [old, web, delivery, woken, scheduled()] {
            let frontmatter = request.generate_frontmatter().unwrap();
            assert!(!frontmatter.contains("verified"), "{frontmatter}");
        }
    }

    /// A turn's resolver over a real store, and the files behind it.
    fn stored() -> (crate::artifacts::Artifacts, FileManager, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::storage::sqlite::init_artifact_schema(&conn).unwrap();
        let storage = Arc::new(crate::storage::VizierStorage::new(
            crate::storage::sqlite::SqlStorage::new(crate::storage::sql::SqlStore::sqlite(conn)),
        ));
        let files = FileManager::new(dir.path(), Arc::new(LocalBlobStore::new(dir.path())));
        (crate::artifacts::Artifacts::new(storage, files.clone()), files, dir)
    }

    fn attached_as(filename: &str, content: VizierAttachmentContent) -> VizierAttachment {
        VizierAttachment { filename: filename.into(), content }
    }

    async fn sent(attachment: &VizierAttachment, resolver: &dyn AttachmentResolver) -> (String, Vec<u8>) {
        match attachment.to_part(resolver).await.unwrap() {
            Part::Attachment { mime, data, .. } => (mime, data),
            other => panic!("not sent as a file: {other:?}"),
        }
    }

    #[tokio::test]
    async fn model_image_large_ones_go_smaller_and_the_file_stays_whole() {
        let (artifacts, files, _dir) = stored();
        // A type that changes with the bytes: this PNG has no transparency, so it goes as a JPEG.
        let original = png(noise(3000, 1200));
        let record = files.upload("wide.png", original.clone()).await.unwrap();
        for content in [
            VizierAttachmentContent::Local(record.url.clone()),
            VizierAttachmentContent::Bytes(original.clone()),
            VizierAttachmentContent::Base64(
                base64::engine::general_purpose::STANDARD.encode(&original),
            ),
        ] {
            let (mime, data) = sent(&attached_as("wide.png", content), &artifacts).await;
            assert_eq!(mime, "image/jpeg");
            assert!(data.starts_with(&[0xff, 0xd8]) && data.len() < 3_750_000);
        }
        let upload = attached_as("wide.png", VizierAttachmentContent::Local(record.url));
        assert_eq!(files.resolve(&upload).await.unwrap().1, original, "tools read the original");
    }

    #[tokio::test]
    async fn model_image_small_ones_and_other_files_go_as_they_are() {
        let (artifacts, files, _dir) = stored();
        for (name, bytes, mime) in [
            ("small.png", png(noise(60, 40)), "image/png"),
            ("broken.jpg", b"not a picture".to_vec(), "image/jpeg"),
            ("notes.txt", b"words".to_vec(), "text/plain"),
        ] {
            let record = files.upload(name, bytes.clone()).await.unwrap();
            for content in
                [VizierAttachmentContent::Local(record.url), VizierAttachmentContent::Bytes(bytes.clone())]
            {
                assert_eq!(sent(&attached_as(name, content), &artifacts).await, (mime.to_string(), bytes.clone()));
            }
        }
    }

    #[tokio::test]
    async fn model_image_is_made_once_for_every_turn_that_sends_it() {
        let (artifacts, files, _dir) = stored();
        let record = files.upload("wide.jpg", jpeg(noise(3000, 400))).await.unwrap();
        let upload = attached_as("wide.jpg", VizierAttachmentContent::Local(record.url));
        let first = sent(&upload, &artifacts).await;
        assert_eq!(files.previews().made(), 1);
        assert_eq!(sent(&upload, &artifacts).await, first);
        assert_eq!(files.previews().made(), 1);
    }
}
