//! What a role node is started with beyond the bus, the config and its node id.

use std::time::Duration;

use vizier_core::runtime::KeyPolicy;
use vizier_core::storage::sql::SqlStore;

use crate::nodes::{HEARTBEAT_EVERY, NODE_TTL};

/// The defaults are a production node's; tests shorten the timings.
#[derive(Clone)]
pub struct NodeOptions {
    /// A database already open, shared with the other nodes in this process. `None` opens the
    /// configured one, as every real node does; a test cluster shares one SQLite file this way.
    pub database: Option<SqlStore>,
    /// Where the encryption key comes from. Nodes share a database but not a disk, so a real node
    /// takes only the operator's key; a test cluster in one process may hand out a key file.
    pub key_policy: KeyPolicy,
    /// Integration kinds the host adds to the built-in ones, as `RuntimeOptions::addons`.
    pub kinds: Vec<std::sync::Arc<dyn vizier_core::integrations::kind::IntegrationKind>>,
    /// The latest storage migration, as the startup validation found it, for the heartbeat.
    pub schema: String,
    /// The build capabilities, for the heartbeat.
    pub capabilities: Vec<String>,
    /// How often this node rewrites its heartbeat.
    pub heartbeat_every: Duration,
    /// How long the heartbeat outlives its last write: the time it takes the cluster to notice
    /// that this node died.
    pub node_ttl: Duration,
    /// How long a new control node listens to heartbeats before it places anything, so the
    /// workers already running are known first: the registry has no snapshot to start from.
    pub settle: Duration,
    /// How often the leader looks over placement when nothing has happened. A rebalance moves
    /// at most one agent per look.
    pub placement_every: Duration,
    /// How long a planned move waits for running turns; `None` reads `fleet.drain_deadline`.
    pub drain_deadline: Option<Duration>,
}

impl Default for NodeOptions {
    fn default() -> Self {
        Self {
            database: None,
            key_policy: KeyPolicy::External,
            kinds: Vec::new(),
            schema: String::new(),
            capabilities: vec![],
            heartbeat_every: HEARTBEAT_EVERY,
            node_ttl: NODE_TTL,
            settle: HEARTBEAT_EVERY + Duration::from_secs(1),
            placement_every: Duration::from_secs(2),
            drain_deadline: None,
        }
    }
}

impl std::fmt::Debug for NodeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeOptions")
            .field("database", &self.database.as_ref().map_or("configured", |_| "from the host"))
            .field("key_policy", &self.key_policy)
            .field("kinds", &self.kinds.iter().map(|kind| kind.id()).collect::<Vec<_>>())
            .field("schema", &self.schema)
            .field("capabilities", &self.capabilities)
            .field("heartbeat_every", &self.heartbeat_every)
            .field("node_ttl", &self.node_ttl)
            .field("settle", &self.settle)
            .field("placement_every", &self.placement_every)
            .field("drain_deadline", &self.drain_deadline)
            .finish()
    }
}
