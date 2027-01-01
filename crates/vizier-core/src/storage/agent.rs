use anyhow::Result;

use crate::schema::{
    AgentConfig, CoreRevision, PaginatedCoreRevisions, RevisionDiff, RevisionOrigin,
    RollbackResponse,
};

/// Someone whose agents are looked up: `all` when their role lets them see every agent.
#[derive(Debug, Clone)]
pub struct AgentViewer {
    pub user_id: String,
    pub all: bool,
}

#[async_trait::async_trait]
pub trait AgentStorage {
    async fn list_agents(&self) -> Result<Vec<(String, AgentConfig)>>;
    /// The agents `user_id` owns or has been shared, or every agent with `all`. A narrowing
    /// only: what the person may do on each is still asked of `access`.
    async fn agents_visible_to(&self, user_id: &str, all: bool) -> Result<Vec<(String, AgentConfig)>> {
        let mut agents = self.list_agents().await?;
        if !all {
            agents.retain(|(_, config)| {
                config.owner_id.as_deref() == Some(user_id)
                    || config.shared_to.iter().any(|share| share.user_id == user_id)
            });
        }
        Ok(agents)
    }
    /// The id and name of every agent both people may use, without reading the agents' settings.
    /// It answers as `access::can_view_agent` would for each of the two.
    async fn agents_in_common(&self, a: &AgentViewer, b: &AgentViewer) -> Result<Vec<(String, String)>>;
    async fn get_agent(&self, agent_id: &str) -> Result<Option<AgentConfig>>;
    async fn create_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()>;
    async fn update_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()>;
    async fn delete_agent(&self, agent_id: &str) -> Result<()>;

    /// What a failed import staged for an agent that was never created: every row
    /// `delete_agent` removes, with no config row required.
    async fn purge_agent(&self, agent_id: &str) -> Result<()>;

    /// **Deprecated**. An agent's identity is the
    /// memory document `core/soul`; read that instead. This answers from the legacy
    /// `agent_core` source and exists only so the spawn-time seed can find pre-change content
    /// and so the removal tracked in issue #82 has something to check.
    async fn get_agent_core(&self, agent_id: &str) -> Result<Option<String>> {
        Ok(self.get_agent(agent_id).await?.and_then(|c| c.core))
    }

    /// **Deprecated**. Writes the legacy `agent_core` row,
    /// which nothing reads except the spawn-time seed. Writing identity goes through
    /// `write_memory` at `core/soul`.
    ///
    /// `origin` describes who/what is saving; the sqlite backend records a `core_revision`
    /// entry for every save. The config-backed default
    /// keeps no history.
    async fn set_agent_core(
        &self,
        agent_id: &str,
        core: &str,
        _origin: &RevisionOrigin,
    ) -> Result<()> {
        let mut config = self
            .get_agent(agent_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Agent '{}' not found", agent_id))?;
        config.core = Some(core.to_string());
        self.update_agent(agent_id, &config).await
    }

    // ---- CORE version history ----
    // Only the sqlite backend keeps history; the defaults exist so the trait stays
    // implementable by a backend that doesn't (the legacy fs read-source, for one).

    /// Newest-first. Lazily seeds the baseline revision when a CORE exists but has no history.
    async fn list_core_revisions(
        &self,
        _agent_id: &str,
        _offset: usize,
        _limit: usize,
    ) -> Result<PaginatedCoreRevisions> {
        Err(anyhow::anyhow!("CORE version history is not supported by this storage backend"))
    }

    async fn get_core_revision(&self, _agent_id: &str, _seq: i64) -> Result<Option<CoreRevision>> {
        Err(anyhow::anyhow!("CORE version history is not supported by this storage backend"))
    }

    /// Changes introduced by `to` relative to `from` (`None` ⇒ `to - 1`). Errors on an unknown seq.
    async fn diff_core_revisions(
        &self,
        _agent_id: &str,
        _from: Option<i64>,
        _to: i64,
    ) -> Result<RevisionDiff> {
        Err(anyhow::anyhow!("CORE version history is not supported by this storage backend"))
    }

    /// Re-saves revision `seq` as a new revision with `trigger = rollback`; never rewrites history.
    async fn rollback_core(
        &self,
        _agent_id: &str,
        _seq: i64,
        _origin: &RevisionOrigin,
    ) -> Result<RollbackResponse> {
        Err(anyhow::anyhow!("CORE version history is not supported by this storage backend"))
    }
}
