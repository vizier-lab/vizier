//! What a model call is for, so `VizierModel` can record it,
//! and the guard that marks a turn failed when it ends without an answer.

use crate::schema::usage::UsageEvent;
use std::sync::Arc;



use crate::{
    schema::{AgentId, VizierSession, usage::UsageActivity},
    storage::{VizierStorage, usage::UsageStorage},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsagePurpose {
    /// One round of a chat, task, background or dream turn.
    Turn,
    /// A checkpoint summary, automatic or manual.
    Handover,
    /// `read_image` on a vision model.
    Vision,
    /// An image, speech, transcription or embedding call.
    Media,
    /// A trigger's triage call.
    Triage,
    /// Judging an action before it runs.
    ActionReview,
    /// A collection's topic reader judging a message.
    Routing,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TurnId(String);

impl TurnId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// The id of one call of an app's function that no turn makes.
    pub fn app_function() -> Self {
        Self(format!("app-fn:{}", uuid::Uuid::new_v4()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for TurnId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for TurnId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Required on every `VizierModel` completion: the compiler finds every call site, and none can
/// forget to say what it is for.
#[derive(Debug, Clone)]
pub struct UsageScope {
    pub session: Option<VizierSession>,
    pub purpose: UsagePurpose,
    pub turn: Option<TurnId>,
    pub round: Option<u32>,
    /// The `execute_python` call a media call was made from.
    pub call_id: Option<String>,
    /// Collects the images made under this scope, for the reply's footer.
    pub images: Option<ImageTally>,
}

pub type ImageTally = Arc<std::sync::Mutex<Vec<UsageEvent>>>;

tokio::task_local! {
    /// The scope an embedding reads when its caller cannot pass one: the memory and skill
    /// indexes are reached through storage, which has no session on the path.
    /// Set around each tool call a script makes, the turn's automatic recall and dream stages.
    pub static MEDIA_SCOPE: UsageScope;
}

/// The ambient media scope, or one with no conversation (activity Indexing).
pub fn media_scope() -> UsageScope {
    MEDIA_SCOPE
        .try_with(|s| s.clone())
        .unwrap_or_else(|_| UsageScope::media(None))
}

impl UsageScope {
    pub fn turn(session: Option<VizierSession>, turn: &TurnId, round: u32) -> Self {
        Self {
            session,
            purpose: UsagePurpose::Turn,
            turn: Some(turn.clone()),
            round: Some(round),
            call_id: None,
            images: None,
        }
    }

    /// A media call for `session`; with none, the call is Indexing.
    pub fn media(session: Option<VizierSession>) -> Self {
        Self {
            session,
            purpose: UsagePurpose::Media,
            turn: None,
            round: None,
            call_id: None,
            images: None,
        }
    }

    /// The same turn and round, as a media call made from `call_id`.
    pub fn for_media(&self, call_id: Option<String>) -> Self {
        Self {
            purpose: UsagePurpose::Media,
            call_id: call_id.or_else(|| self.call_id.clone()),
            ..self.clone()
        }
    }

    pub fn with_images(self, tally: ImageTally) -> Self {
        Self { images: Some(tally), ..self }
    }

    pub fn handover(session: Option<VizierSession>) -> Self {
        Self {
            session,
            purpose: UsagePurpose::Handover,
            turn: None,
            round: None,
            call_id: None,
            images: None,
        }
    }

    pub fn vision(session: Option<VizierSession>) -> Self {
        Self {
            session,
            purpose: UsagePurpose::Vision,
            turn: None,
            round: None,
            call_id: None,
            images: None,
        }
    }

    /// A trigger's triage call, recorded under the agent the trigger belongs to.
    pub fn triage() -> Self {
        Self { session: None, purpose: UsagePurpose::Triage, turn: None, round: None, call_id: None, images: None }
    }

    pub fn action_review(session: Option<VizierSession>) -> Self {
        Self { session, purpose: UsagePurpose::ActionReview, turn: None, round: None, call_id: None, images: None }
    }

    /// A collection's reader judging a message, counted under the turn's activity.
    pub fn routing(session: Option<VizierSession>) -> Self {
        Self {
            session,
            purpose: UsagePurpose::Routing,
            turn: None,
            round: None,
            call_id: None,
            images: None,
        }
    }

    pub fn activity(&self) -> UsageActivity {
        match (self.purpose, &self.session) {
            (UsagePurpose::Triage, _) => UsageActivity::TriggerTriage,
            (UsagePurpose::ActionReview, _) => UsageActivity::ActionReview,
            (UsagePurpose::Handover, _) => UsageActivity::Compaction,
            (UsagePurpose::Vision, _) => UsageActivity::Vision,
            (UsagePurpose::Routing, Some(session)) => session.1.usage_activity(),
            (UsagePurpose::Routing, None) => UsageActivity::Other,
            (UsagePurpose::Turn, Some(session)) => session.1.usage_activity(),
            (UsagePurpose::Turn, None) => UsageActivity::Other,
            (UsagePurpose::Media, Some(session)) => session.1.usage_activity(),
            (UsagePurpose::Media, None) => UsageActivity::Indexing,
        }
    }
}

/// Held for the length of a turn. Dropped without [`TurnGuard::succeeded`] — an error, the prompt
/// timeout, or the task being aborted, which drops the future — it records the turn as failed,
/// so the rounds already answered count as spent on a failed turn.
pub struct TurnGuard {
    turn: TurnId,
    agent_id: AgentId,
    storage: Arc<VizierStorage>,
    done: bool,
}

impl TurnGuard {
    pub fn new(agent_id: AgentId, storage: Arc<VizierStorage>) -> Self {
        Self {
            turn: TurnId::new(),
            agent_id,
            storage,
            done: false,
        }
    }

    pub fn turn(&self) -> &TurnId {
        &self.turn
    }

    pub fn succeeded(mut self) {
        self.done = true;
    }
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        // A drop while the runtime shuts down has nowhere to write; losing that mark is fine.
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (turn, agent_id, storage) = (
            self.turn.clone(),
            self.agent_id.clone(),
            self.storage.clone(),
        );
        handle.spawn(async move {
            if let Err(e) = storage
                .record_failed_turn(&turn, &agent_id, crate::time::now())
                .await
            {
                tracing::warn!(agent_id = %agent_id, "failed to record a failed turn's usage: {e}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use crate::storage::sql::SqlStore;

    use super::*;
    use crate::storage::sqlite::SqlStorage;

    fn storage() -> (Arc<VizierStorage>, SqlStore, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open_in_memory().unwrap();
        crate::storage::sqlite::init_usage_schema(&conn).unwrap();
        let conn = SqlStore::sqlite(conn);
        let storage = VizierStorage::new(SqlStorage::new(
            conn.clone(),
        ));
        (Arc::new(storage), conn, dir)
    }

    fn failed_turns(conn: &SqlStore) -> i64 {
        conn.lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM usage_failed_turn", [], |r| r.get(0))
            .unwrap()
    }

    /// The spawned write needs a moment on the runtime; yield until it lands or give up.
    async fn settle(conn: &SqlStore, want: i64) -> i64 {
        for _ in 0..50 {
            if failed_turns(conn) == want {
                break;
            }
            tokio::task::yield_now().await;
        }
        failed_turns(conn)
    }

    #[tokio::test]
    async fn a_guard_dropped_unanswered_marks_its_turn_failed() {
        let (storage, conn, _d) = storage();
        drop(TurnGuard::new("a".into(), storage.clone()));
        assert_eq!(settle(&conn, 1).await, 1);
    }

    #[tokio::test]
    async fn an_answered_turn_records_nothing() {
        let (storage, conn, _d) = storage();
        TurnGuard::new("a".into(), storage).succeeded();
        assert_eq!(settle(&conn, 1).await, 0);
    }

    #[test]
    fn a_scope_takes_its_activity_from_its_purpose_then_its_channel() {
        use crate::schema::VizierChannelId;
        let task = Some(VizierSession(
            "a".into(),
            VizierChannelId::Task("t".into(), crate::time::now()),
            None,
        ));
        assert_eq!(
            UsageScope::turn(task.clone(), &TurnId::new(), 1).activity(),
            UsageActivity::Scheduled
        );
        assert_eq!(
            UsageScope::handover(task.clone()).activity(),
            UsageActivity::Compaction
        );
        assert_eq!(UsageScope::vision(task).activity(), UsageActivity::Vision);
        assert_eq!(
            UsageScope::turn(None, &TurnId::new(), 1).activity(),
            UsageActivity::Other
        );
    }
}
