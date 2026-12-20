//! Each person's pinned conversations: the ones they keep at the top of an agent's session list.
//! A pin is one person's, so a shared agent's other people never see it.

use anyhow::Result;

#[async_trait::async_trait]
pub trait ConversationPinStorage {
    /// The channels the person pinned on this agent, in no particular order.
    async fn pinned_channels(&self, user_id: &str, agent_id: &str) -> Result<Vec<String>>;

    /// Pin or unpin one conversation. Pinning what is pinned, or unpinning what isn't, changes
    /// nothing.
    async fn set_conversation_pin(&self, user_id: &str, agent_id: &str, channel: &str, pinned: bool) -> Result<()>;
}
