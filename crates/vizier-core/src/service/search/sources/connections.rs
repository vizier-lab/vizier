use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget, internal};
use crate::access::{AgentAction, allows};
use crate::integrations::effective;
use crate::service::ServiceError;

/// The channels, addons and MCP servers an agent uses now, by name and kind. Their settings
/// hold secrets and are never searched.
pub(crate) struct Connections;

#[async_trait]
impl DocumentSource for Connections {
    fn kind(&self) -> SearchKind {
        SearchKind::Connections
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !allows(ctx.who, config, AgentAction::Integrations) {
                continue;
            }
            let deps = ctx.s.deps();
            let in_use = effective::in_use(&deps.storage, &deps.integration_kinds, agent_id)
                .await
                .map_err(internal)?;
            out.extend(in_use.integrations.into_iter().map(|integration| {
                let family = integration.family.as_str();
                Document {
                    agent_id: agent_id.clone(),
                    target: SearchTarget::new(
                        "connections",
                        [("agent", agent_id.as_str()), ("family", family)],
                    ),
                    facts: Some(serde_json::json!({ "family": family })),
                    id: format!("{agent_id}/{}", integration.id),
                    title: integration.name,
                    body: String::new(),
                    extra: integration.kind,
                    at: None,
                }
            }));
        }
        Ok(out)
    }
}
