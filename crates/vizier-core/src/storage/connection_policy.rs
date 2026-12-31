//! What an administrator decided about connections for agents, and which agents opted out of one
//! that is on by default. How it is applied is [`crate::integrations::policy`].

use std::collections::BTreeSet;

use anyhow::Result;

use crate::{
    schema::{
        AgentId, EventDraft, InstallEventDraft,
        policy::{ConnectionPolicy, PolicySubject},
    },
    storage::VizierStorage,
};

#[async_trait::async_trait]
pub trait ConnectionPolicyStorage {
    async fn list_policies(&self) -> Result<Vec<ConnectionPolicy>>;

    /// Put `policy` in place of the one its subject had; one that decides nothing is removed.
    /// `name` is what the record calls the subject. Refuses to require what is turned off, and a
    /// server whose name an agent it covers uses for one of its own.
    async fn set_policy(&self, policy: &ConnectionPolicy, name: &str, event: &InstallEventDraft) -> Result<()>;

    /// What `agent_id` turned off although it is on by default.
    async fn opt_outs(&self, agent_id: &str) -> Result<BTreeSet<PolicySubject>>;

    /// The same for every agent.
    async fn list_opt_outs(&self) -> Result<BTreeSet<(PolicySubject, AgentId)>>;

    /// Turn something that is on by default off for one agent, or on again, recording `event` on
    /// it. Returns whether anything changed; if not, nothing is recorded.
    async fn set_opt_out(
        &self,
        subject: &PolicySubject,
        name: &str,
        agent_id: &str,
        out: bool,
        event: &EventDraft,
    ) -> Result<bool>;

    /// How many agents `policy` covers that have an MCP server of their own called `name`.
    async fn count_own_servers_named(&self, name: &str, agents: Option<&BTreeSet<AgentId>>) -> Result<usize>;
}

#[async_trait::async_trait]
impl ConnectionPolicyStorage for VizierStorage {
    async fn list_policies(&self) -> Result<Vec<ConnectionPolicy>> {
        self.0.list_policies().await
    }

    async fn set_policy(&self, policy: &ConnectionPolicy, name: &str, event: &InstallEventDraft) -> Result<()> {
        self.0.set_policy(policy, name, event).await
    }

    async fn opt_outs(&self, agent_id: &str) -> Result<BTreeSet<PolicySubject>> {
        self.0.opt_outs(agent_id).await
    }

    async fn list_opt_outs(&self) -> Result<BTreeSet<(PolicySubject, AgentId)>> {
        self.0.list_opt_outs().await
    }

    async fn set_opt_out(
        &self,
        subject: &PolicySubject,
        name: &str,
        agent_id: &str,
        out: bool,
        event: &EventDraft,
    ) -> Result<bool> {
        self.0.set_opt_out(subject, name, agent_id, out, event).await
    }

    async fn count_own_servers_named(&self, name: &str, agents: Option<&BTreeSet<AgentId>>) -> Result<usize> {
        self.0.count_own_servers_named(name, agents).await
    }
}
