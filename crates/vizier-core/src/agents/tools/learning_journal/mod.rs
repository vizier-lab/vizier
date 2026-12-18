use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    error::VizierError,
    schema::{AgentId, learning::LearningEntry},
    storage::{VizierStorage, learning::LearningStorage},
    time::Timestamp,
};

fn unreadable(e: anyhow::Error) -> VizierError {
    VizierError(format!("could not read the journal: {e}"))
}

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 50;

pub struct ReadLearningJournal {
    pub agent_id: AgentId,
    pub storage: Arc<VizierStorage>,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct ReadLearningJournalArgs {
    #[schemars(description = "How many entries to return, 1 to 50 (default 20)")]
    pub limit: Option<usize>,

    #[schemars(description = "Only entries no dream has reviewed yet (default false)")]
    pub unreviewed_only: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct JournalEntry {
    pub id: String,
    pub at: Timestamp,
    /// The chat it was learned from.
    pub chat: String,
    pub learned: Vec<String>,
    /// Seen, but not acted on.
    pub noticed: Vec<String>,
    pub reviewed: bool,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct ReadLearningJournalOutput {
    /// Newest first.
    pub entries: Vec<JournalEntry>,
}

#[async_trait::async_trait]
impl VizierTool for ReadLearningJournal {
    type Input = ReadLearningJournalArgs;
    type Output = ReadLearningJournalOutput;

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Memory)
    }

    /// Only a dream's scripts are offered the journal.
    fn available(&self, ctx: &ToolContext) -> bool {
        ctx.in_dream()
    }

    fn name() -> String {
        "read_learning_journal".into()
    }

    fn description(&self) -> String {
        "Read your learning journal: what you saved or noticed after chats, newest first."
            .to_string()
    }

    async fn call(&self, args: Self::Input, _ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let limit = args.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let entries: Vec<LearningEntry> = if args.unreviewed_only.unwrap_or(false) {
            let mut waiting = self
                .storage
                .learning_unreviewed(&self.agent_id, crate::time::now())
                .await
                .map_err(unreadable)?;
            waiting.reverse();
            waiting.truncate(limit);
            waiting
        } else {
            self.storage
                .learning_entries(&self.agent_id, None, limit)
                .await
                .map_err(unreadable)?
        };

        Ok(ReadLearningJournalOutput {
            entries: entries
                .into_iter()
                .map(|entry| JournalEntry {
                    chat: entry.session.to_slug(),
                    reviewed: entry.reviewed_at.is_some(),
                    id: entry.id,
                    at: entry.created_at,
                    learned: entry.learned,
                    noticed: entry.noticed,
                })
                .collect(),
        })
    }
}
