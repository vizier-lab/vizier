//! Running reflections: what a node shares, the queue of one agent instance, and one reflection
//! from claim to journal entry.
//!
//! The due times are stored, so they survive restarts and moves; the agent's loop only holds the
//! next moment to look.

use std::{collections::HashSet, sync::Arc, time::Duration};

use tokio::{sync::Semaphore, task::JoinSet, time::Instant};

use super::{
    BUSY_RECHECK, Failure, LIMIT_RECHECK, QUIET_PERIOD, WAIT_WARNING,
    prompt::{Lists, instruction, read_lists},
    stretch::next_stretch,
};
use crate::{
    agents::agent::VizierAgent,
    config::ReflectionConfig,
    dependencies::VizierDependencies,
    schema::{
        DreamStage, ErrorKind, VizierSession,
        learning::{LearningChange, LearningEntry, LearningProgress},
    },
    storage::{
        VizierStorage,
        agent::AgentStorage,
        detached_script::DetachedScriptStorage,
        dream_journal::DreamJournalStorage,
        history::HistoryStorage,
        learning::{Finished, LearningStorage},
        state::StateStorage,
        subagent::SubagentStorage,
    },
    time::Timestamp,
};

/// What the agents of one node share.
#[derive(Clone)]
pub struct NodeLearning {
    /// How long a chat stays quiet before it is reflected on. Only tests change it.
    pub(crate) quiet_period: Duration,
    /// One per reflection the node may run at once.
    slots: Arc<Semaphore>,
}

impl NodeLearning {
    pub(crate) fn new(limits: &ReflectionConfig) -> Self {
        Self {
            quiet_period: QUIET_PERIOD,
            slots: Arc::new(Semaphore::new(limits.max_per_node.get())),
        }
    }
}

/// The state key holding when an agent started learning from its chats: nothing written before
/// it is reflected on.
pub(crate) fn since_key(agent_id: &str) -> String {
    format!("learning_since:{agent_id}")
}

async fn learning_since(storage: &VizierStorage, agent_id: &str) -> anyhow::Result<Option<Timestamp>> {
    Ok(storage
        .get_state(since_key(agent_id))
        .await?
        .and_then(|value| value.as_i64())
        .map(crate::time::from_millis))
}

/// Gives an agent from before reflection its starting point: its last dream, or now when it
/// never dreamed. Chats it answered in after that dream are due at once. Does nothing for an
/// agent that has one.
pub(crate) async fn begin(storage: &VizierStorage, agent_id: &str) -> anyhow::Result<()> {
    if learning_since(storage, agent_id).await?.is_some() {
        return Ok(());
    }
    let mut last_dream = None;
    for stage in [DreamStage::Extraction, DreamStage::Consolidation] {
        let entry = storage
            .get_latest_dream_entry(agent_id.to_string(), stage)
            .await?;
        last_dream = last_dream.max(entry.map(|entry| entry.timestamp));
    }
    let now = crate::time::now();
    let reflects = storage
        .get_agent(agent_id)
        .await?
        .is_some_and(|config| config.reflects());
    if let Some(dreamed) = last_dream
        && reflects
    {
        for chat in storage.learning_chats_since(agent_id, dreamed).await? {
            if chat.1.reflects() {
                storage.learning_make_due(&chat, now).await?;
            }
        }
    }
    // Written last, so a failure above is tried again whole.
    start_from(storage, agent_id, last_dream.unwrap_or(now)).await
}

/// Nothing an agent wrote up to `at` is reflected on. Also set when reflection is turned on.
pub(crate) async fn start_from(
    storage: &VizierStorage,
    agent_id: &str,
    at: Timestamp,
) -> anyhow::Result<()> {
    storage
        .save_state(since_key(agent_id), at.timestamp_millis().into())
        .await
}

/// One agent instance's reflections: the next moment to look for due chats, and those running.
pub(crate) struct Reflections {
    agent: Arc<VizierAgent>,
    deps: VizierDependencies,
    running: JoinSet<()>,
    wake: Option<Instant>,
    warned: Option<Instant>,
}

impl Reflections {
    /// Looks at once: chats may have come due while the agent was not running.
    pub(crate) fn new(agent: Arc<VizierAgent>, deps: VizierDependencies) -> Self {
        Self {
            agent,
            deps,
            running: JoinSet::new(),
            wake: Some(Instant::now()),
            warned: None,
        }
    }

    pub(crate) fn wake_at(&self) -> Option<Instant> {
        self.wake
    }

    /// Looks again no later than `delay` from now.
    pub(crate) fn wake_in(&mut self, delay: Duration) {
        let at = Instant::now() + delay;
        self.wake = Some(self.wake.map_or(at, |wake| wake.min(at)));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// Waits for one reflection to end; its place may be what a due chat is waiting for.
    pub(crate) async fn join_next(&mut self) {
        if let Some(Err(e)) = self.running.join_next().await
            && e.is_panic()
        {
            tracing::error!(agent_id = %self.agent.agent_id(), "a reflection panicked: {e}");
            // Its chat would otherwise stay marked as running until the agent restarts.
            if self.running.is_empty() {
                self.release().await;
            }
        }
        self.wake_in(Duration::ZERO);
    }

    /// Stops every reflection at once, leaving their chats due for whoever runs the agent next.
    pub(crate) async fn stop(&mut self) {
        self.running.shutdown().await;
        self.release().await;
    }

    async fn release(&self) {
        let agent_id = self.agent.agent_id();
        if let Err(e) = self
            .deps
            .storage
            .learning_release_running(agent_id, crate::time::now())
            .await
        {
            // Whoever takes the agent next releases them again.
            tracing::debug!(agent_id = %agent_id, "could not release running reflections: {e}");
        }
    }

    /// Starts a reflection for every due chat that may have one now, longest waiting first, and
    /// sets when to look again. `busy` are the chats with a turn running or queued.
    pub(crate) async fn check(&mut self, busy: &HashSet<VizierSession>) {
        self.wake = None;
        if !self.agent.config().reflects() {
            return;
        }
        if let Err(e) = self.start_due(busy).await {
            tracing::warn!(agent_id = %self.agent.agent_id(), "could not look for chats to reflect on: {e}");
            self.wake_in(BUSY_RECHECK);
        }
    }

    async fn start_due(&mut self, busy: &HashSet<VizierSession>) -> anyhow::Result<()> {
        let storage = self.deps.storage.clone();
        let agent_id = self.agent.agent_id().to_string();
        let now = crate::time::now();
        let due = storage.learning_due(&agent_id, now).await?;
        self.warn_when_behind(&due, now);
        let limit = self.deps.config.reflection.max_per_agent.get();
        for progress in due {
            let session = &progress.session;
            if self.running.len() >= limit {
                self.wake_in(LIMIT_RECHECK);
                break;
            }
            // A busy chat waits, unless what is due ends at a checkpoint: that will not change.
            if (busy.contains(session) || has_background_work(&storage, session).await?)
                && !ends_at_checkpoint(&storage, &progress).await?
            {
                self.wake_in(BUSY_RECHECK);
                continue;
            }
            let Ok(slot) = self.deps.learning.slots.clone().try_acquire_owned() else {
                self.wake_in(LIMIT_RECHECK);
                break;
            };
            let Some(claimed) = storage.learning_claim(session, now).await? else {
                continue;
            };
            let agent = self.agent.clone();
            let storage = storage.clone();
            self.running.spawn(async move {
                let _slot = slot;
                run(&agent, &storage, claimed).await;
            });
        }
        if let Some(next) = storage.learning_next_due(&agent_id, now).await? {
            self.wake_in((next - now).to_std().unwrap_or_default());
        }
        Ok(())
    }

    /// Says so, at most once an hour, when reflections are not keeping up.
    fn warn_when_behind(&mut self, due: &[LearningProgress], now: Timestamp) {
        let late = |progress: &LearningProgress| {
            progress
                .due_at
                .is_some_and(|at| (now - at).to_std().is_ok_and(|waited| waited > WAIT_WARNING))
        };
        if !due.iter().any(late) {
            return;
        }
        if self
            .warned
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60 * 60))
        {
            return;
        }
        self.warned = Some(Instant::now());
        tracing::warn!(
            agent_id = %self.agent.agent_id(),
            waiting = due.len(),
            "chats have waited over 10 minutes for a reflection; raise `reflection.max_per_agent` \
             or `reflection.max_per_node` if the model provider allows it"
        );
    }
}

/// Whether work started in the chat has yet to report back.
async fn has_background_work(storage: &VizierStorage, session: &VizierSession) -> anyhow::Result<bool> {
    Ok(!storage.list_subagents(session, 0).await?.is_empty()
        || !storage.list_detached_scripts(session, 0).await?.is_empty())
}

async fn ends_at_checkpoint(
    storage: &VizierStorage,
    progress: &LearningProgress,
) -> anyhow::Result<bool> {
    let since = learning_since(storage, &progress.session.0).await?;
    let (after, rows) = storage
        .list_session_history_for_learning(&progress.session, progress.reflected_seq, since)
        .await?;
    Ok(next_stretch(rows, after).1.is_some_and(|stretch| stretch.closed))
}

/// One claimed chat, to its journal entry or its next try.
async fn run(agent: &VizierAgent, storage: &VizierStorage, progress: LearningProgress) {
    let session = progress.session.clone();
    let Err(error) = reflect(agent, storage, progress).await else {
        return;
    };
    if crate::storage::fence::is_ownership_lost(&error) {
        tracing::debug!(agent_id = %session.0, "dropping a reflection: {error}");
        return;
    }
    tracing::warn!(agent_id = %session.0, channel = ?session.1, "a reflection did not finish: {error}");
    if matches!(ErrorKind::classify(&error.to_string()), ErrorKind::ModelNotAllowed) {
        if let Err(e) = storage.learning_release(&session, crate::time::now()).await {
            tracing::warn!(agent_id = %session.0, "could not release a reflection refused by a role: {e}");
        }
        return;
    }
    let failure = match ErrorKind::classify(&error.to_string()) {
        ErrorKind::RateLimited => Failure::RateLimited,
        _ => Failure::Error,
    };
    if let Err(e) = storage
        .learning_fail(&session, failure, crate::time::now())
        .await
    {
        tracing::warn!(agent_id = %session.0, "could not record a failed reflection: {e}");
    }
}

async fn reflect(
    agent: &VizierAgent,
    storage: &VizierStorage,
    progress: LearningProgress,
) -> anyhow::Result<()> {
    let session = progress.session;
    let since = learning_since(storage, &session.0).await?;
    let (after, rows) = storage
        .list_session_history_for_learning(&session, progress.reflected_seq, since)
        .await?;
    let (after, stretch) = next_stretch(rows, after);
    let Some(stretch) = stretch else {
        let finished = Finished {
            reflected_seq: after,
            entry: None,
            more_left: false,
        };
        return storage
            .learning_finish(&session, finished, crate::time::now())
            .await;
    };

    let id = progress
        .reflection_id
        .ok_or_else(|| anyhow::anyhow!("a claimed chat has no reflection id"))?;
    let already = storage.learning_changes(&session.0, &id).await?;
    let answer = agent
        .reflect(&session, &id, &stretch, instruction(&stretch, &already))
        .await?;
    let changes = storage.learning_changes(&session.0, &id).await?;
    let finished = Finished {
        reflected_seq: stretch.read_to,
        entry: entry(id, &session, read_lists(&answer), &changes),
        more_left: stretch.more_left,
    };
    storage
        .learning_finish(&session, finished, crate::time::now())
        .await
}

/// The journal entry of a reflection: none when it changed nothing and had nothing to say.
fn entry(
    id: String,
    session: &VizierSession,
    mut lists: Lists,
    changes: &[LearningChange],
) -> Option<LearningEntry> {
    if lists.learned.is_empty() && !changes.is_empty() {
        let things: HashSet<_> = changes
            .iter()
            .map(|change| (change.kind, &change.bundle, &change.name))
            .collect();
        let n = things.len();
        let plural = if n == 1 { "" } else { "s" };
        lists.learned.push(format!("Changed {n} thing{plural}"));
    }
    (!lists.learned.is_empty() || !lists.noticed.is_empty()).then(|| LearningEntry {
        id,
        agent_id: session.0.clone(),
        session: session.clone(),
        learned: lists.learned,
        noticed: lists.noticed,
        created_at: crate::time::now(),
        reviewed_by: None,
        reviewed_at: None,
    })
}

impl VizierAgent {
    /// A checkpoint closed part of this chat, so it is due for a reflection now.
    pub(crate) async fn learn_from_checkpoint(&self, session: &VizierSession) {
        if !self.config().reflects() || !session.1.reflects() {
            return;
        }
        if let Err(e) = self
            .storage
            .learning_make_due(session, crate::time::now())
            .await
        {
            tracing::warn!(agent_id = %session.0, "could not make a chat due for a reflection: {e}");
        }
        self.checkpointed.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::stretch::tests::session;
    use crate::schema::{
        SessionHistoryContent,
        dream_journal::DreamJournalEntry,
        learning::{ChangeAction, ChangeKind},
    };

    fn change(name: &str, seq: i64) -> LearningChange {
        LearningChange {
            kind: ChangeKind::Memory,
            action: ChangeAction::Updated,
            bundle: "default".into(),
            name: name.into(),
            seq,
        }
    }

    fn lists(learned: &[&str], noticed: &[&str]) -> Lists {
        Lists {
            learned: learned.iter().map(|s| s.to_string()).collect(),
            noticed: noticed.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// Three agents from before reflection: one that dreamed, one with dreams on that never
    /// did, and one with dreams off.
    #[tokio::test]
    async fn learning_starts_at_the_last_dream_or_now_after_an_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(crate::config::VizierConfig::with_workspace(
            dir.path().to_path_buf(),
        ))
        .await
        .unwrap();
        let storage = &deps.storage;
        let chat_of = |agent: &str, topic: &str| {
            VizierSession(agent.into(), session().1, Some(topic.into()))
        };
        for (agent, dreams) in [("dreamed", true), ("never", true), ("off", false)] {
            let mut config = crate::tests_support::agent_config(agent);
            config.dream_enabled = dreams;
            storage.create_agent(agent, &config).await.unwrap();
        }
        let dreamed_at = crate::time::now() - Duration::from_secs(3600);
        for agent in ["dreamed", "off"] {
            storage
                .save_dream_entry(DreamJournalEntry {
                    id: format!("{agent}-dream"),
                    dream_cycle_id: "c".into(),
                    agent_id: agent.into(),
                    timestamp: dreamed_at,
                    stage: DreamStage::Consolidation,
                    source_sessions: vec![],
                    session_context: None,
                    content: "done".into(),
                    duration_ms: None,
                    provider_used: None,
                    model_used: None,
                    failed: false,
                })
                .await
                .unwrap();
        }
        for agent in ["dreamed", "never", "off"] {
            let answered = SessionHistoryContent::AssistantMessage("ok".into());
            storage
                .save_session_history(chat_of(agent, "answered"), answered)
                .await
                .unwrap();
            let command = SessionHistoryContent::Command("lobotomy".into());
            storage
                .save_session_history(chat_of(agent, "untouched"), command)
                .await
                .unwrap();
        }

        for agent in ["dreamed", "never", "off"] {
            begin(storage, agent).await.unwrap();
        }
        let due = |agent: &'static str| async move {
            let later = crate::time::now() + Duration::from_secs(1);
            let due = storage.learning_due(agent, later).await.unwrap();
            due.into_iter().map(|p| p.session.2.unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(due("dreamed").await, ["answered"]);
        assert!(due("never").await.is_empty());
        assert!(due("off").await.is_empty());

        let since = |agent| async move { learning_since(storage, agent).await.unwrap().unwrap() };
        assert_eq!(
            since("dreamed").await.timestamp_millis(),
            dreamed_at.timestamp_millis()
        );
        assert!(since("never").await > dreamed_at);

        // Once only.
        let first = since("never").await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        begin(storage, "never").await.unwrap();
        assert_eq!(since("never").await, first);
    }

    #[test]
    fn learning_writes_an_entry_only_when_there_is_something_to_keep() {
        let build = |l, changes: &[LearningChange]| entry("r".into(), &session(), l, changes);
        assert!(build(Lists::default(), &[]).is_none());

        let noticed = build(lists(&[], &["a checklist"]), &[]).unwrap();
        assert_eq!((noticed.learned.len(), noticed.noticed.len()), (0, 1));
        assert_eq!(build(lists(&["x"], &[]), &[]).unwrap().learned, ["x"]);

        // Changes without a word about them: two versions of one memory are one thing.
        let silent = build(Lists::default(), &[change("a", 1), change("a", 2)]).unwrap();
        assert_eq!(silent.learned, ["Changed 1 thing"]);
        let silent = build(lists(&[], &["y"]), &[change("a", 1), change("b", 1)]).unwrap();
        assert_eq!(silent.learned, ["Changed 2 things"]);
    }
}
