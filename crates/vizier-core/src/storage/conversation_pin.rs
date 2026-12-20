//! Each person's pinned conversations: the ones they keep at the top of an agent's session list.
//! A pin is one person's, so a shared agent's other people never see it.

use anyhow::Result;

#[async_trait::async_trait]
pub trait ConversationPinStorage {
    /// The conversations the person pinned on this agent, by their key (a channel, or for a
    /// WebUI or app conversation `channel#topic`), in no particular order.
    async fn pinned_conversations(&self, user_id: &str, agent_id: &str) -> Result<Vec<String>>;

    /// Pin or unpin one conversation, by its key. Pinning what is pinned, or unpinning what
    /// isn't, changes nothing.
    async fn set_conversation_pin(&self, user_id: &str, agent_id: &str, conversation: &str, pinned: bool) -> Result<()>;
}
