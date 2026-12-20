use async_trait::async_trait;

use super::super::source::{Document, DocumentSource, SearchContext};
use super::super::{SearchKind, SearchTarget};
use super::conversations;
use crate::service::ServiceError;

/// Conversations by their title.
pub(crate) struct Chats;

#[async_trait]
impl DocumentSource for Chats {
    fn kind(&self) -> SearchKind {
        SearchKind::Chats
    }

    async fn documents(&self, ctx: &SearchContext<'_>) -> Result<Vec<Document>, ServiceError> {
        Ok(conversations::visible(ctx)
            .await?
            .into_iter()
            .map(|((agent_id, channel, topic), conversation)| Document {
                id: format!("{agent_id}/{channel}/{topic}"),
                target: SearchTarget::new(
                    "chat",
                    [("agent", &agent_id), ("channel", &channel), ("topic", &topic)],
                ),
                agent_id,
                title: conversation.title,
                body: String::new(),
                extra: String::new(),
                at: Some(conversation.last_activity),
                facts: None,
            })
            .collect())
    }
}
