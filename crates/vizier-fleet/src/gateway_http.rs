//! The `gateway-http` role (#169): REST, WebSocket, the WebUI, and authentication and
//! authorization through `core::service`.
//!
//! It scales out: any number of nodes may serve it, and none of them runs an agent. The node is
//! a `VizierRuntime` with this one role on the cluster's bus: turns and commands reach agents
//! through the seam over the bus, a turn's frames come back on `session.{id}.events` from
//! whichever worker runs it, and client tool calls for the sockets this node holds arrive on
//! `gateway.{node}.client`.

use std::sync::Arc;

use vizier_core::config::{HTTPChannelConfig, VizierConfig};
use vizier_core::error::VizierError;
use vizier_core::runtime::{RuntimeOptions, VizierRuntime};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_schema::{Bus, Capabilities};
use vizier_core::storage::{VizierStorage, blob::BlobStore};

/// One HTTP gateway node.
#[allow(dead_code, reason = "a skeleton until #169 wires it into `vizier run`")]
pub struct GatewayHttp {
    /// The bus: messaging, leases and shared state, never the backend behind them.
    bus: Bus,
    /// The engine's config, as this node was started with. A role is told; it never reads the
    /// environment or the home directory for one.
    config: Arc<VizierConfig>,
    /// The shared storage seams: every role talks to Postgres + S3 directly (#157).
    storage: VizierStorage,
    blobs: Arc<dyn BlobStore>,
}

impl GatewayHttp {
    /// Built from the seams only: the bus, the config and the two storage traits.
    pub fn new(bus: Bus, config: Arc<VizierConfig>, storage: VizierStorage, blobs: Arc<dyn BlobStore>) -> Self {
        Self { bus, config, storage, blobs }
    }
}

impl GatewayHttp {
    /// What this role needs from the bus; startup refuses a backend that lacks any of it
    /// (`Bus::require`).
    pub fn needs() -> Capabilities {
        Capabilities { messaging: true, leases: false, shared_state: false }
    }

    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    /// The runtime a gateway node runs: only this role, on `bus`, under `node_id`. A host may
    /// adjust it before [`Self::start_with`].
    pub fn runtime_options(bus: Bus, config: VizierConfig, node_id: impl Into<String>) -> RuntimeOptions {
        RuntimeOptions {
            config,
            roles: ServerRoleSet::only(ServerRole::GatewayHttp),
            bus: Some(bus),
            node_id: Some(node_id.into()),
            key_policy: vizier_core::runtime::KeyPolicy::External,
            ..Default::default()
        }
    }

    /// Start a gateway node. Serve it with `vizier_http::serve_with_shutdown(node.runtime(),
    /// node.http().clone(), …)`.
    pub async fn start(bus: Bus, config: VizierConfig, node_id: impl Into<String>) -> vizier_core::Result<GatewayNode> {
        Self::start_with(Self::runtime_options(bus, config, node_id)).await
    }

    /// [`Self::start`] with a node's options: the database it shares and where its key comes from.
    pub async fn start_node(
        bus: Bus,
        config: VizierConfig,
        node_id: impl Into<String>,
        options: &crate::NodeOptions,
    ) -> vizier_core::Result<GatewayNode> {
        let mut runtime = Self::runtime_options(bus, config, node_id);
        runtime.database = options.database.clone();
        runtime.key_policy = options.key_policy;
        Self::start_with(runtime).await
    }

    /// [`Self::start`] from options the host adjusted.
    pub async fn start_with(options: RuntimeOptions) -> vizier_core::Result<GatewayNode> {
        let http = options
            .config
            .channels
            .http
            .clone()
            .ok_or_else(|| VizierError("the gateway-http role needs channels.http in the config".into()))?;
        let runtime = VizierRuntime::start(options).await?;
        Ok(GatewayNode { runtime, http })
    }
}

/// A started gateway node: the runtime HTTP is served over, and how to serve it.
pub struct GatewayNode {
    runtime: VizierRuntime,
    http: HTTPChannelConfig,
}

impl GatewayNode {
    pub fn runtime(&self) -> &VizierRuntime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut VizierRuntime {
        &mut self.runtime
    }

    pub fn http(&self) -> &HTTPChannelConfig {
        &self.http
    }

    pub fn into_runtime(self) -> VizierRuntime {
        self.runtime
    }
}
