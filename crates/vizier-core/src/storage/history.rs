use crate::time::Timestamp;
use anyhow::Result;


use crate::{
    schema::{SessionHistory, SessionHistoryContent, TextAuthor, VizierSession},
    storage::VizierStorage,
};

/// Channels no person talks on: the system, subagents, dreams, reflections, tasks and
/// agent-to-agent. The one
/// copy every backend and the conversation listing use.
pub(crate) fn is_non_user_channel(channel_slug: &str) -> bool {
    channel_slug == "SYSTEM"
        || channel_slug == "SUBAGENT"
        || channel_slug.starts_with("DREAM__")
        || channel_slug.starts_with("REFLECTION__")
        || channel_slug.starts_with("task__")
        || channel_slug.starts_with("trigger__")
        || channel_slug.starts_with("inter_agent__")
}

/// How many entries of one conversation match a word query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionMatches {
    pub agent_id: String,
    /// The channel's slug.
    pub channel: String,
    pub topic: Option<String>,
    pub count: u64,
}

/// One entry whose text matches a word query.
#[derive(Debug, Clone)]
pub struct TextMatch {
    pub uid: String,
    pub agent_id: String,
    pub channel: String,
    pub topic: Option<String>,
    pub at: Timestamp,
    pub author: TextAuthor,
    pub text: String,
}

#[async_trait::async_trait]
pub trait HistoryStorage {
    /// Whether entries saved before they had searchable text are still being filled in.
    async fn history_text_pending(&self) -> Result<bool> {
        Ok(false)
    }

    /// The conversations of these agents with entries holding every word, and how many.
    async fn count_text_matches(
        &self,
        _agent_ids: &[String],
        _words: &[String],
    ) -> Result<Vec<SessionMatches>> {
        Ok(Vec::new())
    }

    /// The newest `limit` matching entries of these conversations.
    async fn text_matches(
        &self,
        _sessions: &[SessionMatches],
        _words: &[String],
        _limit: usize,
    ) -> Result<Vec<TextMatch>> {
        Ok(Vec::new())
    }

    /// The newest history entry of each agent that has any: when it was last active.
    async fn last_activity_by_agent(
        &self,
    ) -> Result<std::collections::HashMap<String, Timestamp>> {
        Ok(Default::default())
    }

    /// One saved entry of a session by its uid, or `None` when it is gone or this backend cannot
    /// look one up (the filesystem backend only exists to be migrated away from).
    async fn get_session_history_entry(
        &self,
        _session: &VizierSession,
        _uid: &str,
    ) -> Result<Option<SessionHistory>> {
        Ok(None)
    }

    /// A conversation brought in with an imported agent, each entry at its own time, in one
    /// transaction. Not fenced: the agent doesn't exist yet, so nothing owns it. Answers each
    /// entry's uid, in the order given.
    async fn import_session_history(
        &self,
        session: VizierSession,
        entries: Vec<(Timestamp, SessionHistoryContent)>,
    ) -> Result<Vec<String>>;

    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn save_session_history(
        &self,
        session: VizierSession,
        content: SessionHistoryContent,
    ) -> Result<String>;

    /// Newest-first-bounded, oldest-first-returned history for one session.
    ///
    /// `before` and `before_seq` together form the paging cursor: taken from the oldest entry
    /// of the previous page they address one exact entry, so a group of entries sharing a
    /// millisecond cannot be split across a page boundary. Passing `before` alone keeps the
    /// pre-`seq` behaviour, and `before_seq` without `before` is ignored.
    async fn list_session_history(
        &self,
        session: VizierSession,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<SessionHistory>>;

    /// History from one entry (inclusive) up to `before` (exclusive), oldest first, with no
    /// limit: what a reader holding a newer page loads to reach an older entry in one read,
    /// without leaving a gap (the WebUI's prompt ruler). Each cursor is an exact entry when its
    /// `seq` is given.
    async fn list_session_history_from(
        &self,
        session: VizierSession,
        from: Timestamp,
        from_seq: Option<i64>,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
    ) -> Result<Vec<SessionHistory>> {
        let after_from = |e: &SessionHistory| (e.timestamp, e.seq.unwrap_or(i64::MAX)) >= (from, from_seq.unwrap_or(i64::MIN));
        Ok(self
            .list_session_history(session, before, before_seq, None)
            .await?
            .into_iter()
            .filter(after_from)
            .collect())
    }

    /// Every request and response a session stored, oldest first, not filled and without the work
    /// between them: the cheap read behind the list of a conversation's prompts.
    async fn list_session_exchanges(&self, session: VizierSession) -> Result<Vec<SessionHistory>> {
        Ok(self
            .list_session_history(session, None, None, None)
            .await?
            .into_iter()
            .filter(|entry| {
                matches!(entry.content, SessionHistoryContent::Request(_) | SessionHistoryContent::Response(_))
            })
            .collect())
    }

    async fn list_session_by_time_window(
        &self,
        session: VizierSession,
        start_datetime: Option<Timestamp>,
        end_datetime: Option<Timestamp>,
    ) -> Result<Vec<SessionHistory>>;

    async fn list_session_history_until_checkpoint(
        &self,
        session: VizierSession,
        before: Option<Timestamp>,
    ) -> Result<(Vec<SessionHistory>, Option<String>)>;

    /// For a reflection: the point it has read to, and every entry from the last checkpoint at
    /// or before that point, in `seq` order. The point is the later of `after_seq` and the last
    /// entry written up to `since`.
    async fn list_session_history_for_learning(
        &self,
        _session: &VizierSession,
        _after_seq: Option<i64>,
        _since: Option<Timestamp>,
    ) -> Result<(i64, Vec<SessionHistory>)> {
        Ok((0, vec![]))
    }

    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn save_checkpoint(
        &self,
        session: VizierSession,
        handover: Option<String>,
    ) -> Result<SessionHistory>;

    /// How many requests the session has stored, across checkpoints.
    async fn count_session_requests(&self, session: VizierSession) -> Result<usize> {
        Ok(self
            .list_session_history(session, None, None, None)
            .await?
            .iter()
            .filter(|entry| matches!(entry.content, SessionHistoryContent::Request(_)))
            .count())
    }
}

/// Save one entry, retrying twice (after 100 ms, then 400 ms) while SQLite reports the
/// database busy; any other failure, or a third busy one, is returned.
pub async fn save_with_busy_retry(
    storage: &VizierStorage,
    session: &VizierSession,
    content: SessionHistoryContent,
) -> Result<String> {
    const BUSY_RETRIES_MS: [u64; 2] = [100, 400];
    let mut attempt = 0;
    loop {
        match storage.save_session_history(session.clone(), content.clone()).await {
            Ok(uid) => return Ok(uid),
            Err(e) => {
                let busy = {
                    let msg = e.to_string().to_lowercase();
                    msg.contains("database is locked") || msg.contains("busy")
                };
                if busy && let Some(ms) = BUSY_RETRIES_MS.get(attempt) {
                    attempt += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(*ms)).await;
                    continue;
                }
                return Err(e);
            }
        }
    }
}

#[async_trait::async_trait]
impl HistoryStorage for VizierStorage {
    async fn history_text_pending(&self) -> Result<bool> {
        self.0.history_text_pending().await
    }

    async fn count_text_matches(
        &self,
        agent_ids: &[String],
        words: &[String],
    ) -> Result<Vec<SessionMatches>> {
        self.0.count_text_matches(agent_ids, words).await
    }

    async fn text_matches(
        &self,
        sessions: &[SessionMatches],
        words: &[String],
        limit: usize,
    ) -> Result<Vec<TextMatch>> {
        self.0.text_matches(sessions, words, limit).await
    }

    async fn get_session_history_entry(
        &self,
        session: &VizierSession,
        uid: &str,
    ) -> Result<Option<SessionHistory>> {
        self.0.get_session_history_entry(session, uid).await
    }

    async fn last_activity_by_agent(
        &self,
    ) -> Result<std::collections::HashMap<String, Timestamp>> {
        self.0.last_activity_by_agent().await
    }

    async fn import_session_history(
        &self,
        session: VizierSession,
        entries: Vec<(Timestamp, SessionHistoryContent)>,
    ) -> Result<Vec<String>> {
        self.0.import_session_history(session, entries).await
    }

    async fn save_session_history(
        &self,
        session: VizierSession,
        content: SessionHistoryContent,
    ) -> Result<String> {
        self.0.save_session_history(session, content).await
    }

    async fn list_session_history(
        &self,
        session: VizierSession,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
        limit: Option<usize>,
    ) -> Result<Vec<SessionHistory>> {
        self.0
            .list_session_history(session, before, before_seq, limit)
            .await
    }

    async fn list_session_history_from(
        &self,
        session: VizierSession,
        from: Timestamp,
        from_seq: Option<i64>,
        before: Option<Timestamp>,
        before_seq: Option<i64>,
    ) -> Result<Vec<SessionHistory>> {
        self.0
            .list_session_history_from(session, from, from_seq, before, before_seq)
            .await
    }

    async fn list_session_exchanges(&self, session: VizierSession) -> Result<Vec<SessionHistory>> {
        self.0.list_session_exchanges(session).await
    }

    async fn list_session_by_time_window(
        &self,
        session: VizierSession,
        start_datetime: Option<Timestamp>,
        end_datetime: Option<Timestamp>,
    ) -> Result<Vec<SessionHistory>> {
        self.0
            .list_session_by_time_window(session, start_datetime, end_datetime)
            .await
    }

    async fn list_session_history_for_learning(
        &self,
        session: &VizierSession,
        after_seq: Option<i64>,
        since: Option<Timestamp>,
    ) -> Result<(i64, Vec<SessionHistory>)> {
        self.0
            .list_session_history_for_learning(session, after_seq, since)
            .await
    }

    async fn list_session_history_until_checkpoint(
        &self,
        session: VizierSession,
        before: Option<Timestamp>,
    ) -> Result<(Vec<SessionHistory>, Option<String>)> {
        self.0
            .list_session_history_until_checkpoint(session, before)
            .await
    }

    async fn save_checkpoint(
        &self,
        session: VizierSession,
        handover: Option<String>,
    ) -> Result<SessionHistory> {
        self.0.save_checkpoint(session, handover).await
    }

    async fn count_session_requests(&self, session: VizierSession) -> Result<usize> {
        self.0.count_session_requests(session).await
    }
}

#[cfg(test)]
mod channel_kind_tests {
    use super::is_non_user_channel;

    #[test]
    fn machinery_channels_are_not_user_channels() {
        assert!(!is_non_user_channel("http__alice__vizier-webui"));
        assert!(is_non_user_channel("task__brief__1700000000000"));
        assert!(is_non_user_channel("SUBAGENT"));
        assert!(is_non_user_channel("REFLECTION__a__discord__1__DEFAULT"));
    }
}
