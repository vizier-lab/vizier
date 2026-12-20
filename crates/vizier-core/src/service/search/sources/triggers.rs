use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget, internal};
use crate::access::Caller;
use crate::service::ServiceError;
use crate::storage::trigger::TriggerStorage;
use crate::triggers::access;

/// Triggers by name and prompt. Their settings can hold secrets and are never searched.
pub(crate) struct Triggers;

#[async_trait]
impl DocumentSource for Triggers {
    fn kind(&self) -> SearchKind {
        SearchKind::Triggers
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !access::can_view(Caller::from(ctx.who), config) {
                continue;
            }
            let triggers =
                ctx.s.deps().storage.list_triggers(Some(agent_id)).await.map_err(internal)?;
            out.extend(triggers.into_iter().map(|trigger| {
                let waiting = trigger.awaiting_approval || trigger.needs_attention.is_some();
                Document {
                    agent_id: agent_id.clone(),
                    target: SearchTarget::new(
                        "triggers",
                        [("agent", agent_id.as_str()), ("trigger", &trigger.slug)],
                    ),
                    facts: waiting.then(|| serde_json::json!({ "needs_person": true })),
                    at: None,
                    id: trigger.id,
                    title: trigger.title,
                    body: trigger.instruction,
                    extra: trigger.slug,
                }
            }));
        }
        Ok(out)
    }
}
