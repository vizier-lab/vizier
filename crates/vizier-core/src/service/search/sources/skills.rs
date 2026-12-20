use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget};
use crate::access::{AgentAction, allows};
use crate::service::{ServiceError, skills};

/// Skills by name, description and keywords.
pub(crate) struct Skills;

#[async_trait]
impl DocumentSource for Skills {
    fn kind(&self) -> SearchKind {
        SearchKind::Skills
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        // Across many agents the global skills would repeat for each, so they are only
        // listed when one agent is searched.
        let global = ctx.agents.len() == 1;
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !allows(ctx.who, config, AgentAction::ReadMemory) {
                continue;
            }
            let found = skills::list_agent(ctx.s, ctx.who, agent_id, global).await?;
            out.extend(found.into_iter().map(|skill| Document {
                agent_id: agent_id.clone(),
                id: format!("{agent_id}/{}/{}", skill.scope, skill.name),
                target: SearchTarget::new(
                    "skills",
                    [("agent", agent_id.as_str()), ("skill", &skill.name), ("scope", skill.scope)],
                ),
                title: skill.name,
                body: skill.description,
                extra: skill.keywords.join(" "),
                at: skill.updated,
                facts: None,
            }));
        }
        Ok(out)
    }
}
