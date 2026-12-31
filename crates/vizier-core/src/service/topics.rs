//! Topics: a person's conversations with one agent on a channel — history, files, listing,
//! detail and deletion. Moved from `vizier-http`'s `agents/channel.rs`; the
//! live connection (`TopicConnection`) stays in `vizier-http`.


use serde::Serialize;

use super::{Services, error::ServiceError};
use crate::{
    access::{AgentAction, Caller, allows, can_view_agent, platform_of_slug},
    artifacts::access as artifacts_access,
    auth::Principal,
    config::provider::ProviderId,
    file_manager::UPLOAD_URL,
    schema::{
        Artifact, Requester, SessionHistory, SessionHistoryContent, TopicId, VizierAttachment,
        VizierAttachmentContent, VizierChannelId, VizierResponse, VizierResponseContent, VizierSession,
        VizierSessionDetail, session_file::SessionFileRecord,
    },
    session_files::ClearError,
    speech::{self, SpeechPlace},
    storage::{
        agent::AgentStorage, reaction::ReactionStorage, detached_script::DetachedScriptStorage, history::HistoryStorage,
        session::SessionStorage, session_file::SessionFileStorage, share::ShareStorage, subagent::SubagentStorage,
    },
    transport::{SessionEvent, SessionFrame},
    usage::record::wav_duration_ms,
};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct TopicEntry {
    pub topic_id: String,
    pub title: String,
    pub agent_id: String,
    pub channel: String,
    pub is_thinking: bool,
    /// Detached scripts launched from this topic that are still running.
    pub running_scripts: usize,
}

impl From<VizierSessionDetail> for TopicEntry {
    fn from(detail: VizierSessionDetail) -> Self {
        Self {
            topic_id: detail.topic.unwrap_or_default(),
            title: detail.title,
            agent_id: detail.agent_id,
            channel: format!("{:?}", detail.channel),
            is_thinking: detail.is_thinking,
            running_scripts: 0,
        }
    }
}

/// The recording of a reply that a person's own computer read aloud.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ReplyAudio {
    pub history_uid: String,
    pub filename: String,
    /// The upload's address, as `POST /files/upload` gave it.
    pub url: String,
}

/// Keep what a person's computer read aloud with the reply it was made from, so it can be played
/// again anywhere. Only once, and only for an agent whose voice runs there.
pub async fn keep_reply_audio(
    s: &Services,
    who: &Principal,
    session: &VizierSession,
    audio: ReplyAudio,
) -> Result<(), ServiceError> {
    let refused = |why: &str| ServiceError::invalid(why);
    let deps = s.deps();
    let config = deps
        .storage
        .get_agent(&session.0)
        .await
        .map_err(internal)?
        .ok_or_else(|| ServiceError::NotFound("agent not found".into()))?;
    if speech::speaks(&config, deps.config.local_speech) != SpeechPlace::Device {
        return Err(refused("this agent's voice runs on the server"));
    }
    let entry = deps.storage.get_history_entry(&audio.history_uid).await.map_err(internal)?;
    let text = match entry.filter(|entry| &entry.vizier_session == session).map(|entry| entry.content) {
        Some(SessionHistoryContent::Response(VizierResponse {
            content: VizierResponseContent::Message { content, .. },
            ..
        })) => content,
        _ => return Err(refused("there is no such reply in this conversation, or it has a recording already")),
    };
    // An address outside the uploads would be fetched later as if it were one.
    let id = audio.url.strip_prefix(UPLOAD_URL).ok_or_else(|| refused("the recording must be an upload"))?;
    if !super::files::may_read(s, who, id).await? {
        return Err(refused("the recording was not found"));
    }
    let (_, bytes) = deps.file_manager.get(id).await.map_err(|_| refused("the recording was not found"))?;
    let audio_ms = wav_duration_ms(&bytes).ok_or_else(|| refused("the recording is not a WAV file"))?;
    let recording =
        VizierAttachment { filename: audio.filename, content: VizierAttachmentContent::Local(audio.url) };
    deps.storage.save_reply_audio(&audio.history_uid, &recording).await.map_err(internal)?;
    speech::record_spoken(deps.storage.clone(), session.clone(), text.chars().count() as u64, audio_ms);
    if let Some(entry) = deps.storage.get_history_entry(&audio.history_uid).await.map_err(internal)? {
        deps.transport.publish_session_event(SessionEvent {
            session: session.clone(),
            frame: SessionFrame::HistoryEntry(entry),
        });
    }
    Ok(())
}

/// A page of session files, newest first.
pub struct FilesPage {
    pub items: Vec<SessionFileRecord>,
    pub total: usize,
}

/// The channel a read-only route means by `channel_id`: a chat platform's conversation by its
/// slug (`discord__123`, `telegram__-9`, `whatsapp__628…`, which the conversation picker lists), anything else a
/// WebUI channel of the caller's own. Routes that write never use this: nobody chats on Discord
/// through the WebUI.
pub fn readable_channel(username: &str, channel_id: &str) -> (VizierChannelId, bool) {
    if let Some(id) = channel_id
        .strip_prefix("discord__")
        .and_then(|id| id.parse::<u64>().ok())
    {
        return (VizierChannelId::DiscordChanel(id), true);
    }
    if let Some(id) = channel_id
        .strip_prefix("telegram__")
        .and_then(|id| id.parse::<i64>().ok())
    {
        return (VizierChannelId::TelegramChannel(id), true);
    }
    if let Some(id) = channel_id.strip_prefix("whatsapp__").filter(|id| !id.is_empty()) {
        return (VizierChannelId::WhatsApp(id.to_string()), true);
    }
    // A subagent's conversation is addressable by its topic.
    if channel_id.eq_ignore_ascii_case("SUBAGENT") {
        return (VizierChannelId::Subagent, false);
    }
    // A consultation another agent sent this one, by its topic.
    if let Some(from) = channel_id.strip_prefix("consultation__").filter(|f| !f.is_empty()) {
        return (VizierChannelId::Consultation(from.to_string()), false);
    }
    (
        VizierChannelId::from_web(username, channel_id),
        false,
    )
}

/// The session a read-only route opens. A chat platform's conversations have no topic.
pub fn readable_session(
    agent_id: String,
    username: &str,
    channel_id: &str,
    topic_id: TopicId,
) -> VizierSession {
    let (channel, platform) = readable_channel(username, channel_id);
    VizierSession(
        agent_id,
        channel,
        if platform { None } else { Some(topic_id) },
    )
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

fn conflict(message: &str) -> ServiceError {
    ServiceError::Conflict {
        message: message.into(),
        code: None,
        data: None,
    }
}

const TURN_ACTIVE: &str = "a turn is running or queued in this conversation; wait for it to finish";

/// The agent, if `who` may see it: `NotFound` if there is none, `Forbidden` otherwise.
pub async fn authorize_view(
    s: &Services,
    who: &Principal,
    agent_id: &str,
) -> Result<crate::schema::AgentConfig, ServiceError> {
    let config = match s.deps().storage.get_agent(agent_id).await {
        Ok(Some(config)) => config,
        Ok(None) => return Err(ServiceError::NotFound(format!("agent {agent_id} not found"))),
        Err(e) => return Err(internal(e)),
    };
    if !can_view_agent(who, &config) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }
    Ok(config)
}

/// An app channel is checked against its app; any other web channel passes through. The
/// channel username is always the caller's.
pub async fn authorize_web_channel(
    s: &Services,
    who: &Principal,
    channel_id: &str,
) -> Result<(), ServiceError> {
    match crate::schema::app_channel_app_id(channel_id) {
        Some(app_id) => authorize_app_channel(s, who, app_id).await,
        None => Ok(()),
    }
}

/// An app conversation is its app owner's alone, and exists only where apps are on.
/// The conversations of a removed app stay readable as the caller's own.
async fn authorize_app_channel(
    s: &Services,
    who: &Principal,
    app_id: &str,
) -> Result<(), ServiceError> {
    let missing = || ServiceError::NotFound("app not found".into());
    let _ = (s, who, app_id);
    Err(missing())
}

/// [`authorize_view`], and for a Discord or Telegram conversation the permission to read it, and
/// for an app channel the app's own authorization.
pub async fn authorize_topic(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
) -> Result<crate::schema::AgentConfig, ServiceError> {
    let config = authorize_view(s, who, agent_id).await?;
    if platform_of_slug(channel_id).is_some() && !allows(who, &config, AgentAction::ReadPlatformChats) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }
    // A consultation is read by the consulted agent's editors only.
    if channel_id.starts_with("consultation__") && !allows(who, &config, AgentAction::EditConfig) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }
    authorize_web_channel(s, who, channel_id).await?;
    Ok(config)
}

/// May `who` open this stored conversation: the rule of the routes that show each kind.
/// [`authorize_topic`] decides the same for a channel named in an address.
pub async fn may_open(s: &Services, who: &Principal, session: &VizierSession) -> Result<bool, ServiceError> {
    let storage = &s.deps().storage;
    let mut session = session.clone();
    // A worker's conversation, a dream and a reflection follow the one they came from. The
    // bound only guards against rows that name each other.
    for _ in 0..8 {
        let Some(config) = storage.get_agent(&session.0).await.map_err(internal)? else {
            return Ok(false);
        };
        if !can_view_agent(who, &config) {
            return Ok(false);
        }
        session = match session.1 {
            VizierChannelId::HTTP(owner, _) | VizierChannelId::App(owner, _) | VizierChannelId::Project(owner, _) => {
                return Ok(owner == who.username);
            }
            VizierChannelId::DiscordChanel(_) | VizierChannelId::TelegramChannel(_) | VizierChannelId::WhatsApp(_) => {
                return Ok(allows(who, &config, AgentAction::ReadPlatformChats));
            }
            VizierChannelId::Consultation(_) => return Ok(allows(who, &config, AgentAction::EditConfig)),
            VizierChannelId::Task(..) | VizierChannelId::Trigger(..) => {
                return Ok(allows(who, &config, AgentAction::ReadTasks));
            }
            VizierChannelId::Dream(from, _) | VizierChannelId::Reflection(from) => *from,
            VizierChannelId::Subagent => {
                let topic = session.2.unwrap_or_default();
                match storage.subagent_by_worker(&topic).await.map_err(internal)? {
                    Some(worker) => worker.hiring_session,
                    None => return Ok(false),
                }
            }
            // No route shows these.
            VizierChannelId::Workspace(_) | VizierChannelId::InterAgent(_) | VizierChannelId::System => {
                return Ok(false);
            }
        };
    }
    Ok(false)
}

/// May `who` pick the model for a turn with `agent_id`.
pub async fn authorize_model_override(s: &Services, who: &Principal, agent_id: &str) -> Result<(), ServiceError> {
    let config = authorize_view(s, who, agent_id).await?;
    crate::access::may(who, &config, AgentAction::OverrideModel)
}

/// Whether `who`'s role allows choosing `provider/model` for a turn.
pub async fn check_model_override_choice(
    s: &Services,
    who: &Principal,
    provider: &str,
    model: &str,
) -> Result<(), ServiceError> {
    let provider = ProviderId::parse(provider)
        .map_err(|e| ServiceError::invalid(e.to_string()))?;
    let allowed = crate::model_access::for_person(&s.deps().storage, &who.user_id)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("could not read the role model limit; refusing: {e}");
            crate::model_access::Allowed::Only(Vec::new())
        });
    super::model_limits::check(&allowed, &provider, model)
}

/// An inclusive lower bound on a history read: the entry to read back to, by its time and,
/// when it has one, its `seq`.
#[derive(Debug, Clone, Copy)]
pub struct HistoryFrom {
    pub at: chrono::DateTime<chrono::Local>,
    pub seq: Option<i64>,
}

#[allow(clippy::too_many_arguments)]
pub async fn history(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
    before: Option<chrono::DateTime<chrono::Local>>,
    before_seq: Option<i64>,
    limit: Option<usize>,
    from: Option<HistoryFrom>,
) -> Result<Vec<SessionHistory>, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let session = readable_session(agent_id.to_string(), &who.username, channel_id, topic_id);

    // Every entry kind is returned, `AssistantMessage` included: the intermediate narration
    // an agent writes alongside its tool calls is part of the trail the WebUI renders, and
    // dropping it here is what used to make it invisible.
    let storage = &s.deps().storage;
    // With a lower bound the read is the whole range back to it, whatever `limit` says: a
    // reader jumping to an older entry gets everything in between, so its pages stay whole.
    let read = match from {
        Some(from) => storage.list_session_history_from(session, from.at, from.seq, before, before_seq).await,
        None => storage.list_session_history(session, before, before_seq, limit).await,
    };
    read.map_err(|_| ServiceError::NotFound("Not found".into()))
}

/// One message a person sent in a conversation, for the WebUI's prompt ruler: where it is in
/// the history (`uid`, `seq`, `timestamp`, the history cursor), the start of what it said and
/// the start of what the agent answered.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PromptMark {
    pub uid: String,
    pub seq: Option<i64>,
    pub timestamp: chrono::DateTime<chrono::Local>,
    /// The first line of the message, at most [`PROMPT_PREVIEW_CHARS`] characters.
    pub preview: String,
    /// The start of the agent's reply as plain text. Absent while there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
}

/// How much of a prompt the ruler's preview shows.
pub const PROMPT_PREVIEW_CHARS: usize = 120;

/// How much of a reply the ruler's preview shows.
const REPLY_PREVIEW_CHARS: usize = 200;

/// The person's messages in one conversation, oldest first: what they typed, spoke, answered
/// or sent from a page the agent drew. Requests a machine sent (a delivery, a scheduled run, a
/// command) are not prompts.
pub async fn prompts(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
) -> Result<Vec<PromptMark>, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let session = readable_session(agent_id.to_string(), &who.username, channel_id, topic_id);
    let exchanges = s
        .deps()
        .storage
        .list_session_exchanges(session)
        .await
        .map_err(|_| ServiceError::NotFound("Not found".into()))?;
    Ok(prompt_marks(&exchanges))
}

/// The prompts among a conversation's requests and responses, each with the reply that answered
/// it. A message read in the middle of a turn shares that turn's reply with the one before it.
fn prompt_marks(exchanges: &[SessionHistory]) -> Vec<PromptMark> {
    let mut marks: Vec<PromptMark> = Vec::new();
    let mut answered = 0;
    for entry in exchanges {
        if let SessionHistoryContent::Response(response) = &entry.content {
            let reply = reply_preview(&response.content);
            for mark in &mut marks[answered..] {
                mark.reply.clone_from(&reply);
            }
            answered = marks.len();
        } else if let Some(mark) = prompt_mark(entry) {
            marks.push(mark);
        }
    }
    marks
}

/// The words of a reply without its markdown, on one line and cut like a prompt's preview.
fn reply_preview(content: &VizierResponseContent) -> Option<String> {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let text = match content {
        VizierResponseContent::Message { content, .. } => content.as_str(),
        VizierResponseContent::AudioReply(_, Some(transcript), _) => transcript.as_str(),
        _ => return None,
    };
    let mut plain = String::new();
    let mut in_code = false;
    for event in Parser::new(text) {
        match event {
            // A block of code says little in two lines; the words around it say what it is.
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Text(t) if !in_code => plain.push_str(&t),
            Event::Code(t) => plain.push_str(&t),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => plain.push(' '),
            _ => {}
        }
        if plain.len() > REPLY_PREVIEW_CHARS * 4 {
            break;
        }
    }
    let line = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then(|| cut(&line, REPLY_PREVIEW_CHARS))
}

fn prompt_mark(entry: &SessionHistory) -> Option<PromptMark> {
    use crate::schema::VizierRequestContent as C;
    let SessionHistoryContent::Request(request) = &entry.content else { return None };
    let text = match &request.content {
        C::Chat(text) | C::Prompt(text) => text.clone(),
        C::AudioChat(_, transcript) | C::AudioPrompt(_, transcript) => {
            transcript.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Voice message".into())
        }
        C::ClientEvent(event) => event.text.clone(),
        C::QuestionAnswer(answer) => answer.text.clone(),
        _ => return None,
    };
    // A message with only files says so, rather than leaving the label blank.
    let mut preview = preview_of(&text);
    if preview.is_empty() {
        preview = match request.attachments.len() {
            0 => String::new(),
            1 => "1 attachment".into(),
            n => format!("{n} attachments"),
        };
    }
    Some(PromptMark { uid: entry.uid.clone(), seq: entry.seq, timestamp: entry.timestamp, preview, reply: None })
}

/// The first non-empty line, cut at [`PROMPT_PREVIEW_CHARS`] characters with an ellipsis.
fn preview_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    cut(line, PROMPT_PREVIEW_CHARS)
}

fn cut(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_string();
    }
    let start: String = line.chars().take(max - 1).collect();
    format!("{}…", start.trim_end())
}

pub async fn list_files(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<FilesPage, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let session = readable_session(agent_id.to_string(), &who.username, channel_id, topic_id);
    let mut files = s
        .deps()
        .storage
        .list_session_files(&session)
        .await
        .map_err(internal)?;
    files.sort_by_key(|f| std::cmp::Reverse(f.added_at));
    let total = files.len();
    let items = files
        .into_iter()
        .skip(offset.unwrap_or(0))
        .take(limit.unwrap_or(100).clamp(1, 100))
        .collect();
    Ok(FilesPage { items, total })
}

pub async fn clear_files(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
) -> Result<crate::session_files::ClearResult, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let session = readable_session(agent_id.to_string(), &who.username, channel_id, topic_id);
    match s.deps().session_files.clear(&session).await {
        Ok(result) => Ok(result),
        Err(ClearError::TurnActive) => Err(conflict(TURN_ACTIVE)),
        Err(ClearError::AgentNotFound) => Err(ServiceError::NotFound("agent not found".into())),
        Err(ClearError::Storage(e)) => Err(ServiceError::Internal(e)),
    }
}

pub async fn promote_file(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
    filename: &str,
    name: Option<&str>,
) -> Result<Artifact, ServiceError> {
    let config = authorize_topic(s, who, agent_id, channel_id).await?;
    if !artifacts_access::can_manage(&Caller::from(who), &config) {
        return Err(ServiceError::Forbidden("Access denied".into()));
    }

    let session = readable_session(agent_id.to_string(), &who.username, channel_id, topic_id);
    let source = crate::artifacts::SourceFile {
        session,
        filename: filename.to_string(),
    };
    match s
        .deps()
        .artifacts
        .promote(agent_id, Requester::User(who.user_id.clone()), &source, name)
        .await
    {
        Ok(artifact) => Ok(artifact),
        Err(e) => {
            let message = e.to_string();
            Err(if message.contains("already exists") {
                conflict(&message)
            } else if message.contains("not found") {
                ServiceError::NotFound(message)
            } else {
                ServiceError::Invalid {
                    status: 422,
                    message,
                    code: None,
                }
            })
        }
    }
}

pub async fn list(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
) -> Result<Vec<TopicEntry>, ServiceError> {
    authorize_view(s, who, agent_id).await?;
    let deps = s.deps();
    let channel = VizierChannelId::from_web(&who.username, channel_id);

    let response = deps
        .storage
        .get_session_list(agent_id.to_string(), Some(channel.clone()))
        .await;

    // One count query for the whole list; a failure only loses the badge.
    let running = deps
        .storage
        .count_running_scripts(agent_id, &channel)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("failed to count running detached scripts: {}", e);
            Default::default()
        });

    let details = response.map_err(|_| ServiceError::Internal("Failed to fetch topics".into()))?;
    Ok(details
        .into_iter()
        .map(|detail| {
            let running = running.get(&detail.topic).copied().unwrap_or(0);
            let mut entry = TopicEntry::from(detail);
            entry.running_scripts = running;
            entry
        })
        .collect())
}

pub async fn detail(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
) -> Result<TopicEntry, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let (channel, platform) = readable_channel(&who.username, channel_id);

    match s
        .deps()
        .storage
        .get_session_detail_by_topic(
            agent_id.to_string(),
            channel,
            if platform { None } else { Some(topic_id) },
        )
        .await
    {
        Ok(Some(detail)) => Ok(TopicEntry::from(detail)),
        Ok(None) => Err(ServiceError::NotFound("Topic not found".into())),
        Err(e) => Err(internal(e)),
    }
}

/// Gives one of the caller's own WebUI conversations a name of their choosing. A titled
/// conversation is never re-titled by the generator (`refresh_session_detail`), so it sticks.
pub async fn rename(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
    title: &str,
) -> Result<TopicEntry, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 120 {
        return Err(ServiceError::invalid("The title must be 1–120 characters"));
    }
    let storage = &s.deps().storage;
    let mut detail = match storage
        .get_session_detail_by_topic(
            agent_id.to_string(),
            VizierChannelId::from_web(&who.username, channel_id),
            Some(topic_id),
        )
        .await
    {
        Ok(Some(detail)) => detail,
        Ok(None) => return Err(ServiceError::NotFound("Topic not found".into())),
        Err(e) => return Err(internal(e)),
    };
    detail.title = title.to_string();
    storage
        .update_session_detail(detail.clone())
        .await
        .map_err(internal)?;
    Ok(TopicEntry::from(detail))
}

pub async fn delete(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    channel_id: &str,
    topic_id: TopicId,
) -> Result<String, ServiceError> {
    authorize_topic(s, who, agent_id, channel_id).await?;
    let session = VizierSession(
        agent_id.to_string(),
        VizierChannelId::from_web(&who.username, channel_id),
        Some(topic_id.clone()),
    );
    match crate::session_files::delete_conversation_fully(
        s.deps(),
        &session,
        &who.user_id,
        Some(who.user_id.clone()),
    )
    .await
    {
        Ok(_) => Ok("Topic deleted".into()),
        Err(ClearError::TurnActive) => Err(conflict(TURN_ACTIVE)),
        Err(ClearError::AgentNotFound) => Err(ServiceError::NotFound("Topic not found".into())),
        Err(ClearError::Storage(e)) => Err(ServiceError::Internal(e)),
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::{preview_of, prompt_marks, reply_preview};
    use crate::schema::{
        SessionHistory, SessionHistoryContent, VizierChannelId, VizierRequest, VizierRequestContent,
        VizierResponse, VizierResponseContent, VizierSession,
    };

    fn entry(content: SessionHistoryContent) -> SessionHistory {
        SessionHistory {
            uid: "u".into(),
            vizier_session: VizierSession(
                "a".into(),
                VizierChannelId::HTTP("me".into(), "webui".into()),
                Some("t".into()),
            ),
            content,
            timestamp: chrono::Local::now(),
            reactions: vec![],
            seq: None,
        }
    }
    fn asked(content: VizierRequestContent) -> SessionHistory {
        entry(SessionHistoryContent::Request(VizierRequest { content, ..Default::default() }))
    }
    fn message(text: &str) -> VizierResponseContent {
        VizierResponseContent::Message { content: text.into(), stats: None }
    }
    fn answered(content: VizierResponseContent) -> SessionHistory {
        entry(SessionHistoryContent::Response(VizierResponse {
            timestamp: chrono::Local::now(),
            content,
            attachments: vec![],
            history_uid: None,
            resumed: false,
        }))
    }

    #[test]
    fn a_prompt_carries_the_reply_that_answered_it() {
        let chat = |t: &str| asked(VizierRequestContent::Chat(t.into()));
        let marks = prompt_marks(&[
            chat("one"),
            answered(message("first")),
            chat("stopped"),
            answered(VizierResponseContent::Abort),
            chat("two"),
            chat("and this"),
            answered(message("both")),
            chat("waiting"),
        ]);
        let replies: Vec<_> = marks.iter().map(|m| (m.preview.as_str(), m.reply.as_deref())).collect();
        assert_eq!(
            replies,
            [
                ("one", Some("first")),
                ("stopped", None),
                ("two", Some("both")),
                ("and this", Some("both")),
                ("waiting", None),
            ]
        );
    }

    #[test]
    fn a_reply_preview_is_words_without_markdown() {
        let text = "## Done\n\nIt is **cached** in `cities.yaml`:\n\n```rust\nfn x() {}\n```\n\n- [one](https://a.b)\n- two";
        assert_eq!(reply_preview(&message(text)).as_deref(), Some("Done It is cached in cities.yaml: one two"));
        assert_eq!(reply_preview(&message("  ")), None);
        let long = reply_preview(&message(&"word ".repeat(200))).unwrap();
        assert!(long.chars().count() <= super::REPLY_PREVIEW_CHARS && long.ends_with('…'));
    }

    #[test]
    fn a_preview_is_the_first_line_that_says_something() {
        assert_eq!(preview_of("\n  \n  add Bandung  \nand Tokyo"), "add Bandung");
        assert_eq!(preview_of(""), "");
    }

    #[test]
    fn a_long_line_is_cut_with_an_ellipsis() {
        let long = "x".repeat(300);
        let p = preview_of(&long);
        assert_eq!(p.chars().count(), super::PROMPT_PREVIEW_CHARS);
        assert!(p.ends_with('…'));
    }
}
