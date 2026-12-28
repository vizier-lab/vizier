//! What cleanup asks of storage: which conversations have old messages, trimming a channel's
//! old messages, and whether anything still uses an upload.

use anyhow::Result;

use crate::schema::VizierSession;
use crate::storage::VizierStorage;

/// A conversation with at least one message older than a cutoff.
#[derive(Debug, Clone)]
pub struct DatedSession {
    pub session: VizierSession,
    /// Its first and last message, in milliseconds.
    pub first_at: i64,
    pub last_at: i64,
    /// Its highest message sequence number, when any message has one.
    pub max_seq: Option<i64>,
}

/// Where the next page of [`CleanupStorage::sessions_with_history_before`] starts: the last
/// conversation of the page before.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionCursor {
    pub agent_id: String,
    pub channel: String,
    pub topic: String,
}

/// What trimming a conversation removed.
#[derive(Debug, Clone, Default)]
pub struct Trimmed {
    pub messages: usize,
    /// The upload ids of the reply recordings that went with the messages.
    pub reply_audio: Vec<String>,
}

#[async_trait::async_trait]
pub trait CleanupStorage {
    /// Conversations with a message older than `cutoff_ms`, ordered by agent, channel and topic,
    /// starting after `after`. A row whose conversation can't be read is left out.
    async fn sessions_with_history_before(
        &self,
        cutoff_ms: i64,
        after: Option<&SessionCursor>,
        limit: usize,
    ) -> Result<(Vec<DatedSession>, Option<SessionCursor>)>;

    /// How many of a conversation's messages are older than `cutoff_ms`, and no later than
    /// `max_seq` when it is given.
    async fn count_history_before(
        &self,
        session: &VizierSession,
        cutoff_ms: i64,
        max_seq: Option<i64>,
    ) -> Result<usize>;

    /// Delete a conversation's messages older than `cutoff_ms` (and no later than `max_seq`),
    /// with their reactions, platform links and reply recordings, in one transaction. The
    /// recordings' uploads, and the conversation's old files, are the caller's to remove.
    async fn trim_history(
        &self,
        session: &VizierSession,
        cutoff_ms: i64,
        max_seq: Option<i64>,
    ) -> Result<Trimmed>;

    /// Whether anything still points at upload `file_id`: a conversation file, a reply
    /// recording, a message's attachment, a memory document or an agent's picture. Every place that keeps an
    /// upload's id is listed here; the others copy the bytes (artifacts) or keep files under
    /// their own prefix (apps).
    async fn is_upload_referenced(&self, file_id: &str) -> Result<bool>;

    /// Delete the run rows whose run conversation is `session`.
    async fn delete_task_runs_of(&self, session: &VizierSession) -> Result<usize>;
}

#[async_trait::async_trait]
impl CleanupStorage for VizierStorage {
    async fn sessions_with_history_before(
        &self,
        cutoff_ms: i64,
        after: Option<&SessionCursor>,
        limit: usize,
    ) -> Result<(Vec<DatedSession>, Option<SessionCursor>)> {
        self.0.sessions_with_history_before(cutoff_ms, after, limit).await
    }

    async fn count_history_before(
        &self,
        session: &VizierSession,
        cutoff_ms: i64,
        max_seq: Option<i64>,
    ) -> Result<usize> {
        self.0.count_history_before(session, cutoff_ms, max_seq).await
    }

    async fn trim_history(
        &self,
        session: &VizierSession,
        cutoff_ms: i64,
        max_seq: Option<i64>,
    ) -> Result<Trimmed> {
        self.0.trim_history(session, cutoff_ms, max_seq).await
    }

    async fn is_upload_referenced(&self, file_id: &str) -> Result<bool> {
        self.0.is_upload_referenced(file_id).await
    }

    async fn delete_task_runs_of(&self, session: &VizierSession) -> Result<usize> {
        self.0.delete_task_runs_of(session).await
    }
}
