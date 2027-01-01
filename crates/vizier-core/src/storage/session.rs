use crate::time::Timestamp;
use anyhow::Result;

use crate::{
    schema::{AgentId, TopicId, VizierChannelId, VizierSessionDetail},
    storage::VizierStorage,
};

/// One conversation a person could open (spec 024, conversation picker). A Discord or Telegram
/// channel is one conversation; a WebUI or app channel holds several, one per topic the person
/// made, and each topic is its own row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationRow {
    /// The channel slug: `discord__123`, `telegram__-9`, `http__ana__vizier-webui`.
    pub channel: String,
    pub topics: u64,
    pub last_activity: Timestamp,
    /// The topic with the newest message ("" for a channel without topics).
    pub latest_topic: String,
    /// Where the latest topic falls among the topics, oldest first, from 1.
    pub latest_ordinal: u64,
    /// The latest topic's title, when it has one.
    pub title: Option<String>,
}

/// One conversation of an agent that has messages, and its title.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatTitle {
    pub agent_id: String,
    /// The channel's slug.
    pub channel: String,
    /// Empty for a channel without topics.
    pub topic: String,
    pub title: Option<String>,
    pub last_activity: Timestamp,
}

impl ConversationRow {
    /// Orders rows that moved at the same instant, and names a row in a cursor: a WebUI
    /// conversation is a topic, anywhere else it is the channel.
    pub fn key(&self) -> String {
        conversation_key(&self.channel, &self.latest_topic)
    }
}

/// Whether a conversation on this channel is one topic of it (the WebUI's and apps'), rather
/// than the whole channel.
pub fn is_per_topic(channel: &str) -> bool {
    ["http__", "app__"].iter().any(|prefix| channel.starts_with(prefix))
}

/// What names one conversation: `channel#topic` where each topic is its own conversation, the
/// channel anywhere else.
pub fn conversation_key(channel: &str, topic: &str) -> String {
    if is_per_topic(channel) { format!("{channel}#{topic}") } else { channel.to_string() }
}

#[async_trait::async_trait]
pub trait SessionStorage {
    /// Every conversation of these agents that has messages, on channels people talk on.
    async fn chat_titles(&self, _agent_ids: &[String]) -> Result<Vec<ChatTitle>> {
        Ok(Vec::new())
    }

    /// The agents this person has talked to in the WebUI, the one with the newest message first.
    async fn agents_by_last_message(&self, username: &str) -> Result<Vec<String>> {
        let _ = username;
        Ok(vec![])
    }

    /// The agent's conversations on channels people talk on, newest first, each once. With `q`,
    /// only those whose title contains it (any topic's) or that have it in what was said, not in
    /// tool output, case-insensitively.
    async fn conversation_rows(&self, agent_id: &str, q: Option<&str>) -> Result<Vec<ConversationRow>> {
        let _ = (agent_id, q);
        Ok(vec![])
    }

    async fn save_session_detail(&self, session: VizierSessionDetail) -> Result<()>;
    async fn update_session_detail(&self, session: VizierSessionDetail) -> Result<()>;
    async fn update_thinking_state(
        &self,
        agent_id: AgentId,
        chanel: VizierChannelId,
        topic: Option<TopicId>,
        is_thinking: bool,
    ) -> Result<()>;
    /// Recovery of one agent: no turn of it is running yet, so every one of its sessions still
    /// marked thinking is a leftover, except those in `keep`, whose turn is about to resume.
    async fn reset_thinking_except(
        &self,
        agent_id: &str,
        keep: &[crate::schema::VizierSession],
    ) -> Result<usize> {
        let _ = (agent_id, keep);
        Ok(0)
    }
    /// The agents with a turn running now (a session marked thinking).
    async fn thinking_agents(&self) -> Result<std::collections::HashSet<String>> {
        Ok(Default::default())
    }

    async fn get_session_detail_by_topic(
        &self,
        agent_id: AgentId,
        chanel: VizierChannelId,
        topic: Option<TopicId>,
    ) -> Result<Option<VizierSessionDetail>>;

    async fn get_session_list(
        &self,
        agent_id: AgentId,
        chanel: Option<VizierChannelId>,
    ) -> Result<Vec<VizierSessionDetail>>;

    async fn delete_session(
        &self,
        agent_id: AgentId,
        chanel: VizierChannelId,
        topic: TopicId,
    ) -> Result<()>;

    /// Finds all session details by agent id and topic id regardless of channel.
    async fn find_sessions_by_topic(
        &self,
        agent_id: &str,
        topic: &str,
    ) -> Result<Vec<VizierSessionDetail>> {
        let list = self.get_session_list(agent_id.to_string(), None).await?;
        Ok(list.into_iter().filter(|s| s.topic.as_deref() == Some(topic)).collect())
    }
}

#[async_trait::async_trait]
impl SessionStorage for VizierStorage {
    async fn chat_titles(&self, agent_ids: &[String]) -> Result<Vec<ChatTitle>> {
        self.0.chat_titles(agent_ids).await
    }

    async fn conversation_rows(&self, agent_id: &str, q: Option<&str>) -> Result<Vec<ConversationRow>> {
        self.0.conversation_rows(agent_id, q).await
    }

    async fn agents_by_last_message(&self, username: &str) -> Result<Vec<String>> {
        self.0.agents_by_last_message(username).await
    }

    async fn thinking_agents(&self) -> Result<std::collections::HashSet<String>> {
        self.0.thinking_agents().await
    }

    async fn reset_thinking_except(
        &self,
        agent_id: &str,
        keep: &[crate::schema::VizierSession],
    ) -> Result<usize> {
        self.0.reset_thinking_except(agent_id, keep).await
    }

    async fn save_session_detail(&self, session: VizierSessionDetail) -> Result<()> {
        self.0.save_session_detail(session).await
    }

    async fn update_session_detail(&self, session: VizierSessionDetail) -> Result<()> {
        self.0.update_session_detail(session).await
    }

    async fn update_thinking_state(
        &self,
        agent_id: AgentId,
        chanel: VizierChannelId,
        topic: Option<TopicId>,
        is_thinking: bool,
    ) -> Result<()> {
        self.0
            .update_thinking_state(agent_id, chanel, topic, is_thinking)
            .await
    }

    async fn get_session_detail_by_topic(
        &self,
        agent_id: AgentId,
        chanel: VizierChannelId,
        topic: Option<TopicId>,
    ) -> Result<Option<VizierSessionDetail>> {
        self.0
            .get_session_detail_by_topic(agent_id, chanel, topic)
            .await
    }

    async fn get_session_list(
        &self,
        agent_id: AgentId,
        chanel: Option<VizierChannelId>,
    ) -> Result<Vec<VizierSessionDetail>> {
        self.0.get_session_list(agent_id, chanel).await
    }

    async fn delete_session(
        &self,
        agent_id: AgentId,
        chanel: VizierChannelId,
        topic: TopicId,
    ) -> Result<()> {
        self.0.delete_session(agent_id, chanel, topic).await
    }

    async fn find_sessions_by_topic(
        &self,
        agent_id: &str,
        topic: &str,
    ) -> Result<Vec<VizierSessionDetail>> {
        self.0.find_sessions_by_topic(agent_id, topic).await
    }
}
