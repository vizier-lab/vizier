//! What `vizier agent ps` and the health endpoint show of a cluster: its nodes, who leads, who
//! reads each bot and where each agent runs. Everything is read from shared state, so any node
//! can answer, and nothing in it is secret.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use vizier_core::storage::VizierStorage;
use vizier_core::storage::agent::AgentStorage;
use vizier_schema::{BusError, SharedState, StateEvent};

use crate::nodes::{NodeRecord, NodeRegistry};
use crate::placement;

/// The control leader writes itself here each time it wins the lease, so the leader can be
/// named without asking the lease backend who holds it.
pub const LEADER_KEY: &str = "cluster.leader";

/// Where channels nodes publish their readers (`reader.{integration}`), each naming its node.
const READER_PREFIX: &str = "reader.";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClusterView {
    pub nodes: Vec<NodeLine>,
    /// The node that leads control, if one has.
    pub leader: Option<String>,
    /// Which node reads each bot, by integration id.
    pub readers: Vec<ReaderLine>,
    pub agents: Vec<AgentLine>,
    /// The bus as the node answering sees it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<BusLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BusLine {
    /// `nats`, `vizier`, or `vizier (local)` on the node that serves it.
    pub kind: String,
    /// `connecting`, `connected` or `disconnected`.
    pub state: String,
    /// When the state last changed, in local time; `None` on the node that serves the bus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeLine {
    pub node_id: String,
    pub roles: Vec<String>,
    pub version: String,
    pub running_turns: u32,
    pub held_agents: u32,
    /// Shutting down and letting its agents finish.
    #[serde(default)]
    pub draining: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReaderLine {
    pub integration: String,
    pub node: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentLine {
    pub agent_id: String,
    /// The worker it is placed on.
    pub node: Option<String>,
    /// Why it has no worker, when it has none.
    pub unplaceable: Option<String>,
    /// The drain under way, when its old worker is letting the running turn finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draining: Option<DrainLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DrainLine {
    pub from: String,
    pub to: Option<String>,
    /// When the running turns are cut, in the stored text form.
    pub deadline_at: String,
}

#[derive(Deserialize)]
struct LeaderRecord {
    node: String,
}

#[derive(Deserialize)]
struct PublishedReader {
    node: String,
}

/// Keeps what it needs to answer with a cluster view at any moment: the live nodes and the
/// published readers, both learned by watching, since shared state cannot be listed.
pub struct ClusterWatch {
    state: Arc<dyn SharedState>,
    storage: Arc<VizierStorage>,
    nodes: NodeRegistry,
    readers: Arc<Mutex<BTreeMap<String, String>>>,
    _readers_task: tokio::task::JoinHandle<()>,
    bus: Option<(String, vizier_schema::Bus)>,
}

impl ClusterWatch {
    pub async fn start(state: Arc<dyn SharedState>, storage: Arc<VizierStorage>) -> Result<Self, BusError> {
        let nodes = NodeRegistry::start(state.clone()).await?;
        let readers = Arc::new(Mutex::new(BTreeMap::new()));
        let mut watch = state.watch(READER_PREFIX).await?;
        let seen = readers.clone();
        let task = tokio::spawn(async move {
            while let Some(event) = watch.recv().await {
                let mut seen = seen.lock().unwrap_or_else(|p| p.into_inner());
                match event {
                    StateEvent::Put { key, value } => {
                        if let (Some(id), Ok(reader)) =
                            (key.strip_prefix(READER_PREFIX), serde_json::from_slice::<PublishedReader>(&value.value))
                        {
                            seen.insert(id.to_string(), reader.node);
                        }
                    }
                    StateEvent::Delete { key } => {
                        if let Some(id) = key.strip_prefix(READER_PREFIX) {
                            seen.remove(id);
                        }
                    }
                }
            }
        });
        Ok(Self { state, storage, nodes, readers, _readers_task: task, bus: None })
    }

    /// Report `bus`'s connection under `kind` in every view.
    pub fn with_bus(mut self, kind: impl Into<String>, bus: vizier_schema::Bus) -> Self {
        self.bus = Some((kind.into(), bus));
        self
    }

    pub async fn view(&self) -> ClusterView {
        let mut nodes: Vec<NodeLine> = self
            .nodes
            .live()
            .into_iter()
            .map(|record: NodeRecord| NodeLine {
                node_id: record.node_id,
                roles: record.roles,
                version: record.version,
                running_turns: record.load.running_turns,
                held_agents: record.load.held_agents,
                draining: record.draining,
            })
            .collect();
        nodes.sort_by(|a, b| a.node_id.cmp(&b.node_id));
        let leader = match self.state.get(LEADER_KEY).await {
            Ok(Some(entry)) => serde_json::from_slice::<LeaderRecord>(&entry.value).ok().map(|r| r.node),
            _ => None,
        };
        let readers = {
            let readers = self.readers.lock().unwrap_or_else(|p| p.into_inner());
            readers
                .iter()
                .map(|(integration, node)| ReaderLine { integration: integration.clone(), node: node.clone() })
                .collect()
        };
        let mut agents = Vec::new();
        for (agent_id, _) in self.storage.list_agents().await.unwrap_or_default() {
            let record = placement::read(self.state.as_ref(), &agent_id).await.ok().flatten();
            let draining = crate::drain::read(self.state.as_ref(), &agent_id)
                .await
                .ok()
                .flatten()
                .map(|d| DrainLine { from: d.from, to: d.to, deadline_at: d.deadline_at });
            agents.push(AgentLine {
                node: record.as_ref().and_then(|r| r.node.clone()),
                unplaceable: record.and_then(|r| r.unplaceable),
                draining,
                agent_id,
            });
        }
        agents.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
        let bus = self.bus.as_ref().map(|(kind, bus)| {
            let connection = bus.connection_state();
            let since = connection.since.map(|at| vizier_core::time::Timestamp::from(at).to_rfc3339());
            BusLine { kind: kind.clone(), state: connection.state.to_string(), since }
        });
        ClusterView { nodes, leader, readers, agents, bus }
    }
}
