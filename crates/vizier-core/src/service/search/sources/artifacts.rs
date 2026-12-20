use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget, internal};
use crate::access::Caller;
use crate::artifacts::access;
use crate::schema::ArtifactFilters;
use crate::service::ServiceError;
use crate::storage::artifact::ArtifactStorage;

/// The newest artifacts of one agent that are looked through.
const SCAN: usize = 5_000;

/// Artifacts by name.
pub(crate) struct Artifacts;

#[async_trait]
impl DocumentSource for Artifacts {
    fn kind(&self) -> SearchKind {
        SearchKind::Artifacts
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !access::can_view(&Caller::from(ctx.who), config) {
                continue;
            }
            let filters =
                ArtifactFilters { agent_id: agent_id.clone(), limit: SCAN, ..Default::default() };
            let page = ctx.s.deps().storage.list_artifacts(&filters).await.map_err(internal)?;
            out.extend(page.items.into_iter().map(|artifact| Document {
                agent_id: agent_id.clone(),
                target: SearchTarget::new(
                    "artifacts",
                    [("agent", agent_id.as_str()), ("artifact", &artifact.name)],
                ),
                facts: Some(serde_json::json!({ "size": artifact.size })),
                id: artifact.id,
                title: artifact.name,
                body: String::new(),
                extra: String::new(),
                at: Some(artifact.updated_at),
            }));
        }
        Ok(out)
    }
}
