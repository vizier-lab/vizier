use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget, internal};
use crate::access::{AgentAction, allows};
use crate::service::{ServiceError, tasks::next_run_of};
use crate::storage::task::TaskStorage;

/// Scheduled tasks by name and prompt.
pub(crate) struct Schedules;

#[async_trait]
impl DocumentSource for Schedules {
    fn kind(&self) -> SearchKind {
        SearchKind::Schedules
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        let now = crate::time::now();
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !allows(ctx.who, config, AgentAction::ReadTasks) {
                continue;
            }
            let tasks = ctx
                .s
                .deps()
                .storage
                .get_task_list(Some(agent_id.clone()), None)
                .await
                .map_err(internal)?;
            out.extend(tasks.into_iter().map(|task| Document {
                agent_id: agent_id.clone(),
                target: SearchTarget::new(
                    "schedules",
                    [("agent", agent_id.as_str()), ("task", &task.slug)],
                ),
                facts: next_run_of(&task, now).map(|at| serde_json::json!({ "next_run": at })),
                at: Some(task.timestamp),
                id: format!("{agent_id}/{}", task.slug),
                title: task.title,
                body: task.instruction,
                extra: task.slug,
            }));
        }
        Ok(out)
    }
}
