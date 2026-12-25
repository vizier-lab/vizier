//! What the whole install allows: kinds turned off, global MCP servers, the agents connected to
//! them, and the record of who changed what. An agent's own integrations are in
//! [`super::integration`].

use anyhow::Result;

use crate::{
    schema::{AgentId, EventDraft, GlobalServer, InstallEvent, InstallEventDraft, KindOff},
    storage::VizierStorage,
};

#[async_trait::async_trait]
pub trait InstallIntegrationStorage {
    /// Grows with every change to a switch, a global server or a global secret; 0 before the first one. Tools
    /// built at an older revision may hold something that has since been turned off.
    async fn install_revision(&self) -> Result<i64>;

    async fn list_kinds_off(&self) -> Result<Vec<KindOff>>;

    /// Turn a kind on or off for the install. `name` is what the record calls it. Returns
    /// whether anything changed; an unchanged switch records nothing.
    async fn set_kind_on(&self, kind: &str, name: &str, on: bool, by: &str) -> Result<bool>;

    /// Every global server by name, with the agents connected to it.
    async fn list_global_servers(&self) -> Result<Vec<GlobalServer>>;

    async fn get_global_server(&self, id: &str) -> Result<Option<GlobalServer>>;

    /// Upsert with its `events` in one transaction. Refuses a name another global server has, or
    /// that a connected agent uses for a server of its own. Returns the connected agents.
    /// `server.agents` is ignored.
    async fn save_global_server(&self, server: &GlobalServer, events: &[InstallEventDraft]) -> Result<Vec<AgentId>>;

    /// Delete it with its connections, recording `disconnected` for each agent. Returns them.
    async fn delete_global_server(&self, id: &str, by: &str) -> Result<Vec<AgentId>>;

    /// The global servers `agent_id` is connected to, on or off.
    async fn connected_servers(&self, agent_id: &str) -> Result<Vec<GlobalServer>>;

    /// Connect or disconnect an agent, recording `draft` on it. Connecting refuses a name the
    /// agent already has. Returns whether anything changed; if not, nothing is recorded.
    async fn set_connection(&self, server_id: &str, agent_id: &str, on: bool, draft: &EventDraft) -> Result<bool>;

    /// The changes to kinds and servers, newest first; `before` is the last `seq` of the previous
    /// page. Global secrets have a list of their own ([`super::global_secret`]).
    async fn list_install_events(&self, before: Option<i64>, limit: usize) -> Result<Vec<InstallEvent>>;
}

#[async_trait::async_trait]
impl InstallIntegrationStorage for VizierStorage {
    async fn install_revision(&self) -> Result<i64> {
        self.0.install_revision().await
    }

    async fn list_kinds_off(&self) -> Result<Vec<KindOff>> {
        self.0.list_kinds_off().await
    }

    async fn set_kind_on(&self, kind: &str, name: &str, on: bool, by: &str) -> Result<bool> {
        self.0.set_kind_on(kind, name, on, by).await
    }

    async fn list_global_servers(&self) -> Result<Vec<GlobalServer>> {
        self.0.list_global_servers().await
    }

    async fn get_global_server(&self, id: &str) -> Result<Option<GlobalServer>> {
        self.0.get_global_server(id).await
    }

    async fn save_global_server(&self, server: &GlobalServer, events: &[InstallEventDraft]) -> Result<Vec<AgentId>> {
        self.0.save_global_server(server, events).await
    }

    async fn delete_global_server(&self, id: &str, by: &str) -> Result<Vec<AgentId>> {
        self.0.delete_global_server(id, by).await
    }

    async fn connected_servers(&self, agent_id: &str) -> Result<Vec<GlobalServer>> {
        self.0.connected_servers(agent_id).await
    }

    async fn set_connection(&self, server_id: &str, agent_id: &str, on: bool, draft: &EventDraft) -> Result<bool> {
        self.0.set_connection(server_id, agent_id, on, draft).await
    }

    async fn list_install_events(&self, before: Option<i64>, limit: usize) -> Result<Vec<InstallEvent>> {
        self.0.list_install_events(before, limit).await
    }
}
