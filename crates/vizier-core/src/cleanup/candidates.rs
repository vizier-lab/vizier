//! Which conversations a cleanup may touch, and which it has to leave for now.

use std::collections::HashMap;

use crate::dependencies::VizierDependencies;
use crate::schema::cleanup::SkipReason;
use crate::schema::{DetachedScriptState, Retention, SubagentState, VizierSession};
use crate::storage::cleanup::{CleanupStorage, DatedSession, SessionCursor};
use crate::storage::detached_script::DetachedScriptStorage;
use crate::storage::learning::LearningStorage;
use crate::storage::subagent::SubagentStorage;

/// Conversations are read and handled this many at a time.
pub(crate) const BATCH: usize = 200;

/// How cleanup treats one conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Treatment {
    /// Deleted, or its files cleared, once it has been quiet long enough.
    Whole,
    /// Trimmed: its old messages and files go, the channel stays.
    Stream,
    /// A worker's conversation, left to the conversation that hired it.
    Leave,
}

/// How `session` is treated. A worker's conversation follows its parent's; one whose parent is
/// gone is treated as a conversation of its own.
pub(crate) async fn treatment(deps: &VizierDependencies, session: &VizierSession) -> Treatment {
    match session.1.retention() {
        Retention::Whole => Treatment::Whole,
        Retention::Stream => Treatment::Stream,
        Retention::WithParent => {
            let Some(topic) = &session.2 else {
                return Treatment::Whole;
            };
            match deps.storage.subagent_by_worker(topic).await {
                Ok(Some(_)) => Treatment::Leave,
                Ok(None) => Treatment::Whole,
                Err(e) => {
                    tracing::warn!(agent_id = %session.0, "cleanup: could not find a worker's parent: {e}");
                    Treatment::Leave
                }
            }
        }
    }
}

/// Whether each agent learns from its chats, read once per run.
pub(crate) struct Learners(HashMap<String, bool>);

impl Learners {
    pub(crate) async fn load(deps: &VizierDependencies) -> Self {
        use crate::storage::agent::AgentStorage;
        let agents = match deps.storage.list_agents().await {
            Ok(agents) => agents,
            Err(e) => {
                tracing::warn!("cleanup: could not list agents: {e}");
                vec![]
            }
        };
        Self(agents.into_iter().map(|(id, config)| (id, config.reflects())).collect())
    }

    /// Whether `session`'s chat is learned from. An agent that can't be read counts as
    /// learning, so nothing it may still need is removed.
    pub(crate) fn learns(&self, session: &VizierSession) -> bool {
        session.1.reflects() && self.0.get(&session.0).copied().unwrap_or(true)
    }
}

/// Why a conversation can't be deleted or cleared now, if it can't.
pub(crate) async fn blocked(
    deps: &VizierDependencies,
    learners: &Learners,
    dated: &DatedSession,
    check_learning: bool,
) -> Option<SkipReason> {
    let session = &dated.session;
    if deps.session_files.has_active_turn(session).await {
        return Some(SkipReason::TurnActive);
    }
    match deps.storage.list_subagents(session, 0).await {
        Ok(workers) if workers.iter().any(|w| matches!(w.state, SubagentState::Running | SubagentState::Asking)) => {
            return Some(SkipReason::WorkerRunning);
        }
        Ok(_) => {}
        // Can't tell: leave it for the next run.
        Err(_) => return Some(SkipReason::WorkerRunning),
    }
    match deps.storage.list_detached_scripts(session, 0).await {
        Ok(scripts) if scripts.iter().any(|s| s.state == DetachedScriptState::Running) => {
            return Some(SkipReason::WorkerRunning);
        }
        Ok(_) => {}
        Err(_) => return Some(SkipReason::WorkerRunning),
    }
    if check_learning && learning_pending(deps, learners, session, dated.max_seq).await {
        return Some(SkipReason::LearningPending);
    }
    None
}

/// Whether the agent has yet to learn from some of the chat's messages.
async fn learning_pending(
    deps: &VizierDependencies,
    learners: &Learners,
    session: &VizierSession,
    max_seq: Option<i64>,
) -> bool {
    if !learners.learns(session) {
        return false;
    }
    match deps.storage.learning_progress(session).await {
        Ok(Some(progress)) => {
            progress.running || progress.reflected_seq.unwrap_or(-1) < max_seq.unwrap_or(-1)
        }
        Ok(None) => false,
        Err(_) => true,
    }
}

/// The last message of a channel the agent has learned from, so a trim stops there. `Err` when
/// learning is going on now.
pub(crate) async fn learned_up_to(
    deps: &VizierDependencies,
    learners: &Learners,
    session: &VizierSession,
) -> Result<Option<i64>, SkipReason> {
    if !learners.learns(session) {
        return Ok(None);
    }
    match deps.storage.learning_progress(session).await {
        Ok(Some(progress)) if progress.running => Err(SkipReason::LearningPending),
        Ok(Some(progress)) => Ok(Some(progress.reflected_seq.unwrap_or(-1))),
        // Nothing waits to be learned.
        Ok(None) => Ok(None),
        Err(_) => Err(SkipReason::LearningPending),
    }
}

/// Every conversation with a message older than `cutoff_ms`, a batch at a time.
pub(crate) struct Pages {
    cutoff_ms: i64,
    cursor: Option<SessionCursor>,
    done: bool,
}

impl Pages {
    pub(crate) fn new(cutoff_ms: i64) -> Self {
        Self { cutoff_ms, cursor: None, done: false }
    }

    pub(crate) async fn next(&mut self, deps: &VizierDependencies) -> anyhow::Result<Option<Vec<DatedSession>>> {
        if self.done {
            return Ok(None);
        }
        let (page, next) = deps
            .storage
            .sessions_with_history_before(self.cutoff_ms, self.cursor.as_ref(), BATCH)
            .await?;
        match next {
            Some(cursor) => self.cursor = Some(cursor),
            None => self.done = true,
        }
        Ok(Some(page))
    }
}
