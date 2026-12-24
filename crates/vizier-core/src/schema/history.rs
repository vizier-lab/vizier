use chrono::{DateTime, Local};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::llm::types::{AssistantPart, Message, Part};
use crate::sandbox::ExecutionReport;
use crate::schema::{
    ReactionEntry, VizierRequest, VizierRequestContent, VizierResponse, VizierResponseContent,
    VizierSession,
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SessionHistory {
    pub uid: String,
    pub vizier_session: VizierSession,
    pub content: SessionHistoryContent,
    #[serde(default)]
    pub timestamp: DateTime<Local>,
    #[serde(default)]
    pub reactions: Vec<ReactionEntry>,
    /// Explicit ordering position within the agent's history, breaking the ties that
    /// `timestamp` alone leaves ambiguous — a turn's entries are all flushed in one tight
    /// loop, so sharing a millisecond is the normal case.
    ///
    /// Assigned by the storage layer on insert and never by a caller. `None` means the entry
    /// was recorded before the column existed; such entries are not retroactively ordered.
    /// It lives on the row rather than
    /// inside the serialized `data` blob, so reads read it from the column.
    #[serde(default)]
    pub seq: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, Clone, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[allow(clippy::large_enum_variant)]
pub enum SessionHistoryContent {
    Request(VizierRequest),
    Response(VizierResponse),
    AssistantMessage(String),
    ToolCall {
        call_id: String,
        name: String,
        arguments: serde_json::Value,
    },
    ToolResult {
        call_id: String,
        content: String,
    },
    Checkpoint(Option<String>),
    Command(String),
    /// A call the agent made to a tool the person's client declared,
    /// saved when it is made. The entry's uid is the call id.
    /// `outcome` and `state` change after the insert, so they live in `client_tool_call`
    /// and are filled in on every read, never written into the stored blob.
    ClientToolCall {
        name: String,
        category: String,
        tool: String,
        arguments: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<ClientCallOutcome>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<serde_json::Value>,
    },
    /// What the model was thinking before the narration, tool calls or reply that follow, in the
    /// form its provider gives out. Only the chat's own page shows it: it is never searched,
    /// shared or posted to a channel, and only the model that wrote it may be sent it back.
    Reasoning {
        text: String,
        provider: String,
        model: String,
    },
    /// Memory passages the agent was given or went looking for during a turn.
    /// No longer written: kept so rows saved before can
    /// still be read (#82). Never part of the model's input.
    Recall {
        origin: RecallOrigin,
        passages: Vec<RecalledPassage>,
    },
    /// A question set the agent asked, saved when it is
    /// presented. Its uid **is** the set id. `state`, `answers` and `answerer` change after the
    /// insert, so they live in `question_set` and are filled in on every read, exactly as
    /// `ClientToolCall`'s `outcome` and `state` are.
    QuestionSet {
        set_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
        questions: Vec<crate::questions::model::Question>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submit_label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dismiss_label: Option<String>,
        state: crate::questions::model::QuestionState,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answers: Option<Vec<crate::questions::model::Answer>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answerer: Option<String>,
    },
    /// A version of an interactive page the agent drew, saved
    /// when the version is created; the WebUI draws the page from it. `verification` changes
    /// after the insert, so it lives in `ui_page_version` and is filled in on every read, as
    /// `ClientToolCall`'s outcome is. Never part of the model's input: the tool's result is.
    UiPage {
        page_id: String,
        version: u32,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verification: Option<serde_json::Value>,
    },
    /// An ask for a sensitive value. Says that one was
    /// requested, why, and what came of it — **never the value**. Its `state` is
    /// filled at read time from `sensitive_ask`.
    SensitiveAsk {
        ask_id: String,
        purpose: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        state: crate::questions::model::AskState,
    },
}

/// One provider's model, as history names the writer of a thought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

/// Who wrote a history entry's searchable text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAuthor {
    Person,
    Agent,
}

impl TextAuthor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Agent => "agent",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "person" => Some(Self::Person),
            "agent" => Some(Self::Agent),
            _ => None,
        }
    }
}

impl SessionHistoryContent {
    /// What a person typed or said, or what the agent answered: the text search looks in.
    /// Scheduled prompts, commands, tool calls and their output are not conversation.
    pub fn searchable_text(&self) -> Option<(TextAuthor, &str)> {
        let (author, text) = match self {
            Self::Request(request) => (
                TextAuthor::Person,
                match &request.content {
                    VizierRequestContent::Chat(text)
                    | VizierRequestContent::Prompt(text)
                    | VizierRequestContent::SilentRead(text) => text,
                    VizierRequestContent::AudioChat(_, Some(text))
                    | VizierRequestContent::AudioPrompt(_, Some(text)) => text,
                    _ => return None,
                },
            ),
            Self::Response(response) => (
                TextAuthor::Agent,
                match &response.content {
                    VizierResponseContent::Message { content, .. } => content,
                    VizierResponseContent::AudioReply(_, Some(text), _) => text,
                    _ => return None,
                },
            ),
            Self::AssistantMessage(text) => (TextAuthor::Agent, text),
            _ => return None,
        };
        (!text.trim().is_empty()).then_some((author, text.as_str()))
    }

    /// Every attachment this entry carries, whether on a request, a reply or an audio reply:
    /// one helper for reference writing and availability filling.
    pub fn attachments(&self) -> Vec<&crate::schema::VizierAttachment> {
        match self {
            Self::Request(request) => request.attachments.iter().collect(),
            Self::Response(response) => {
                let mut attachments: Vec<&crate::schema::VizierAttachment> =
                    response.attachments.iter().collect();
                if let crate::schema::VizierResponseContent::AudioReply(attachment, ..) =
                    &response.content
                {
                    attachments.push(attachment);
                }
                attachments
            }
            _ => vec![],
        }
    }

    pub fn attachments_mut(&mut self) -> Vec<&mut crate::schema::VizierAttachment> {
        match self {
            Self::Request(request) => request.attachments.iter_mut().collect(),
            Self::Response(response) => {
                let audio = match &mut response.content {
                    crate::schema::VizierResponseContent::AudioReply(attachment, ..) => {
                        Some(attachment)
                    }
                    _ => None,
                };
                let mut attachments: Vec<&mut crate::schema::VizierAttachment> =
                    response.attachments.iter_mut().collect();
                if let Some(attachment) = audio {
                    attachments.push(attachment);
                }
                attachments
            }
            _ => vec![],
        }
    }
}

/// How recalled passages reached the turn.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RecallOrigin {
    /// Retrieved automatically from the message, before the first model call.
    Auto,
    /// Returned by a `memory_search` call.
    Search,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RecalledPassage {
    pub bundle: String,
    pub path: String,
    pub ordinal: u32,
    pub score: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// How a client tool call ended, or `Pending` while it is in flight.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ClientCallOutcome {
    Pending,
    Ok {
        result: serde_json::Value,
    },
    Error {
        message: String,
    },
    Disconnected,
    Timeout,
    Cancelled,
    Interrupted,
    /// Waiting for a client to reconnect (a deferrable tool's call made while none was
    /// connected). The one status that is not final.
    Deferred,
}

impl ClientCallOutcome {
    /// The `client_tool_call.status` column's value.
    pub fn status(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ok { .. } => "ok",
            Self::Error { .. } => "error",
            Self::Disconnected => "disconnected",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
            Self::Deferred => "deferred",
        }
    }

    /// The `client_tool_call.detail` column's value: the result or the error message.
    pub fn detail(&self) -> Option<serde_json::Value> {
        match self {
            Self::Ok { result } => Some(result.clone()),
            Self::Error { message } => Some(serde_json::Value::String(message.clone())),
            _ => None,
        }
    }

    /// Back from the two columns; an unknown status reads as interrupted.
    pub fn from_columns(status: &str, detail: Option<serde_json::Value>) -> Self {
        match status {
            "pending" => Self::Pending,
            "ok" => Self::Ok {
                result: detail.unwrap_or(serde_json::Value::Null),
            },
            "error" => Self::Error {
                message: match detail {
                    Some(serde_json::Value::String(message)) => message,
                    Some(other) => other.to_string(),
                    None => String::new(),
                },
            },
            "disconnected" => Self::Disconnected,
            "timeout" => Self::Timeout,
            "cancelled" => Self::Cancelled,
            "deferred" => Self::Deferred,
            _ => Self::Interrupted,
        }
    }
}

/// Convert model messages to SessionHistoryContent entries (one-to-one, contract S4).
/// - `Message::ToolResult` → ToolResult entry
/// - `Message::Assistant` with tool calls → AssistantMessage (its narration, if any), then a
///   ToolCall entry per call
/// - `Message::Assistant` with text only → Response entry (final)
/// - System and user messages → skipped (the caller records the request itself)
/// - Readable reasoning → a Reasoning entry ahead of the rest of its message, with `by`, the
///   model that wrote it. What only the provider can read (signatures, encrypted items) stays
///   in memory for the turn.
pub fn messages_to_history_entries(messages: &[Message], by: &ModelRef) -> Vec<SessionHistoryContent> {
    let mut entries = Vec::new();

    for msg in messages {
        match msg {
            Message::System(_) | Message::User(_) => {}
            Message::ToolResult { call_id, content, .. } => {
                entries.push(SessionHistoryContent::ToolResult {
                    call_id: call_id.clone(),
                    content: parts_text(content),
                });
            }
            Message::Assistant(content) => {
                // Collected before anything is pushed, because the narration entry has to
                // land *before* the tool calls it accompanies: `history_entries_to_messages`
                // merges narration into the assistant message its tool calls flush as, and
                // it can only merge text it has already seen.
                let mut text_parts = Vec::new();
                let mut calls = Vec::new();
                let mut thoughts = Vec::new();

                for item in content {
                    match item {
                        AssistantPart::Text(text) => text_parts.push(text.clone()),
                        AssistantPart::ToolCall {
                            id,
                            name,
                            arguments,
                            ..
                        } => calls.push(SessionHistoryContent::ToolCall {
                            call_id: id.clone(),
                            name: name.clone(),
                            arguments: arguments.clone(),
                        }),
                        AssistantPart::Reasoning { text, .. } => {
                            if !text.trim().is_empty() {
                                thoughts.push(text.as_str());
                            }
                        }
                    }
                }

                if !thoughts.is_empty() {
                    entries.push(SessionHistoryContent::Reasoning {
                        text: thoughts.join("\n\n"),
                        provider: by.provider.clone(),
                        model: by.model.clone(),
                    });
                }

                let has_tool_calls = !calls.is_empty();

                if !text_parts.is_empty() {
                    let text = text_parts.join("\n");
                    if has_tool_calls {
                        // Intermediate text during tool calling. Some models send a bare "\n\n"
                        // beside every call: that says nothing, and saved it would show as an
                        // empty message splitting the turn's work apart.
                        if !text.trim().is_empty() {
                            entries.push(SessionHistoryContent::AssistantMessage(text));
                        }
                    } else {
                        // Final response
                        entries.push(SessionHistoryContent::Response(VizierResponse {
                            timestamp: crate::time::now(),
                            content: VizierResponseContent::Message {
                                content: text,
                                stats: None,
                            },
                            attachments: vec![],
                            ..Default::default()
                        }));
                    }
                }

                entries.extend(calls);
            }
        }
    }

    entries
}

/// Convert SessionHistory entries back to model messages. Consecutive ToolCall entries (with
/// the narration before them) become one assistant message; each ToolResult is its own
/// `Message::ToolResult`, and dialects group them as their wire format needs. Reasoning is left
/// out: see [`history_entries_for_model`].
pub fn history_entries_to_messages(entries: &[SessionHistory]) -> Vec<Message> {
    history_entries_for_model(entries, None)
}

/// [`history_entries_to_messages`] with the reasoning `reads_back` wrote itself. `None` for a
/// model that takes none back, which is most of them: a provider may refuse another model's.
pub fn history_entries_for_model(
    entries: &[SessionHistory],
    reads_back: Option<&ModelRef>,
) -> Vec<Message> {
    let mut messages = Vec::new();
    let mut thought: Option<AssistantPart> = None;
    let mut pending_text: Option<String> = None;
    let mut pending_tool_calls: Vec<AssistantPart> = Vec::new();
    // Calls with no result yet, and what was read while they ran. A Workspace message another
    // member wrote during a tool call keeps the time it was written, so it sorts between the
    // call and its result; a provider refuses a user message there, so it waits for the results.
    let mut open_calls: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut held: Vec<Message> = Vec::new();
    // The last message came from a request saved at a round boundary (a delivery, or a message
    // read mid-turn, spec 062). The live turn sent everything that arrived at one boundary as one
    // user message, so the replay joins them the same way.
    let mut after_boundary_request = false;

    for entry in entries {
        let joins_boundary = std::mem::take(&mut after_boundary_request);
        match &entry.content {
            SessionHistoryContent::Request(req) if !open_calls.is_empty() => {
                if let Ok(text) = req.to_prompt()
                    && !text.is_empty()
                {
                    held.push(Message::User(vec![Part::Text(text)]));
                }
            }
            SessionHistoryContent::Request(req) => {
                flush_pending_tool_calls(&mut thought, &mut pending_text, &mut pending_tool_calls, &mut messages);
                // A turn stopped right after its thought left it with nothing to open.
                thought = None;

                if let Ok(text) = req.to_prompt()
                    && !text.is_empty()
                {
                    match messages.last_mut() {
                        Some(Message::User(parts)) if joins_boundary && !req.opens_turn() => {
                            parts.push(Part::Text(text));
                        }
                        _ => messages.push(Message::User(vec![Part::Text(text)])),
                    }
                    after_boundary_request = !req.opens_turn();
                }
            }
            SessionHistoryContent::Response(res) => {
                flush_pending_tool_calls(&mut thought, &mut pending_text, &mut pending_tool_calls, &mut messages);
                // A turn that ended leaves nothing to wait for.
                open_calls.clear();
                messages.append(&mut held);

                match &res.content {
                    VizierResponseContent::Message { content, .. } => {
                        if !content.is_empty() {
                            let text = AssistantPart::Text(content.clone());
                            messages.push(Message::Assistant(
                                thought.take().into_iter().chain([text]).collect(),
                            ));
                        }
                    }
                    VizierResponseContent::Error { kind, message } => {
                        messages.push(Message::User(vec![Part::Text(format!(
                            "[Error: {}] {}",
                            kind.as_str(),
                            message
                        ))]));
                    }
                    _ => {}
                }
            }
            SessionHistoryContent::AssistantMessage(text) => {
                // Narration is held, not pushed. The model sent it as one assistant message
                // carrying a text block alongside its tool_use blocks, and replay has to
                // reconstruct that: pushing it on its own would emit either two consecutive
                // assistant messages or a message between a tool call and its result, both
                // of which providers reject.
                flush_pending_tool_calls(&mut thought, &mut pending_text, &mut pending_tool_calls, &mut messages);

                // Saved before blank narration was dropped: it says nothing to the model either.
                if !text.trim().is_empty() {
                    pending_text = Some(text.clone());
                }
            }
            SessionHistoryContent::ToolCall {
                call_id,
                name,
                arguments,
            } => {
                open_calls.insert(call_id.as_str());
                pending_tool_calls.push(AssistantPart::ToolCall {
                    id: call_id.clone(),
                    name: name.clone(),
                    arguments: arguments.clone(),
                    provider_data: None,
                });
            }
            SessionHistoryContent::ToolResult { call_id, content } => {
                flush_pending_tool_calls(&mut thought, &mut pending_text, &mut pending_tool_calls, &mut messages);
                // The uid is what a pruning placeholder names.
                messages.push(Message::ToolResult {
                    call_id: call_id.clone(),
                    content: vec![Part::Text(content.clone())],
                    record: Some(entry.uid.clone()),
                });
                open_calls.remove(call_id.as_str());
                if open_calls.is_empty() {
                    messages.append(&mut held);
                }
            }
            SessionHistoryContent::Reasoning { text, provider, model } => {
                flush_pending_tool_calls(
                    &mut thought,
                    &mut pending_text,
                    &mut pending_tool_calls,
                    &mut messages,
                );
                // Held for the message it opens, as narration is.
                thought = reads_back
                    .filter(|m| m.provider == *provider && m.model == *model)
                    .map(|_| AssistantPart::Reasoning { text: text.clone(), provider_data: None });
            }
            SessionHistoryContent::Checkpoint(_) => {
                // Skip checkpoint entries - they are metadata, not conversation messages
            }
            SessionHistoryContent::Command(_) => {
                // Skip command entries - they are for display only, not agent context
            }
            SessionHistoryContent::Recall { .. } => {
                // Display only: what was recalled is already in the turn's context or tool
                // results, and replaying it would show the model the same passages twice.
            }
            SessionHistoryContent::ClientToolCall { .. } => {
                // Skipped without flushing anything: the turn's own `execute_python` report
                // already tells the model what it called, and a page's HTML (up to 256 KB)
                // must not be re-read on every later turn.
            }
            SessionHistoryContent::QuestionSet { .. } => {
                // Display only. The answers reach the model as the person's `QuestionAnswer`
                // request — replayed here as well, a set would show the model a question it
                // asked as if the person had typed it.
            }
            SessionHistoryContent::SensitiveAsk { .. } => {
                // Display only, and deliberately so: the record exists to tell a person that a
                // value was requested. Replaying it would tell the agent nothing new.
            }
            SessionHistoryContent::UiPage { .. } => {
                // Display only: the `ui_render` call's result already told the model what it
                // drew, and the page's HTML must not be re-read on every later turn.
            }
        }
    }

    flush_pending_tool_calls(&mut thought, &mut pending_text, &mut pending_tool_calls, &mut messages);
    messages.append(&mut held);

    repair_tool_pairing(messages)
}

/// Splits a session's history at the `Request` entry with `request_uid`: what came before,
/// the request itself, and what came after (the steps taken on it so far).
pub fn split_at_request<'a>(
    entries: &'a [SessionHistory],
    request_uid: &str,
) -> Option<(
    &'a [SessionHistory],
    &'a SessionHistory,
    &'a [SessionHistory],
)> {
    let at = entries.iter().position(|e| {
        e.uid == request_uid && matches!(e.content, SessionHistoryContent::Request(_))
    })?;
    Some((&entries[..at], &entries[at], &entries[at + 1..]))
}

/// The `call_id`s of the tool calls in `entries_after_request` that no later `ToolResult`
/// answers, in call order. A result that comes before its call does not answer it.
pub fn open_tool_calls(entries_after_request: &[SessionHistory]) -> Vec<String> {
    let mut open: Vec<String> = Vec::new();
    for entry in entries_after_request {
        match &entry.content {
            SessionHistoryContent::ToolCall { call_id, .. } => open.push(call_id.clone()),
            SessionHistoryContent::ToolResult { call_id, .. } => open.retain(|id| id != call_id),
            _ => {}
        }
    }
    open
}

/// What a tool call with no recorded result replays as. Sessions saved before turns sealed
/// their own tool calls (`seal_tool_calls`) can hold calls whose results were never stored.
const NO_RESULT_RECORDED: &str = "[no result recorded: the turn ended before this tool returned]";

/// The ids of the tool calls an assistant message makes.
pub fn tool_call_ids(message: &Message) -> Vec<String> {
    let Message::Assistant(content) = message else {
        return vec![];
    };
    content
        .iter()
        .filter_map(|item| match item {
            AssistantPart::ToolCall { id, .. } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

fn result_id(message: &Message) -> Option<&str> {
    match message {
        Message::ToolResult { call_id, .. } => Some(call_id),
        _ => None,
    }
}

/// Answers every tool call of the last assistant message that has no result yet.
///
/// A turn that fails part-way through its tool calls would otherwise leave a `tool_use` with
/// no `tool_result` after it, which every later request replays and the provider rejects, so
/// the session can never continue. `completed` holds the results that came back before the
/// failure; each call still unanswered after them gets `reason` as its result.
pub fn seal_tool_calls(history: &mut Vec<Message>, completed: Vec<Message>, reason: &str) {
    let Some(index) = history
        .iter()
        .rposition(|message| matches!(message, Message::Assistant(_)))
    else {
        return;
    };

    let mut answered: Vec<String> = history[index + 1..]
        .iter()
        .filter_map(result_id)
        .map(str::to_string)
        .collect();
    answered.extend(completed.iter().filter_map(result_id).map(str::to_string));

    let calls = tool_call_ids(&history[index]);
    history.extend(completed);
    for id in calls {
        if !answered.contains(&id) {
            history.push(Message::tool_result(
                id,
                format!("[tool did not return: {reason}]"),
            ));
        }
    }
}

/// Makes every assistant tool call be followed directly by a result for each of its ids, and
/// drops tool results that answer no call just before them.
///
/// Providers reject either shape, and a stored history holding one fails every turn after it.
/// This repairs the replay only; the stored entries are left as they are.
fn repair_tool_pairing(messages: Vec<Message>) -> Vec<Message> {
    let mut repaired = Vec::with_capacity(messages.len());
    let mut expected: Vec<String> = vec![];

    for message in messages {
        if let Some(id) = result_id(&message) {
            if let Some(position) = expected.iter().position(|call| call == id) {
                expected.remove(position);
                repaired.push(message);
            }
            continue;
        }
        // Missing results go right after the ones that did come back, ahead of anything else:
        // a tool result has to follow its call.
        repaired.extend(
            expected
                .drain(..)
                .map(|id| Message::tool_result(id, NO_RESULT_RECORDED)),
        );
        expected = tool_call_ids(&message);
        repaired.push(message);
    }

    repaired.extend(
        expected
            .drain(..)
            .map(|id| Message::tool_result(id, NO_RESULT_RECORDED)),
    );

    repaired
}

/// One assistant message out of the narration and the tool calls that came with it.
///
/// Narration leads, tool calls follow, which is the shape the model sent. Narration with no
/// tool calls after it — a turn that ended there — still becomes a message of its own, so
/// nothing recorded is silently dropped.
///
/// `thought` opens the message, and waits when there is no message yet: it may belong to the
/// narration or the reply about to be read.
fn flush_pending_tool_calls(
    thought: &mut Option<AssistantPart>,
    text: &mut Option<String>,
    calls: &mut Vec<AssistantPart>,
    messages: &mut Vec<Message>,
) {
    if calls.is_empty() && text.is_none() {
        return;
    }

    let mut content: Vec<AssistantPart> = Vec::with_capacity(calls.len() + 2);
    content.extend(thought.take());
    content.extend(text.take().map(AssistantPart::Text));
    content.append(calls);
    messages.push(Message::Assistant(content));
}

fn parts_text(content: &[Part]) -> String {
    content
        .iter()
        .filter_map(Part::text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// A message as the provider should receive it, leaving the record kept in storage
/// (and shown in the WebUI) untouched.
///
/// Today this only narrows `execute_python` reports to
/// [`ExecutionReport::model_view`]. It is applied per request rather than where the
/// tool result is built, because that same value is what gets persisted: the agent
/// loop hands `full_history` to storage and the output of this function to the model.
pub fn message_for_model(message: &Message) -> Message {
    let Message::ToolResult {
        call_id,
        content,
        record,
    } = message
    else {
        return message.clone();
    };
    // A cheap pre-check, so an ordinary tool result is never parsed as JSON.
    if !content
        .iter()
        .any(|p| p.text().is_some_and(|t| t.contains("\"tool_calls\"")))
    {
        return message.clone();
    }

    let narrowed = content
        .iter()
        .map(|part| match part {
            Part::Text(text) => serde_json::from_str(text)
                .ok()
                .as_ref()
                .and_then(ExecutionReport::model_view)
                .and_then(|view| serde_json::to_string(&view).ok())
                .map_or_else(|| part.clone(), Part::Text),
            other => other.clone(),
        })
        .collect();
    Message::ToolResult {
        call_id: call_id.clone(),
        content: narrowed,
        record: record.clone(),
    }
}

/// [`message_for_model`] over a whole history.
pub fn messages_for_model(messages: &[Message]) -> Vec<Message> {
    messages.iter().map(message_for_model).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tool_result(id: &str, text: &str) -> Message {
        Message::tool_result(id, text)
    }

    fn report_json() -> String {
        json!({
            "ok": true,
            "result": { "hits": 2 },
            "stdout": "",
            "tool_calls": [{
                "seq": 1,
                "name": "memory_read",
                "arguments": { "query": "rust releases" },
                "ok": true,
                "duration_ms": 12,
            }],
            "duration_ms": 34,
        })
        .to_string()
    }

    fn first_tool_result_text(message: &Message) -> String {
        let Message::ToolResult { content, .. } = message else {
            panic!("expected a tool result");
        };
        parts_text(content)
    }

    #[test]
    fn a_report_reaches_the_model_without_nested_arguments() {
        let message = tool_result("call-1", &report_json());
        let narrowed = message_for_model(&message);

        let value: serde_json::Value =
            serde_json::from_str(&first_tool_result_text(&narrowed)).unwrap();
        assert!(
            !value["tool_calls"][0]
                .as_object()
                .unwrap()
                .contains_key("arguments")
        );
        assert_eq!(value["result"]["hits"], 2);

        // The message the agent loop keeps for storage is not modified.
        let original: serde_json::Value =
            serde_json::from_str(&first_tool_result_text(&message)).unwrap();
        assert_eq!(
            original["tool_calls"][0]["arguments"]["query"],
            "rust releases"
        );
    }

    #[test]
    fn an_ordinary_tool_result_passes_through_untouched() {
        for text in [r#"{"slug":"a-memory"}"#, "plain text", ""] {
            let message = tool_result("call-1", text);
            assert_eq!(first_tool_result_text(&message_for_model(&message)), text);
        }
    }

    #[test]
    fn a_tool_result_that_only_mentions_tool_calls_is_left_alone() {
        // Passes the cheap pre-check, then fails `looks_like`.
        let text = r#"{"note":"see \"tool_calls\" in the spec"}"#;
        let message = tool_result("call-1", text);
        assert_eq!(first_tool_result_text(&message_for_model(&message)), text);
    }

    #[test]
    fn non_tool_messages_and_ids_are_preserved() {
        let assistant = Message::assistant_text("hello");
        assert_eq!(message_for_model(&assistant), assistant);

        let narrowed = message_for_model(&tool_result("call-7", &report_json()));
        assert_eq!(result_id(&narrowed), Some("call-7"));
    }

    #[test]
    fn messages_for_model_maps_a_whole_history() {
        let history = vec![
            Message::user_text("what changed?").unwrap(),
            tool_result("call-1", &report_json()),
        ];
        let narrowed = messages_for_model(&history);

        assert_eq!(narrowed.len(), 2);
        let value: serde_json::Value =
            serde_json::from_str(&first_tool_result_text(&narrowed[1])).unwrap();
        assert!(
            !value["tool_calls"][0]
                .as_object()
                .unwrap()
                .contains_key("arguments")
        );
    }
    // ---------------------------------------------------------------------------------
    // Narration: recording intermediate assistant text, and replaying it as a shape a
    // provider accepts. See `specs/010-webui-reasoning-display/contracts/history-api.md` §3.
    // ---------------------------------------------------------------------------------

    fn call_part(id: &str) -> AssistantPart {
        AssistantPart::ToolCall {
            id: id.to_string(),
            name: "memory_search".to_string(),
            arguments: json!({ "query": "rust releases" }),
            provider_data: None,
        }
    }

    fn narrated_turn() -> Message {
        Message::Assistant(vec![
            AssistantPart::Text("Let me check the archives.".to_string()),
            call_part("call-1"),
        ])
    }

    fn read_while_working(text: &str) -> SessionHistoryContent {
        SessionHistoryContent::Request(crate::schema::VizierRequest {
            user: "owo".into(),
            content: crate::schema::VizierRequestContent::SilentRead(text.into()),
            ..Default::default()
        })
    }

    fn call(id: &str) -> SessionHistoryContent {
        SessionHistoryContent::ToolCall { call_id: id.into(), name: "execute_python".into(), arguments: serde_json::json!({}) }
    }

    fn result(id: &str) -> SessionHistoryContent {
        SessionHistoryContent::ToolResult { call_id: id.into(), content: "ok".into() }
    }

    /// `(role, tool call count)` per message, which is what a provider's ordering rule looks at.
    fn shape(messages: &[Message]) -> Vec<(&'static str, usize)> {
        messages
            .iter()
            .map(|m| match m {
                Message::User(_) => ("user", 0),
                Message::Assistant(parts) => (
                    "assistant",
                    parts.iter().filter(|p| matches!(p, AssistantPart::ToolCall { .. })).count(),
                ),
                _ => ("result", 0),
            })
            .collect()
    }

    /// A Workspace message written during a tool call keeps its time, so it is stored between the
    /// call and its result. Replayed there, providers refuse the whole conversation.
    #[test]
    fn a_message_read_during_a_tool_call_replays_after_its_result() {
        let entries: Vec<_> = [call("c1"), read_while_working("from owo"), result("c1")].map(entry).into();
        assert_eq!(shape(&history_entries_to_messages(&entries)), [("assistant", 1), ("result", 0), ("user", 0)]);
    }

    #[test]
    fn a_message_read_during_parallel_calls_waits_for_every_result() {
        let entries: Vec<_> =
            [call("c1"), call("c2"), read_while_working("from owo"), result("c1"), result("c2")].map(entry).into();
        assert_eq!(
            shape(&history_entries_to_messages(&entries)),
            [("assistant", 2), ("result", 0), ("result", 0), ("user", 0)]
        );
    }

    #[test]
    fn a_message_read_during_a_call_that_never_finished_is_not_lost() {
        // Replay seals the open call, and the message still comes after it.
        let entries: Vec<_> = [call("c1"), read_while_working("from owo")].map(entry).into();
        assert_eq!(shape(&history_entries_to_messages(&entries)), [("assistant", 1), ("result", 0), ("user", 0)]);
    }

    #[test]
    fn blank_narration_beside_a_call_is_neither_saved_nor_replayed() {
        let saved: Vec<_> = [SessionHistoryContent::AssistantMessage("\n\n".into()), call("c1"), result("c1")].map(entry).into();
        let replayed = history_entries_to_messages(&saved);
        let Message::Assistant(parts) = &replayed[0] else { panic!("expected the call first") };
        assert!(parts.iter().all(|p| matches!(p, AssistantPart::ToolCall { .. })), "{parts:?}");
    }

    #[test]
    fn a_replayed_result_carries_the_uid_it_was_saved_under() {
        let mut result = result_entry("c1", "done");
        result.uid = "h-42".to_string();
        let replayed = history_entries_to_messages(&[call_entry("c1"), result]);
        let Some(Message::ToolResult { record, .. }) = replayed.get(1) else {
            panic!("expected the result second: {replayed:?}")
        };
        assert_eq!(record.as_deref(), Some("h-42"));
    }

    fn entry(content: SessionHistoryContent) -> SessionHistory {
        SessionHistory {
            uid: "uid".to_string(),
            vizier_session: VizierSession(
                "agent".to_string(),
                crate::schema::VizierChannelId::System,
                None,
            ),
            content,
            timestamp: crate::time::now(),
            reactions: vec![],
            seq: None,
        }
    }

    /// spec 062 R6: what arrived at one boundary (a delivery, then messages read mid-turn) is
    /// replayed as the one user message the live turn sent, never as adjacent user messages.
    #[test]
    fn a_boundary_replays_as_one_user_message() {
        let request = |content, mid_turn| {
            entry(SessionHistoryContent::Request(VizierRequest {
                content,
                mid_turn,
                metadata: serde_json::json!({}),
                ..Default::default()
            }))
        };
        let chat = |text: &str, mid_turn| {
            request(
                crate::schema::VizierRequestContent::Chat(text.into()),
                mid_turn,
            )
        };
        let entries = vec![
            chat("refactor auth", false),
            entry(SessionHistoryContent::ToolCall {
                call_id: "c1".into(),
                name: "execute_python".into(),
                arguments: serde_json::json!({}),
            }),
            entry(SessionHistoryContent::ToolResult {
                call_id: "c1".into(),
                content: "ok".into(),
            }),
            request(
                crate::schema::VizierRequestContent::DetachedDelivery(
                    "[Background work finished]".into(),
                ),
                false,
            ),
            chat("keep the old token format", true),
            chat("and the logs", true),
            entry(SessionHistoryContent::Response(VizierResponse {
                content: VizierResponseContent::Message {
                    content: "done".into(),
                    stats: None,
                },
                ..Default::default()
            })),
            // A later turn's own message opens a new user message.
            chat("thanks", false),
        ];
        let messages = history_entries_to_messages(&entries);
        let users: Vec<Vec<String>> = messages
            .iter()
            .filter_map(|m| match m {
                Message::User(parts) => Some(
                    parts
                        .iter()
                        .map(|p| match p {
                            Part::Text(t) => t.rsplit("---\n\n").next().unwrap_or(t).to_string(),
                            _ => String::new(),
                        })
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(
            users,
            vec![
                vec!["refactor auth".to_string()],
                vec![
                    "[Background work finished]".to_string(),
                    "keep the old token format".to_string(),
                    "and the logs".to_string(),
                ],
                vec!["thanks".to_string()],
            ]
        );
    }

    fn kinds(entries: &[SessionHistoryContent]) -> Vec<&'static str> {
        entries
            .iter()
            .map(|e| match e {
                SessionHistoryContent::Request(_) => "Request",
                SessionHistoryContent::Response(_) => "Response",
                SessionHistoryContent::AssistantMessage(_) => "AssistantMessage",
                SessionHistoryContent::Reasoning { .. } => "Reasoning",
                SessionHistoryContent::ToolCall { .. } => "ToolCall",
                SessionHistoryContent::ToolResult { .. } => "ToolResult",
                SessionHistoryContent::Checkpoint(_) => "Checkpoint",
                SessionHistoryContent::Command(_) => "Command",
                SessionHistoryContent::ClientToolCall { .. } => "ClientToolCall",
                SessionHistoryContent::Recall { .. } => "Recall",
                SessionHistoryContent::QuestionSet { .. } => "QuestionSet",
                SessionHistoryContent::SensitiveAsk { .. } => "SensitiveAsk",
                SessionHistoryContent::UiPage { .. } => "UiPage",
            })
            .collect()
    }

    /// FR-011. The replay accumulator can only merge narration it has already seen by the
    /// time the tool calls arrive, so the write order is a hard precondition of H14.
    #[test]
    fn narration_is_recorded_before_the_tool_calls_it_accompanies() {
        let entries = messages_to_history_entries(&[narrated_turn()], &writer());
        assert_eq!(kinds(&entries), vec!["AssistantMessage", "ToolCall"]);
    }

    #[test]
    fn tool_results_and_reasoning_map_one_to_one() {
        let entries = messages_to_history_entries(&[
            Message::Assistant(vec![
                AssistantPart::Reasoning {
                    text: "hidden".into(),
                    provider_data: None,
                },
                call_part("a"),
                call_part("b"),
            ]),
            tool_result("a", "one"),
            tool_result("b", "two"),
        ], &writer());
        assert_eq!(
            kinds(&entries),
            vec!["Reasoning", "ToolCall", "ToolCall", "ToolResult", "ToolResult"]
        );
    }

    /// H14, H15, H16.
    #[test]
    fn a_narrated_tool_turn_replays_as_one_assistant_message() {
        let history = vec![
            entry(SessionHistoryContent::AssistantMessage(
                "Let me check the archives.".to_string(),
            )),
            entry(SessionHistoryContent::ToolCall {
                call_id: "call-1".to_string(),
                name: "memory_search".to_string(),
                arguments: json!({ "query": "rust releases" }),
            }),
            entry(SessionHistoryContent::ToolResult {
                call_id: "call-1".to_string(),
                content: "two hits".to_string(),
            }),
        ];

        let messages = history_entries_to_messages(&history);

        // H14: exactly one assistant message, text first, then its tool call.
        assert_eq!(
            messages.len(),
            2,
            "expected one assistant message then its result"
        );
        let Message::Assistant(blocks) = &messages[0] else {
            panic!("expected an assistant message first");
        };
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0],
            AssistantPart::Text("Let me check the archives.".to_string()),
            "narration leads"
        );
        assert!(matches!(blocks[1], AssistantPart::ToolCall { .. }));

        // H15: no two consecutive assistant messages.
        for pair in messages.windows(2) {
            assert!(
                !matches!(
                    (&pair[0], &pair[1]),
                    (Message::Assistant(_), Message::Assistant(_))
                ),
                "two consecutive assistant messages were emitted"
            );
        }

        // H16: every tool result follows the assistant message carrying its call.
        assert_paired(&messages);
    }

    /// H17, FR-013. The regression guard: the change has to be invisible for every
    /// conversation recorded before it, none of which contains an `AssistantMessage`.
    #[test]
    fn history_without_narration_replays_unchanged() {
        let history = vec![
            entry(SessionHistoryContent::ToolCall {
                call_id: "call-1".to_string(),
                name: "memory_search".to_string(),
                arguments: json!({ "query": "rust releases" }),
            }),
            entry(SessionHistoryContent::ToolResult {
                call_id: "call-1".to_string(),
                content: "two hits".to_string(),
            }),
            entry(SessionHistoryContent::Response(VizierResponse {
                timestamp: crate::time::now(),
                content: VizierResponseContent::Message {
                    content: "Two releases.".to_string(),
                    stats: None,
                },
                attachments: vec![],
                ..Default::default()
            })),
        ];

        let messages = history_entries_to_messages(&history);

        assert_eq!(messages.len(), 3);
        let Message::Assistant(blocks) = &messages[0] else {
            panic!("expected the tool call as an assistant message");
        };
        assert_eq!(blocks.len(), 1, "no empty text block is prepended");
        assert!(matches!(blocks[0], AssistantPart::ToolCall { .. }));
        assert!(matches!(messages[1], Message::ToolResult { .. }));
        assert_eq!(messages[2], Message::assistant_text("Two releases."));
    }

    // ---------------------------------------------------------------------------------
    // Tool-call pairing: a failed turn must never leave a tool call without a result
    // (issue #58).
    // ---------------------------------------------------------------------------------

    fn call_entry(id: &str) -> SessionHistory {
        entry(SessionHistoryContent::ToolCall {
            call_id: id.to_string(),
            name: "memory_search".to_string(),
            arguments: json!({}),
        })
    }

    fn result_entry(id: &str, text: &str) -> SessionHistory {
        entry(SessionHistoryContent::ToolResult {
            call_id: id.to_string(),
            content: text.to_string(),
        })
    }

    fn error_entry() -> SessionHistory {
        entry(SessionHistoryContent::Response(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Error {
                kind: crate::schema::ErrorKind::ToolTimeout,
                message: "Tool 'memory_search' timed out".to_string(),
            },
            attachments: vec![],
            ..Default::default()
        }))
    }

    fn calls_message(ids: &[&str]) -> Message {
        Message::Assistant(ids.iter().map(|id| call_part(id)).collect())
    }

    /// `(id, text)` for the run of tool results starting at `index`.
    fn results(messages: &[Message], index: usize) -> Vec<(String, String)> {
        messages[index..]
            .iter()
            .map_while(|m| match m {
                Message::ToolResult { call_id, content, .. } => {
                    Some((call_id.clone(), parts_text(content)))
                }
                _ => None,
            })
            .collect()
    }

    /// Every tool call is answered by the results right after it, and every tool result
    /// answers a call in the assistant message right before its run.
    fn assert_paired(messages: &[Message]) {
        for (index, message) in messages.iter().enumerate() {
            let answered: Vec<String> = results(messages, index + 1)
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            for id in tool_call_ids(message) {
                assert!(
                    answered.contains(&id),
                    "tool call {id} has no result after it"
                );
            }
            if let Some(id) = result_id(message) {
                let owner = messages[..index]
                    .iter()
                    .rev()
                    .find(|m| result_id(m).is_none())
                    .map(tool_call_ids)
                    .unwrap_or_default();
                assert!(
                    owner.iter().any(|c| c == id),
                    "tool result {id} answers no call before it"
                );
            }
        }
    }

    #[test]
    fn a_tool_call_left_at_the_end_is_answered_on_replay() {
        let messages = history_entries_to_messages(&[call_entry("a")]);

        assert_paired(&messages);
        assert_eq!(messages.len(), 2);
        assert_eq!(
            results(&messages, 1),
            vec![("a".to_string(), NO_RESULT_RECORDED.to_string())]
        );
    }

    #[test]
    fn a_tool_call_followed_by_an_error_is_answered_before_the_error() {
        let messages = history_entries_to_messages(&[call_entry("a"), error_entry()]);

        assert_paired(&messages);
        assert!(
            matches!(messages[1], Message::ToolResult { .. }),
            "the tool result has to follow its call"
        );
        assert!(
            matches!(&messages[2], Message::User(parts) if parts[0].text().is_some_and(|t| t.starts_with("[Error"))),
            "the error is still replayed"
        );
    }

    #[test]
    fn a_partly_answered_batch_keeps_its_real_results() {
        let messages = history_entries_to_messages(&[
            call_entry("a"),
            call_entry("b"),
            result_entry("a", "two hits"),
            error_entry(),
        ]);

        assert_paired(&messages);
        assert_eq!(
            results(&messages, 1),
            vec![
                ("a".to_string(), "two hits".to_string()),
                ("b".to_string(), NO_RESULT_RECORDED.to_string()),
            ]
        );
    }

    #[test]
    fn a_tool_result_with_no_call_is_dropped() {
        let request = entry(SessionHistoryContent::Response(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message {
                content: "hello".to_string(),
                stats: None,
            },
            attachments: vec![],
            ..Default::default()
        }));
        let messages = history_entries_to_messages(&[request, result_entry("ghost", "stale")]);

        assert_paired(&messages);
        assert_eq!(messages.len(), 1, "the orphaned result is not replayed");
    }

    #[test]
    fn sealing_answers_only_the_calls_that_did_not_return() {
        let mut history = vec![
            Message::user_text("find it").unwrap(),
            calls_message(&["a", "b", "c"]),
        ];
        let completed = vec![tool_result("a", "two hits")];

        seal_tool_calls(&mut history, completed, "timed out after 60s");

        assert_paired(&history);
        assert_eq!(
            results(&history, 2),
            vec![
                ("a".to_string(), "two hits".to_string()),
                (
                    "b".to_string(),
                    "[tool did not return: timed out after 60s]".to_string()
                ),
                (
                    "c".to_string(),
                    "[tool did not return: timed out after 60s]".to_string()
                ),
            ]
        );
    }

    #[test]
    fn sealing_an_answered_turn_changes_nothing() {
        let mut history = vec![calls_message(&["a"]), tool_result("a", "two hits")];
        seal_tool_calls(&mut history, vec![], "depth limit");
        assert_eq!(history.len(), 2);

        let mut history = vec![
            Message::user_text("hi").unwrap(),
            Message::assistant_text("hello"),
        ];
        seal_tool_calls(&mut history, vec![], "depth limit");
        assert_eq!(history.len(), 2);
    }

    /// A saved client tool call never reaches the model: a turn replays exactly as it did
    /// without one, wherever in the turn the call sits.
    #[test]
    fn a_client_tool_call_replays_as_if_it_were_not_there() {
        let request = entry(SessionHistoryContent::Request(VizierRequest {
            user: "alice".into(),
            content: crate::schema::VizierRequestContent::Chat("show me".into()),
            metadata: json!({}),
            ..Default::default()
        }));
        let call = entry(SessionHistoryContent::ClientToolCall {
            name: "ui_render_interactive_ui".into(),
            category: "ui".into(),
            tool: "render_interactive_ui".into(),
            arguments: json!({ "title": "t", "html": "<p>hi</p>" }),
            outcome: Some(ClientCallOutcome::Ok {
                result: json!({ "status": "rendered" }),
            }),
            state: Some(json!({ "n": 3 })),
        });
        let narration = entry(SessionHistoryContent::AssistantMessage("drawing it".into()));
        let tool_call = call_entry("t1");
        let result = entry(SessionHistoryContent::ToolResult {
            call_id: "t1".into(),
            content: "ok".into(),
        });
        let response = entry(SessionHistoryContent::Response(VizierResponse {
            content: VizierResponseContent::Message {
                content: "done".into(),
                stats: None,
            },
            ..Default::default()
        }));

        let without = vec![
            request.clone(),
            narration.clone(),
            tool_call.clone(),
            result.clone(),
            response.clone(),
        ];
        let with = vec![
            request,
            call.clone(),
            narration,
            tool_call,
            call,
            result,
            response,
        ];
        assert_eq!(
            format!("{:?}", history_entries_to_messages(&with)),
            format!("{:?}", history_entries_to_messages(&without))
        );
    }

    #[test]
    fn open_tool_calls_finds_only_the_unanswered_ones_in_call_order() {
        assert!(open_tool_calls(&[]).is_empty());
        assert!(open_tool_calls(&[call_entry("a"), result_entry("a", "ok")]).is_empty());
        assert_eq!(
            open_tool_calls(&[call_entry("a"), call_entry("b"), result_entry("a", "ok")]),
            vec!["b".to_string()]
        );
        assert_eq!(
            open_tool_calls(&[
                call_entry("a"),
                call_entry("b"),
                call_entry("c"),
                result_entry("b", "ok")
            ]),
            vec!["a".to_string(), "c".to_string()]
        );
        assert_eq!(
            open_tool_calls(&[result_entry("a", "early"), call_entry("a")]),
            vec!["a".to_string()]
        );
    }

    #[test]
    fn split_at_request_finds_the_request_and_both_sides() {
        let mut request = entry(SessionHistoryContent::Command("x".into()));
        request.uid = "r".into();
        let mut real = entry(SessionHistoryContent::Request(Default::default()));
        real.uid = "r".into();
        let entries = vec![request, real, call_entry("a"), result_entry("a", "ok")];
        let (before, found, after) = split_at_request(&entries, "r").unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(found.uid, "r");
        assert_eq!(after.len(), 2);
        assert!(split_at_request(&entries, "missing").is_none());
    }

    #[test]
    fn a_sealed_resume_replays_as_a_paired_message_sequence() {
        let entries = vec![
            call_entry("a"),
            call_entry("b"),
            result_entry("a", "ok"),
            result_entry(
                "b",
                "Interrupted: vizier restarted before this call finished, so its outcome is unknown. It was not run again.",
            ),
        ];
        let messages = history_entries_to_messages(&entries);
        let calls: Vec<String> = messages.iter().flat_map(tool_call_ids).collect();
        let results: Vec<String> = messages
            .iter()
            .filter_map(|m| result_id(m).map(str::to_string))
            .collect();
        assert_eq!(calls.len(), results.len());
    }

    /// A detached script that finished mid-turn is saved after its round's results,
    /// and replays at that point: call, result, delivery, call, result, reply.
    #[test]
    fn a_mid_turn_delivery_replays_between_rounds() {
        let delivery = entry(SessionHistoryContent::Request(crate::schema::VizierRequest {
            content: crate::schema::VizierRequestContent::DetachedDelivery(
                "[Background work finished]\nd_aaaaaaaa  succeeded in 2s  — x\nresult: 1".into(),
            ),
            ..Default::default()
        }));
        let reply = entry(SessionHistoryContent::Response(VizierResponse {
            timestamp: crate::time::now(),
            content: VizierResponseContent::Message {
                content: "done".into(),
                stats: None,
            },
            attachments: vec![],
            ..Default::default()
        }));
        let entries = vec![
            call_entry("a"),
            result_entry("a", "handle"),
            delivery,
            call_entry("b"),
            result_entry("b", "ok"),
            reply,
        ];
        let kinds: Vec<&str> = history_entries_to_messages(&entries)
            .iter()
            .map(|m| match m {
                Message::Assistant(parts) if parts.iter().any(|p| matches!(p, AssistantPart::ToolCall { .. })) => "call",
                Message::Assistant(_) => "reply",
                Message::ToolResult { .. } => "result",
                Message::User(_) => "delivery",
                Message::System(_) => "system",
            })
            .collect();
        assert_eq!(kinds, ["call", "result", "delivery", "call", "result", "reply"]);
    }

    fn writer() -> ModelRef {
        ModelRef { provider: "deepseek".into(), model: "thinker".into() }
    }

    fn thought_part(text: &str) -> AssistantPart {
        AssistantPart::Reasoning { text: text.into(), provider_data: None }
    }

    #[test]
    fn a_messages_readable_reasoning_is_one_entry_ahead_of_the_rest() {
        let entries = messages_to_history_entries(
            &[Message::Assistant(vec![
                thought_part("first"),
                // Redacted: nothing a person could read.
                thought_part(" "),
                AssistantPart::Text("on it".into()),
                call_part("a"),
                thought_part("second"),
            ])],
            &writer(),
        );
        assert_eq!(kinds(&entries), ["Reasoning", "AssistantMessage", "ToolCall"]);
        let SessionHistoryContent::Reasoning { text, provider, model } = &entries[0] else {
            panic!("reasoning first")
        };
        assert_eq!((text.as_str(), provider.as_str(), model.as_str()), ("first\n\nsecond", "deepseek", "thinker"));
        assert!(entries[0].searchable_text().is_none());

        let blank = messages_to_history_entries(&[Message::Assistant(vec![thought_part("\n")])], &writer());
        assert!(blank.is_empty());
    }

    #[test]
    fn only_the_model_that_wrote_a_thought_is_sent_it_back() {
        let thought = |text: &str| {
            entry(SessionHistoryContent::Reasoning {
                text: text.into(),
                provider: "deepseek".into(),
                model: "thinker".into(),
            })
        };
        let reply = || {
            entry(SessionHistoryContent::Response(VizierResponse {
                timestamp: crate::time::now(),
                content: VizierResponseContent::Message { content: "done".into(), stats: None },
                attachments: vec![],
                ..Default::default()
            }))
        };
        let with = [thought("why"), call_entry("a"), result_entry("a", "one"), thought("so"), reply()];
        let without = [call_entry("a"), result_entry("a", "one"), reply()];

        let back = history_entries_for_model(&with, Some(&writer()));
        assert_eq!(back.len(), 3);
        assert_eq!(back[0], Message::Assistant(vec![thought_part("why"), bare_call("a")]));
        assert_eq!(
            back[2],
            Message::Assistant(vec![thought_part("so"), AssistantPart::Text("done".into())])
        );

        let other = ModelRef { model: "other".into(), ..writer() };
        for reader in [None, Some(&other)] {
            assert_eq!(
                format!("{:?}", history_entries_for_model(&with, reader).iter().map(shapeless).collect::<Vec<_>>()),
                format!("{:?}", history_entries_to_messages(&without).iter().map(shapeless).collect::<Vec<_>>()),
            );
        }
    }

    /// A message without the ids a test's entries are given at random.
    fn shapeless(message: &Message) -> Message {
        match message {
            Message::ToolResult { call_id, content, .. } => {
                Message::ToolResult { call_id: call_id.clone(), content: content.clone(), record: None }
            }
            other => other.clone(),
        }
    }

    /// A turn stopped right after its reasoning leaves a thought nothing follows.
    #[test]
    fn a_thought_nothing_followed_is_not_given_to_the_next_message() {
        let entries = [
            entry(SessionHistoryContent::Reasoning {
                text: "cut off".into(),
                provider: "deepseek".into(),
                model: "thinker".into(),
            }),
            entry(SessionHistoryContent::Request(VizierRequest {
                user: "me".into(),
                content: VizierRequestContent::Chat("again".into()),
                ..Default::default()
            })),
            call_entry("a"),
        ];
        let messages = history_entries_for_model(&entries, Some(&writer()));
        assert_eq!(messages[1], Message::Assistant(vec![bare_call("a")]));
    }

    fn bare_call(id: &str) -> AssistantPart {
        AssistantPart::ToolCall {
            id: id.into(),
            name: "memory_search".into(),
            arguments: json!({}),
            provider_data: None,
        }
    }

    #[test]
    fn recall_entries_are_not_model_input() {
        let with = history_entries_to_messages(&[
            entry(SessionHistoryContent::Recall {
                origin: RecallOrigin::Auto,
                passages: vec![],
            }),
            entry(SessionHistoryContent::AssistantMessage("hello".into())),
        ]);
        let without = history_entries_to_messages(&[entry(
            SessionHistoryContent::AssistantMessage("hello".into()),
        )]);
        assert_eq!(with.len(), without.len());
    }
}
