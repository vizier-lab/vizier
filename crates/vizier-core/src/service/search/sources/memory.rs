use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget, internal};
use crate::access::{AgentAction, allows};
use crate::service::ServiceError;
use crate::storage::memory::MemoryStorage;

/// Memory documents, by title, text and tags.
pub(crate) struct Memory;

#[async_trait]
impl DocumentSource for Memory {
    fn kind(&self) -> SearchKind {
        SearchKind::Memory
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        let mut out = Vec::new();
        for (agent_id, config) in &ctx.agents {
            if !allows(ctx.who, config, AgentAction::ReadMemory) {
                continue;
            }
            let documents =
                ctx.s.deps().storage.memory_documents(agent_id).await.map_err(internal)?;
            out.extend(documents.into_iter().map(|doc| Document {
                agent_id: agent_id.clone(),
                id: format!("{}/{}", doc.bundle, doc.path),
                target: SearchTarget::new(
                    "memory",
                    [("agent", agent_id.as_str()), ("bundle", &doc.bundle), ("path", &doc.path)],
                ),
                title: if doc.title.is_empty() { doc.path } else { doc.title },
                body: doc.content,
                extra: doc.tags.join(" "),
                at: Some(doc.updated_at),
                facts: None,
            }));
        }
        Ok(out)
    }
}
