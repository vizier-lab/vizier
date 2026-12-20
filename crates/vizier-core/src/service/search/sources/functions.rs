use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget, internal};
use crate::access::{AgentAction, allows};
use crate::service::ServiceError;
use crate::storage::custom_tool::CustomToolStorage;

/// An agent's own functions by name and description, never their script.
pub(crate) struct Functions;

#[async_trait]
impl DocumentSource for Functions {
    fn kind(&self) -> SearchKind {
        SearchKind::Functions
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !allows(ctx.who, config, AgentAction::Functions) {
                continue;
            }
            let tools =
                ctx.s.deps().storage.list_custom_tools(agent_id, true).await.map_err(internal)?;
            out.extend(tools.into_iter().map(|tool| Document {
                agent_id: agent_id.clone(),
                target: SearchTarget::new(
                    "functions",
                    [("agent", agent_id.as_str()), ("function", &tool.name)],
                ),
                at: crate::time::from_millis_opt(tool.updated_at),
                id: tool.id,
                body: tool.current.definition.description,
                title: tool.name,
                extra: String::new(),
                facts: None,
            }));
        }
        Ok(out)
    }
}
