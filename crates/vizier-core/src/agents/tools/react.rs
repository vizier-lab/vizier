//! `react_to_message`: an agent puts an emoji on a message its person sent, in a personal
//! conversation. The model calls it directly, so it is no script step; Discord and Telegram have
//! tools of their own for their native reactions.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::DateTime;
use parking_lot::Mutex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    channels::reactions::{self, ApplyOutcome, ReactionChange, ReactionKind, ReactionTarget},
    error::VizierError,
    schema::{
        ReactorKind, SessionHistory, SessionHistoryContent, VizierChannelId, VizierRequest,
        VizierSession,
    },
    storage::{
        VizierStorage,
        history::HistoryStorage,
        reaction::{ReactionStorage, Reactor},
    },
    transport::VizierTransport,
};

pub(super) const NAME: &str = "react_to_message";
const MAX_EMOJI_BYTES: usize = 64;

/// Whether the model is offered the tool in `session`: a person's own conversation with the
/// agent, where no platform has a reaction tool already.
pub(super) fn offered(session: &VizierSession) -> bool {
    matches!(session.1, VizierChannelId::HTTP(..))
}

/// One turn's reactions.
#[derive(Clone, Default)]
pub struct ReactionTurn {
    /// The history uid of the person's message that started the turn, if one did.
    pub turn_message: Option<String>,
    /// What this turn added and has not taken back, as (`sent_at`, emoji).
    standing: Arc<Mutex<HashSet<(String, String)>>>,
}

impl ReactionTurn {
    /// Whether a reaction this turn made still stands, so the turn may end without text.
    pub fn standing(&self) -> bool {
        !self.standing.lock().is_empty()
    }

    fn note(&self, done: &ReactOutput) {
        let (ReactStatus::Ok, Some(sent_at), Some(emoji)) = (done.status, &done.sent_at, &done.emoji)
        else {
            return;
        };
        let key = (sent_at.clone(), emoji.clone());
        let mut standing = self.standing.lock();
        if done.removed == Some(true) {
            standing.remove(&key);
        } else {
            standing.insert(key);
        }
    }

    /// Take up where a restarted turn was, from the results its steps recorded.
    pub fn restore(&self, steps: &[SessionHistory]) {
        let mut calls = HashSet::new();
        for step in steps {
            match &step.content {
                SessionHistoryContent::ToolCall { call_id, name, .. } if name == NAME => {
                    calls.insert(call_id.as_str());
                }
                SessionHistoryContent::ToolResult { call_id, content }
                    if calls.contains(call_id.as_str()) =>
                {
                    if let Ok(done) = serde_json::from_str(content) {
                        self.note(&done);
                    }
                }
                _ => {}
            }
        }
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ReactInput {
    /// One emoji.
    emoji: String,
    /// Take back your own reaction instead of adding one.
    #[serde(default)]
    remove: bool,
    /// The `sent_at` of the message, as its frontmatter shows it. Leave out for the message that
    /// started this turn.
    #[serde(default)]
    sent_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReactStatus {
    Ok,
    NoMessage,
    NotFound,
    NotAnEmoji,
    Unavailable,
    Failed,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ReactOutput {
    status: ReactStatus,
    /// The message it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sent_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    emoji: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    removed: Option<bool>,
    /// Why it did not take effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

impl ReactOutput {
    fn refused(status: ReactStatus, message: impl Into<String>) -> Self {
        Self { status, sent_at: None, emoji: None, removed: None, message: Some(message.into()) }
    }
}

#[derive(Clone)]
pub struct ReactToMessage {
    pub agent_name: String,
    pub storage: Arc<VizierStorage>,
    pub transport: VizierTransport,
}

impl ReactToMessage {
    /// The uid and `sent_at` of the message meant, or why there is none.
    async fn target(
        &self,
        sent_at: Option<&str>,
        ctx: &ToolContext,
    ) -> Result<(String, String), ReactOutput> {
        let failed = |e: anyhow::Error| {
            tracing::warn!(agent_id = %ctx.session.0, "could not look up a message to react to: {e}");
            ReactOutput::refused(ReactStatus::Failed, "the message could not be looked up")
        };
        let Some(sent_at) = sent_at else {
            let none = || {
                ReactOutput::refused(
                    ReactStatus::NoMessage,
                    "No message from your person started this turn. Name one by its `sent_at`.",
                )
            };
            let uid = ctx.reactions.turn_message.as_deref().ok_or_else(none)?;
            let entry = self.storage.get_history_entry(uid).await.map_err(failed)?;
            return entry.as_ref().and_then(person_message).map(named).ok_or_else(none);
        };
        let not_found = || {
            ReactOutput::refused(
                ReactStatus::NotFound,
                format!("Your person sent no message in this conversation at {sent_at}."),
            )
        };
        // Compared as a moment, so the same time written in another offset still matches. The
        // frontmatter shows whole seconds; a finer time picks between messages of one second.
        let at = DateTime::parse_from_rfc3339(sent_at.trim()).map_err(|_| not_found())?;
        let history = self
            .storage
            .list_session_history(ctx.session.clone(), None, None, None)
            .await
            .map_err(failed)?;
        history
            .iter()
            .filter_map(person_message)
            .filter(|(_, request)| request.timestamp.timestamp() == at.timestamp())
            .max_by_key(|(_, request)| (request.timestamp == at, request.timestamp))
            .map(named)
            .ok_or_else(not_found)
    }
}

fn person_message(entry: &SessionHistory) -> Option<(&str, &VizierRequest)> {
    match &entry.content {
        SessionHistoryContent::Request(request) if request.is_person_message() => {
            Some((&entry.uid, request))
        }
        _ => None,
    }
}

fn named((uid, request): (&str, &VizierRequest)) -> (String, String) {
    (uid.to_string(), request.sent_at())
}

/// Loose on purpose: new emoji appear every year. It turns away words, numbers and sentences.
fn is_emoji(text: &str) -> bool {
    // Emoji that are letters to Unicode: 🅰 🅱 🅾 🅿 🆎, ℹ and Ⓜ.
    let lettered = |c: char| matches!(c, '\u{1F170}'..='\u{1F19A}' | 'ℹ' | 'Ⓜ');
    !text.is_empty()
        && text.len() <= MAX_EMOJI_BYTES
        && !text.is_ascii()
        && !text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || (c.is_alphabetic() && !lettered(c)))
}

#[async_trait::async_trait]
impl VizierTool for ReactToMessage {
    type Input = ReactInput;
    type Output = ReactOutput;

    fn name() -> String {
        NAME.into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn available(&self, ctx: &ToolContext) -> bool {
        offered(&ctx.session)
    }

    fn description(&self) -> String {
        "Put an emoji on a message your person sent, or take yours back. Use it when a reaction \
         says something on its own: you saw it, you are on it, it is done, it is good news. Do \
         not react to every message, and do not react in place of an answer they need. After \
         reacting you may carry on working, reply, or end your turn with no text if the reaction \
         is the whole answer."
            .into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        // A reflection is sent the chat's own tool list, so what was offered is checked again.
        if !offered(&ctx.session) {
            return Ok(ReactOutput::refused(
                ReactStatus::Unavailable,
                "There is nobody in this conversation to react to.",
            ));
        }
        let emoji = args.emoji.trim().to_string();
        if !is_emoji(&emoji) {
            return Ok(ReactOutput::refused(ReactStatus::NotAnEmoji, "`emoji` must be one emoji."));
        }
        let (uid, sent_at) = match self.target(args.sent_at.as_deref(), ctx).await {
            Ok(target) => target,
            Err(refused) => return Ok(refused),
        };
        let change = ReactionChange {
            target: ReactionTarget::History(uid),
            reactor: Reactor {
                kind: ReactorKind::Agent,
                id: ctx.session.0.clone(),
                name: Some(self.agent_name.clone()),
            },
            kind: match args.remove {
                true => ReactionKind::Remove(emoji.clone()),
                false => ReactionKind::Add(emoji.clone()),
            },
        };
        let done = match reactions::apply(&self.storage, &self.transport, change).await {
            Ok(ApplyOutcome::Applied) => ReactOutput {
                status: ReactStatus::Ok,
                sent_at: Some(sent_at),
                emoji: Some(emoji),
                removed: Some(args.remove),
                message: None,
            },
            Ok(ApplyOutcome::Ignored(reason)) => {
                ReactOutput::refused(ReactStatus::NotFound, reason)
            }
            Err(e) => {
                tracing::warn!(agent_id = %ctx.session.0, "could not save an agent's reaction: {e}");
                ReactOutput::refused(ReactStatus::Failed, "the reaction could not be saved")
            }
        };
        ctx.reactions.note(&done);
        Ok(done)
    }
}

#[cfg(test)]
impl ReactToMessage {
    pub(crate) fn for_tests() -> Self {
        use crate::storage::{sql::SqlStore, sqlite::SqlStorage};
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        SqlStorage::init_schema(&conn).unwrap();
        Self {
            agent_name: "Aria".into(),
            storage: Arc::new(VizierStorage::new(SqlStorage::new(SqlStore::sqlite(conn)))),
            transport: VizierTransport::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};

    use super::*;
    use crate::{
        agents::tools::tests_support::context,
        schema::{VizierRequestContent, VizierResponse, VizierResponseContent},
        transport::SessionFrame,
    };

    fn chat(topic: &str) -> VizierSession {
        VizierSession(
            "aria".into(),
            VizierChannelId::HTTP("alice".into(), "webui".into()),
            Some(topic.into()),
        )
    }

    fn at(second: i64) -> crate::time::Timestamp {
        chrono::Local.timestamp_opt(1_800_000_000 + second, 0).unwrap()
    }

    async fn wrote(tool: &ReactToMessage, session: &VizierSession, when: crate::time::Timestamp) -> String {
        let request = VizierRequest {
            timestamp: when,
            user: "alice".into(),
            content: VizierRequestContent::Chat("hello".into()),
            ..Default::default()
        };
        let content = SessionHistoryContent::Request(request);
        tool.storage.save_session_history(session.clone(), content).await.unwrap()
    }

    fn turn(session: VizierSession, message: Option<&str>) -> ToolContext {
        let mut ctx = context(session);
        ctx.reactions.turn_message = message.map(str::to_string);
        ctx
    }

    async fn react(
        tool: &ReactToMessage,
        ctx: &ToolContext,
        emoji: &str,
        remove: bool,
        sent_at: Option<String>,
    ) -> ReactStatus {
        let input = ReactInput { emoji: emoji.into(), remove, sent_at };
        tool.call(input, ctx).await.unwrap().status
    }

    async fn on(tool: &ReactToMessage, uid: &str) -> Vec<String> {
        tool.storage.list_reactions(uid).await.unwrap().into_iter().map(|r| r.emoji).collect()
    }

    fn sent(second: i64) -> Option<String> {
        Some(at(second).to_rfc3339_opts(chrono::SecondsFormat::Secs, false))
    }

    #[tokio::test]
    async fn it_goes_to_the_turns_message_and_is_announced() {
        let tool = ReactToMessage::for_tests();
        let mut events = tool.transport.subscribe_session_events();
        let uid = wrote(&tool, &chat("t"), at(0)).await;
        let ctx = turn(chat("t"), Some(&uid));
        assert!(!ctx.reactions.standing());
        for _ in 0..2 {
            assert_eq!(react(&tool, &ctx, "👀", false, None).await, ReactStatus::Ok);
        }
        assert!(ctx.reactions.standing());

        let stored = tool.storage.list_reactions(&uid).await.unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].kind, ReactorKind::Agent);
        assert_eq!(stored[0].user_name.as_deref(), Some("Aria"));
        let event = events.recv().await.unwrap();
        assert!(matches!(
            event.frame,
            SessionFrame::Reactions { history_uid, reactions } if history_uid == uid && reactions == stored
        ));
    }

    #[tokio::test]
    async fn another_message_is_named_by_when_it_was_sent() {
        let tool = ReactToMessage::for_tests();
        let (first, twin) = (wrote(&tool, &chat("t"), at(0)).await, at(5));
        let earlier_at = twin + Duration::milliseconds(100);
        let earlier = wrote(&tool, &chat("t"), earlier_at).await;
        let later = wrote(&tool, &chat("t"), twin + Duration::milliseconds(400)).await;
        let elsewhere = wrote(&tool, &chat("other"), at(9)).await;
        let ctx = turn(chat("t"), Some(&later));

        assert_eq!(react(&tool, &ctx, "👍", false, sent(0)).await, ReactStatus::Ok);
        assert_eq!(on(&tool, &first).await, ["👍"]);
        assert_eq!(react(&tool, &ctx, "👍", false, sent(5)).await, ReactStatus::Ok);
        assert_eq!((on(&tool, &earlier).await.len(), on(&tool, &later).await.len()), (0, 1));
        // A finer time than the frontmatter's tells the two apart.
        let exact = Some(earlier_at.to_rfc3339());
        assert_eq!(react(&tool, &ctx, "👍", false, exact).await, ReactStatus::Ok);
        assert_eq!(on(&tool, &earlier).await, ["👍"]);
        // The same moment in another offset.
        let utc = at(0).with_timezone(&chrono::Utc).to_rfc3339();
        assert_eq!(react(&tool, &ctx, "🎉", false, Some(utc)).await, ReactStatus::Ok);
        for missing in [sent(9), sent(77), Some("yesterday".into())] {
            assert_eq!(react(&tool, &ctx, "👍", false, missing).await, ReactStatus::NotFound);
        }
        assert!(on(&tool, &elsewhere).await.is_empty());
    }

    #[tokio::test]
    async fn it_takes_back_only_its_own() {
        let tool = ReactToMessage::for_tests();
        let uid = wrote(&tool, &chat("t"), at(0)).await;
        let ctx = turn(chat("t"), Some(&uid));
        assert_eq!(react(&tool, &ctx, "👀", true, None).await, ReactStatus::Ok, "none to take back");
        react(&tool, &ctx, "👀", false, None).await;

        // A later turn of the same conversation.
        let next = turn(chat("t"), None);
        let person = Reactor { kind: ReactorKind::Person, id: "aria".into(), name: None };
        tool.storage.add_reaction(&uid, &person, "👀").await.unwrap();
        assert_eq!(react(&tool, &next, "👀", true, sent(0)).await, ReactStatus::Ok);
        let left = tool.storage.list_reactions(&uid).await.unwrap();
        assert_eq!(left.iter().map(|r| r.kind).collect::<Vec<_>>(), [ReactorKind::Person]);
        assert!(!next.reactions.standing());
    }

    #[tokio::test]
    async fn it_says_why_it_did_nothing() {
        let tool = ReactToMessage::for_tests();
        let uid = wrote(&tool, &chat("t"), at(0)).await;
        let ctx = turn(chat("t"), Some(&uid));
        assert_eq!(react(&tool, &ctx, "great", false, None).await, ReactStatus::NotAnEmoji);
        assert_eq!(react(&tool, &turn(chat("t"), None), "👍", false, None).await, ReactStatus::NoMessage);

        for channel in [
            VizierChannelId::DiscordChanel(1),
            VizierChannelId::Task("t".into(), at(0)),
            VizierChannelId::Subagent,
            VizierChannelId::Reflection(Box::new(chat("t"))),
        ] {
            let session = VizierSession("aria".into(), channel, None);
            let ctx = turn(session, Some(&uid));
            assert!(!tool.available(&ctx));
            assert_eq!(react(&tool, &ctx, "👍", false, None).await, ReactStatus::Unavailable);
        }
        assert!(on(&tool, &uid).await.is_empty());
        assert!(!ctx.reactions.standing());
    }

    #[tokio::test]
    async fn a_restarted_turn_knows_what_still_stands() {
        let tool = ReactToMessage::for_tests();
        let session = chat("t");
        let uid = wrote(&tool, &session, at(0)).await;
        let ctx = turn(session.clone(), Some(&uid));
        let by = crate::schema::ModelRef { provider: "p".into(), model: "m".into() };
        let mut expected = vec![];
        for (i, (emoji, remove)) in [("👀", false), ("👀", true), ("✅", false)].into_iter().enumerate() {
            let input = ReactInput { emoji: emoji.into(), remove, sent_at: None };
            let response = serde_json::to_value(tool.call(input, &ctx).await.unwrap()).unwrap();
            let result = VizierResponse {
                timestamp: at(0),
                content: VizierResponseContent::ToolResponse { response },
                ..Default::default()
            }
            .to_tool_result(i.to_string(), &crate::schema::NoopAttachmentResolver)
            .await
            .unwrap();
            let call = SessionHistoryContent::ToolCall {
                call_id: i.to_string(),
                name: NAME.into(),
                arguments: serde_json::json!({}),
            };
            tool.storage.save_session_history(session.clone(), call).await.unwrap();
            for content in crate::schema::messages_to_history_entries(&[result], &by) {
                tool.storage.save_session_history(session.clone(), content).await.unwrap();
            }
            let steps = tool.storage.list_session_history(session.clone(), None, None, None).await.unwrap();
            let resumed = ReactionTurn::default();
            resumed.restore(&steps);
            expected.push(resumed.standing());
        }
        assert_eq!(expected, [true, false, true]);
    }

    #[test]
    fn what_counts_as_an_emoji() {
        for yes in ["👍", "❤️", "1️⃣", "👨‍👩‍👧‍👦", "🇮🇩", "👍🏽", "🅰️", "ℹ️", "✅"] {
            assert!(is_emoji(yes), "{yes}");
        }
        for no in ["", "ok", "12", ":)", "👍 👍", "baik👍", "你好", &"👍".repeat(17)] {
            assert!(!is_emoji(no), "{no}");
        }
    }
}
