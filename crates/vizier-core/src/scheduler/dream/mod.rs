mod prompts;

use std::str::FromStr;

use anyhow::Result;
use chrono::Duration;
use croner::Cron;

use crate::{
    dependencies::VizierDependencies,
    schema::{
        DreamStage, DreamStatus, VizierChannelId, VizierRequest, VizierRequestContent,
        VizierResponseContent, VizierSession, dream_journal::DreamJournalEntry,
        learning::LearningEntry,
    },
    storage::{
        agent::AgentStorage, dream::DreamStorage, dream_journal::DreamJournalStorage,
        learning::LearningStorage,
    },
};

pub struct DreamScheduler {
    deps: VizierDependencies,
}

impl DreamScheduler {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }

    /// A cycle runs in a task of the process that holds control, so a status still non-idle when
    /// control is claimed was left by a process that stopped mid-dream: nothing is running it.
    /// Reset it, or neither the schedule nor "Dream now" would ever start that agent's dream again.
    pub async fn recover(&self) {
        let agents = match self.deps.storage.list_agents().await {
            Ok(agents) => agents,
            Err(e) => {
                tracing::warn!("could not read agents to recover dream status: {e}");
                return;
            }
        };
        for (agent_id, _) in agents {
            let Ok(Some(status)) = self.deps.storage.get_dream_status(&agent_id).await else {
                continue;
            };
            if matches!(status, DreamStatus::Idle) {
                continue;
            }
            tracing::info!("resetting the interrupted dream status of agent '{}'", agent_id);
            if let DreamStatus::Reviewing {
                cycle_id,
                total_entries,
                reviewed_entries,
                ..
            } = status
                && reviewed_entries < total_entries
            {
                let reason = "Vizier stopped while this dream was running.";
                Self::save_failure(&self.deps, &agent_id, &cycle_id, &[], reason).await;
            }
            let _ = self.deps.storage.set_dream_status(&agent_id, DreamStatus::Idle).await;
        }
    }

    /// Check all agents and trigger dream cycles as needed (called every scheduler tick)
    pub async fn tick(&self) -> Result<()> {
        let agents = self.deps.storage.list_agents().await?;

        for (agent_id, config) in agents {
            if !config.dream_enabled {
                continue;
            }

            // Check if already dreaming
            let status = self
                .deps
                .storage
                .get_dream_status(&agent_id)
                .await
                .unwrap_or(None);

            if !matches!(status, Some(DreamStatus::Idle) | None) {
                continue;
            }

            // Parse cron
            let cron_str = match &config.dream_schedule {
                Some(s) => s.clone(),
                None => continue,
            };
            let cron = match Cron::from_str(&cron_str) {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(
                        "Invalid dream cron expression for agent '{}': {}",
                        agent_id,
                        e
                    );
                    continue;
                }
            };
            let last = self
                .deps
                .storage
                .get_last_dream_time(&agent_id)
                .await?
                .unwrap_or(crate::time::now() - Duration::hours(24));
            let next = match cron.find_next_occurrence(&last, true) {
                Ok(n) => n,
                Err(e) => {
                    tracing::warn!(
                        "Failed to find next dream occurrence for agent '{}': {}",
                        agent_id,
                        e
                    );
                    continue;
                }
            };

            if next <= crate::time::now()
                && let Err(e) = self.trigger_dream(&agent_id).await
            {
                tracing::error!("Failed to trigger dream for agent '{}': {}", agent_id, e);
            }
        }

        Ok(())
    }

    /// Trigger a dream cycle for a specific agent.
    /// Returns immediately — the actual dream runs in a background task.
    pub async fn trigger_dream(&self, agent_id: &str) -> Result<()> {
        let config = self
            .deps
            .storage
            .get_agent(agent_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("agent not found"))?;

        if !config.dream_enabled {
            return Ok(());
        }

        // One cycle at a time: a second "Dream now" while one runs is a no-op.
        let status = self.deps.storage.get_dream_status(agent_id).await.unwrap_or(None);
        if !matches!(status, Some(DreamStatus::Idle) | None) {
            tracing::info!("Agent '{}' is already dreaming; trigger ignored", agent_id);
            return Ok(());
        }

        let cycle_id = uuid::Uuid::new_v4().to_string();
        let now = crate::time::now();
        // What is written from here on is left for the next dream.
        let entries = self.deps.storage.learning_unreviewed(agent_id, now).await?;
        // The schedule counts from here even with nothing to review, so a dream skipped at its
        // time does not start as soon as an entry appears.
        self.deps.storage.set_last_dream_time(agent_id, now).await?;
        if entries.is_empty() {
            tracing::debug!("Nothing to dream about for agent '{}'", agent_id);
            return Ok(());
        }

        // Set before anything slow, so the cycle reads as running (and cannot be triggered
        // twice) from the moment it is accepted.
        self.deps
            .storage
            .set_dream_status(
                agent_id,
                DreamStatus::Reviewing {
                    started_at: now,
                    cycle_id: cycle_id.clone(),
                    total_entries: entries.len(),
                    reviewed_entries: 0,
                },
            )
            .await?;

        let deps = self.deps.clone();
        let agent_id = agent_id.to_string();
        tokio::spawn(async move {
            Self::run_cycle(deps, agent_id, cycle_id, now, entries).await;
        });

        Ok(())
    }

    /// One turn per batch of entries. A batch is marked reviewed once its turn answers, and the
    /// first that does not ends the cycle.
    async fn run_cycle(
        deps: VizierDependencies,
        agent_id: String,
        cycle_id: String,
        started_at: crate::time::Timestamp,
        entries: Vec<LearningEntry>,
    ) {
        let mut blocks = vec![];
        for entry in &entries {
            let changes = deps.storage.learning_changes(&agent_id, &entry.id).await;
            let changes = changes.unwrap_or_else(|e| {
                tracing::warn!(agent_id, "could not read what an entry changed: {e}");
                vec![]
            });
            blocks.push(prompts::entry_block(entry, &changes));
        }

        let mut reviewed = 0;
        let mut failed = false;
        for size in prompts::batches(&blocks) {
            let batch = &entries[reviewed..reviewed + size];
            let mut chats: Vec<VizierSession> = vec![];
            for entry in batch {
                if !chats.contains(&entry.session) {
                    chats.push(entry.session.clone());
                }
            }
            let instruction = prompts::instruction(&blocks[reviewed..reviewed + size]);

            if let Err(reason) =
                Self::review(&deps, &agent_id, &cycle_id, &chats, instruction).await
            {
                tracing::warn!(agent_id, "the dream cycle for '{agent_id}' stopped: {reason}");
                Self::save_failure(&deps, &agent_id, &cycle_id, &chats, &reason).await;
                failed = true;
                break;
            }

            let ids: Vec<String> = batch.iter().map(|e| e.id.clone()).collect();
            let marked = deps
                .storage
                .learning_mark_reviewed(&agent_id, &ids, &cycle_id, crate::time::now())
                .await;
            if let Err(e) = marked {
                tracing::warn!(agent_id, "could not mark journal entries reviewed: {e}");
                break;
            }
            reviewed += size;
            let _ = deps
                .storage
                .set_dream_status(
                    &agent_id,
                    DreamStatus::Reviewing {
                        started_at,
                        cycle_id: cycle_id.clone(),
                        total_entries: entries.len(),
                        reviewed_entries: reviewed,
                    },
                )
                .await;
        }

        deps.notifications
            .dream_ended(&agent_id, &cycle_id, reviewed as u64, failed, crate::time::now())
            .await;
        let _ = deps
            .storage
            .set_dream_status(&agent_id, DreamStatus::Idle)
            .await;
    }

    /// One dream turn. `Err` says why it did not answer.
    async fn review(
        deps: &VizierDependencies,
        agent_id: &str,
        cycle_id: &str,
        chats: &[VizierSession],
        instruction: String,
    ) -> Result<(), String> {
        let (tx, rx) = deps
            .transport
            .reply_channel()
            .await
            .map_err(|e| e.to_string())?;
        let own = VizierSession(
            agent_id.to_string(),
            VizierChannelId::System,
            Some("dream-review".to_string()),
        );
        deps.transport
            .send_request(
                VizierSession(
                    agent_id.to_string(),
                    VizierChannelId::Dream(Box::new(own), DreamStage::Review),
                    Some(cycle_id.to_string()),
                ),
                VizierRequest {
                    timestamp: crate::time::now(),
                    user: agent_id.to_string(),
                    content: VizierRequestContent::Unattended(instruction),
                    metadata: serde_json::json!({
                        "dream_cycle_id": cycle_id,
                        "source_sessions": chats.iter().map(|s| s.to_slug()).collect::<Vec<_>>(),
                        // The chats themselves, whose files this turn may read and keep.
                        "source_session_data": chats,
                    }),
                    ..Default::default()
                },
                Some(tx),
            )
            .await
            .map_err(|e| e.to_string())?;

        while let Ok(response) = rx.recv_async().await {
            if !response.ends_turn() {
                continue;
            }
            return match response.content {
                VizierResponseContent::Message { .. } | VizierResponseContent::AudioReply(..) => {
                    Ok(())
                }
                VizierResponseContent::Error { message, .. } => Err(message),
                _ => Err("The dream was stopped before it answered.".to_string()),
            };
        }
        Err("The dream ended without an answer.".to_string())
    }

    /// The journal entry of a cycle that stopped, so it shows and says why.
    async fn save_failure(
        deps: &VizierDependencies,
        agent_id: &str,
        cycle_id: &str,
        chats: &[VizierSession],
        reason: &str,
    ) {
        let entry = DreamJournalEntry {
            id: uuid::Uuid::new_v4().to_string(),
            dream_cycle_id: cycle_id.to_string(),
            agent_id: agent_id.to_string(),
            timestamp: crate::time::now(),
            stage: DreamStage::Review,
            source_sessions: chats.iter().map(|s| s.to_slug()).collect(),
            session_context: None,
            content: reason.to_string(),
            duration_ms: None,
            provider_used: None,
            model_used: None,
            failed: true,
        };
        if let Err(e) = deps.storage.save_dream_entry(entry).await {
            tracing::error!("Failed to save dream journal entry for '{}': {}", agent_id, e);
        }
    }

    /// Get dream status for an agent
    pub async fn get_status(&self, agent_id: &str) -> Result<DreamStatus> {
        Ok(self
            .deps
            .storage
            .get_dream_status(agent_id)
            .await?
            .unwrap_or(DreamStatus::Idle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ErrorKind;
    use crate::storage::learning::Finished;
    use crate::transport::Inbox;

    async fn setup() -> (VizierDependencies, Inbox, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(crate::config::VizierConfig::with_workspace(
            dir.path().to_path_buf(),
        ))
        .await
        .unwrap();
        let mut config = crate::tests_support::agent_config("plug");
        config.dream_enabled = true;
        deps.storage.create_agent("plug", &config).await.unwrap();
        let inbox = deps.transport.register_agent("plug".into()).await;
        (deps, inbox, dir)
    }

    async fn write_entry(deps: &VizierDependencies, n: usize) {
        let session = VizierSession(
            "plug".into(),
            VizierChannelId::System,
            Some(format!("chat-{n}")),
        );
        let entry = LearningEntry {
            id: format!("r{n}"),
            agent_id: "plug".into(),
            session: session.clone(),
            learned: vec![format!("fact {n}")],
            noticed: vec![],
            created_at: crate::time::now(),
            reviewed_by: None,
            reviewed_at: None,
        };
        let now = crate::time::now();
        deps.storage.learning_make_due(&session, now).await.unwrap();
        deps.storage.learning_claim(&session, now).await.unwrap().unwrap();
        let finished = Finished {
            reflected_seq: 1,
            entry: Some(entry),
            more_left: false,
        };
        deps.storage.learning_finish(&session, finished, now).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }

    /// Takes the next dream turn and answers it, returning the instruction it carried.
    async fn answer(inbox: &Inbox, content: VizierResponseContent) -> String {
        let got = tokio::time::timeout(std::time::Duration::from_secs(5), inbox.recv_request())
            .await
            .expect("a dream turn")
            .unwrap();
        let VizierRequestContent::Unattended(text) = got.request.content else {
            panic!("not a dream turn");
        };
        let response = crate::schema::VizierResponse {
            content,
            ..Default::default()
        };
        got.response_tx.unwrap().send_async(response).await.unwrap();
        text
    }

    fn done() -> VizierResponseContent {
        VizierResponseContent::Message {
            content: "tidied".into(),
            stats: None,
        }
    }

    async fn until_idle(deps: &VizierDependencies) {
        for _ in 0..500 {
            let status = deps.storage.get_dream_status("plug").await.unwrap();
            if matches!(status, Some(DreamStatus::Idle)) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the dream did not end");
    }

    #[tokio::test]
    async fn learning_a_dream_that_fails_keeps_what_it_finished() {
        let (deps, inbox, _dir) = setup().await;
        for n in 0..41 {
            write_entry(&deps, n).await;
        }
        DreamScheduler::new(deps.clone()).trigger_dream("plug").await.unwrap();

        let first = answer(&inbox, done()).await;
        assert!(first.contains("fact 0") && !first.contains("fact 40"), "{first}");
        // Written while the dream runs: left for the next one.
        write_entry(&deps, 100).await;
        let second = answer(
            &inbox,
            VizierResponseContent::Error {
                kind: ErrorKind::Completion,
                message: "the provider is down".into(),
            },
        )
        .await;
        assert!(second.contains("fact 40") && !second.contains("fact 100"), "{second}");
        until_idle(&deps).await;

        let later = crate::time::now();
        let left = deps.storage.learning_unreviewed("plug", later).await.unwrap();
        let left: Vec<_> = left.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(left, ["r40", "r100"]);
        let journal = deps.storage.list_dream_entries("plug".into(), None, None).await.unwrap();
        assert_eq!(journal.len(), 1);
        assert!(journal[0].failed);
        assert_eq!(journal[0].content, "the provider is down");
    }

    #[tokio::test]
    async fn learning_nothing_to_review_moves_the_schedule_and_asks_nobody() {
        let (deps, inbox, _dir) = setup().await;
        let scheduler = DreamScheduler::new(deps.clone());
        scheduler.trigger_dream("plug").await.unwrap();

        assert!(deps.storage.get_last_dream_time("plug").await.unwrap().is_some());
        assert!(deps.storage.get_dream_status("plug").await.unwrap().is_none());
        let asked =
            tokio::time::timeout(std::time::Duration::from_millis(100), inbox.recv_request()).await;
        assert!(asked.is_err(), "nothing was sent to the agent");
    }

    #[tokio::test]
    async fn learning_a_dream_interrupted_by_a_stop_shows_as_failed() {
        let (deps, _inbox, _dir) = setup().await;
        let running = DreamStatus::Reviewing {
            started_at: crate::time::now(),
            cycle_id: "c1".into(),
            total_entries: 2,
            reviewed_entries: 0,
        };
        deps.storage.set_dream_status("plug", running).await.unwrap();

        DreamScheduler::new(deps.clone()).recover().await;

        let status = deps.storage.get_dream_status("plug").await.unwrap();
        assert!(matches!(status, Some(DreamStatus::Idle)));
        let journal = deps.storage.list_dream_entries("plug".into(), None, None).await.unwrap();
        assert!(journal[0].failed);
    }
}
