//! Storage of what agents learn from their chats: the progress of each chat, the journal entries
//! and the changes each reflection made.

use std::collections::HashMap;

use anyhow::Result;

use crate::{
    learning::Failure,
    schema::{
        VizierSession,
        learning::{ChangeKind, LearningChange, LearningEntry, LearningProgress},
    },
    storage::VizierStorage,
    time::Timestamp,
};

/// How one reflection ended well.
#[derive(Debug, Clone)]
pub struct Finished {
    /// The last history row it reflected on.
    pub reflected_seq: i64,
    /// What it learned or noticed; `None` when there is nothing to keep.
    pub entry: Option<LearningEntry>,
    /// Part of the chat is still left to read.
    pub more_left: bool,
}

#[async_trait::async_trait]
pub trait LearningStorage {
    /// The agent's chats it answered in after `since`.
    async fn learning_chats_since(
        &self,
        agent_id: &str,
        since: Timestamp,
    ) -> Result<Vec<VizierSession>>;

    async fn learning_progress(&self, session: &VizierSession)
    -> Result<Option<LearningProgress>>;

    /// The nearest time after `after` any chat of the agent is due, running ones aside.
    async fn learning_next_due(
        &self,
        agent_id: &str,
        after: Timestamp,
    ) -> Result<Option<Timestamp>>;

    /// The agent's chats that are due at `now` and not running, longest waiting first.
    async fn learning_due(&self, agent_id: &str, now: Timestamp) -> Result<Vec<LearningProgress>>;

    /// The chat is due at `at`, and its failures are forgotten.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn learning_make_due(&self, session: &VizierSession, at: Timestamp) -> Result<()>;

    /// Take a due chat to reflect on it. `None` when it is not due or already taken.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn learning_claim(
        &self,
        session: &VizierSession,
        now: Timestamp,
    ) -> Result<Option<LearningProgress>>;

    /// Save the entry and how far the chat was read, together. A due time a turn set meanwhile
    /// is kept.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn learning_finish(
        &self,
        session: &VizierSession,
        finished: Finished,
        now: Timestamp,
    ) -> Result<()>;

    /// A try did not finish: due again later, or left alone after too many failures.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn learning_fail(
        &self,
        session: &VizierSession,
        failure: Failure,
        now: Timestamp,
    ) -> Result<()>;

    /// A try was stopped from outside: due again, with no failure counted.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn learning_release(&self, session: &VizierSession, now: Timestamp) -> Result<()>;

    /// [`Self::learning_release`] for every chat of the agent left running, and how many.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `agent:{agent_id}`.
    async fn learning_release_running(&self, agent_id: &str, now: Timestamp) -> Result<usize>;

    async fn learning_record_change(
        &self,
        agent_id: &str,
        reflection_id: &str,
        change: &LearningChange,
    ) -> Result<()>;

    /// What one reflection changed, in the order it did.
    async fn learning_changes(
        &self,
        agent_id: &str,
        reflection_id: &str,
    ) -> Result<Vec<LearningChange>>;

    /// The agent's entries written before `before`, newest first.
    async fn learning_entries(
        &self,
        agent_id: &str,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<LearningEntry>>;

    async fn learning_entry(&self, agent_id: &str, id: &str) -> Result<Option<LearningEntry>>;

    /// The entries no dream has reviewed that were written before `before`, oldest first.
    async fn learning_unreviewed(
        &self,
        agent_id: &str,
        before: Timestamp,
    ) -> Result<Vec<LearningEntry>>;

    async fn learning_unreviewed_count(&self, agent_id: &str) -> Result<usize>;

    /// How many entries each dream cycle of the agent reviewed.
    async fn learning_reviewed_counts(&self, agent_id: &str) -> Result<HashMap<String, usize>>;

    /// An imported agent's journal, written before the agent exists. Not fenced: no node owns an
    /// agent that doesn't exist yet.
    async fn learning_import_entries(&self, entries: &[LearningEntry]) -> Result<usize>;

    /// Mark entries as reviewed by a dream cycle. An entry is marked once.
    ///
    /// Fenced: refused with `OwnershipLost` when a newer owner holds `control`.
    async fn learning_mark_reviewed(
        &self,
        agent_id: &str,
        ids: &[String],
        cycle_id: &str,
        at: Timestamp,
    ) -> Result<()>;

    /// For each version of one memory or function that a reflection wrote, the entry it belongs
    /// to. A version with no entry is left out.
    async fn learning_versions(
        &self,
        agent_id: &str,
        kind: ChangeKind,
        bundle: &str,
        name: &str,
    ) -> Result<Vec<(i64, String)>>;
}

#[async_trait::async_trait]
impl LearningStorage for VizierStorage {
    async fn learning_chats_since(
        &self,
        agent_id: &str,
        since: Timestamp,
    ) -> Result<Vec<VizierSession>> {
        self.0.learning_chats_since(agent_id, since).await
    }

    async fn learning_progress(
        &self,
        session: &VizierSession,
    ) -> Result<Option<LearningProgress>> {
        self.0.learning_progress(session).await
    }

    async fn learning_next_due(
        &self,
        agent_id: &str,
        after: Timestamp,
    ) -> Result<Option<Timestamp>> {
        self.0.learning_next_due(agent_id, after).await
    }

    async fn learning_due(&self, agent_id: &str, now: Timestamp) -> Result<Vec<LearningProgress>> {
        self.0.learning_due(agent_id, now).await
    }

    async fn learning_make_due(&self, session: &VizierSession, at: Timestamp) -> Result<()> {
        self.0.learning_make_due(session, at).await
    }

    async fn learning_claim(
        &self,
        session: &VizierSession,
        now: Timestamp,
    ) -> Result<Option<LearningProgress>> {
        self.0.learning_claim(session, now).await
    }

    async fn learning_finish(
        &self,
        session: &VizierSession,
        finished: Finished,
        now: Timestamp,
    ) -> Result<()> {
        self.0.learning_finish(session, finished, now).await
    }

    async fn learning_fail(
        &self,
        session: &VizierSession,
        failure: Failure,
        now: Timestamp,
    ) -> Result<()> {
        self.0.learning_fail(session, failure, now).await
    }

    async fn learning_release(&self, session: &VizierSession, now: Timestamp) -> Result<()> {
        self.0.learning_release(session, now).await
    }

    async fn learning_release_running(&self, agent_id: &str, now: Timestamp) -> Result<usize> {
        self.0.learning_release_running(agent_id, now).await
    }

    async fn learning_record_change(
        &self,
        agent_id: &str,
        reflection_id: &str,
        change: &LearningChange,
    ) -> Result<()> {
        self.0
            .learning_record_change(agent_id, reflection_id, change)
            .await
    }

    async fn learning_changes(
        &self,
        agent_id: &str,
        reflection_id: &str,
    ) -> Result<Vec<LearningChange>> {
        self.0.learning_changes(agent_id, reflection_id).await
    }

    async fn learning_entries(
        &self,
        agent_id: &str,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<LearningEntry>> {
        self.0.learning_entries(agent_id, before, limit).await
    }

    async fn learning_entry(&self, agent_id: &str, id: &str) -> Result<Option<LearningEntry>> {
        self.0.learning_entry(agent_id, id).await
    }

    async fn learning_unreviewed(
        &self,
        agent_id: &str,
        before: Timestamp,
    ) -> Result<Vec<LearningEntry>> {
        self.0.learning_unreviewed(agent_id, before).await
    }

    async fn learning_unreviewed_count(&self, agent_id: &str) -> Result<usize> {
        self.0.learning_unreviewed_count(agent_id).await
    }

    async fn learning_reviewed_counts(&self, agent_id: &str) -> Result<HashMap<String, usize>> {
        self.0.learning_reviewed_counts(agent_id).await
    }

    async fn learning_import_entries(&self, entries: &[LearningEntry]) -> Result<usize> {
        self.0.learning_import_entries(entries).await
    }

    async fn learning_mark_reviewed(
        &self,
        agent_id: &str,
        ids: &[String],
        cycle_id: &str,
        at: Timestamp,
    ) -> Result<()> {
        self.0
            .learning_mark_reviewed(agent_id, ids, cycle_id, at)
            .await
    }

    async fn learning_versions(
        &self,
        agent_id: &str,
        kind: ChangeKind,
        bundle: &str,
        name: &str,
    ) -> Result<Vec<(i64, String)>> {
        self.0.learning_versions(agent_id, kind, bundle, name).await
    }
}
