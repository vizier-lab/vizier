//! The `channels` role (#167): the Discord, Telegram and WhatsApp readers.
//!
//! One reader per integration (`lease.reader.{{integration}}`), held by a channels node, so a
//! bot's token is polled once however many nodes run. A node reads a bot only while it holds the
//! bot's lease; one that loses it stops the reader before another can start one.

use vizier_core::config::VizierConfig;
use vizier_core::runtime::VizierRuntime;
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_schema::{Bus, Capabilities};

use crate::node::Node;
use crate::options::NodeOptions;

/// One channels node.
pub struct Channels {
    node: Node,
}

impl Channels {
    /// Start a channels node on `bus` under `node_id`, with a production node's options.
    pub async fn start(bus: Bus, config: VizierConfig, node_id: impl Into<String>) -> vizier_core::Result<Self> {
        Self::start_with(bus, config, node_id, NodeOptions::default()).await
    }

    /// [`Self::start`] with the options a test or a host chooses.
    pub async fn start_with(
        bus: Bus,
        config: VizierConfig,
        node_id: impl Into<String>,
        options: NodeOptions,
    ) -> vizier_core::Result<Self> {
        let node = Node::start(bus, config, node_id, ServerRoleSet::only(ServerRole::Channels), options).await?;
        Ok(Self { node })
    }

    /// What this role needs from the bus; startup refuses a backend that lacks any of it
    /// (`Bus::require`). Shared state carries each reader's health to the gateways.
    pub fn needs() -> Capabilities {
        Capabilities { messaging: true, leases: true, shared_state: true }
    }

    pub fn bus(&self) -> &Bus {
        self.node.bus()
    }

    pub fn node_id(&self) -> &str {
        self.node.node_id()
    }

    /// The engine this node runs.
    pub fn runtime(&self) -> &VizierRuntime {
        self.node.runtime()
    }

    /// The integrations whose reader lease this node holds now, sorted.
    pub fn reading(&self) -> Vec<String> {
        self.node.reading()
    }

    /// Stop every reader and let their leases go, so another channels node takes the bots at
    /// once, then stop the engine.
    pub async fn shutdown(self) -> vizier_core::Result<()> {
        self.node.shutdown().await
    }
}
