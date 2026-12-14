//! The `gateway-grpc` role (#170): the same operations as the HTTP gateway, over gRPC, for
//! other software.
//!
//! It scales out like the HTTP gateway: a `VizierRuntime` with this one role on the cluster's
//! bus, reaching agents through the seam. The binary serves it with `vizier_grpc`; this crate
//! never depends on tonic.

use vizier_core::config::VizierConfig;
use vizier_core::config::fleet::FleetGrpcConfig;
use vizier_core::runtime::{RuntimeOptions, VizierRuntime};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_schema::{Bus, Capabilities};

/// The gRPC gateway role.
pub struct GatewayGrpc;

impl GatewayGrpc {
    /// What this role needs from the bus; startup refuses a backend that lacks any of it
    /// (`Bus::require`).
    pub fn needs() -> Capabilities {
        Capabilities { messaging: true, leases: false, shared_state: false }
    }

    /// The runtime a gRPC gateway node runs: only this role, on `bus`, under `node_id`.
    pub fn runtime_options(bus: Bus, config: VizierConfig, node_id: impl Into<String>) -> RuntimeOptions {
        RuntimeOptions {
            config,
            roles: ServerRoleSet::only(ServerRole::GatewayGrpc),
            bus: Some(bus),
            node_id: Some(node_id.into()),
            key_policy: vizier_core::runtime::KeyPolicy::External,
            ..Default::default()
        }
    }

    /// Start a gRPC gateway node with a node's options: the database it shares and where its
    /// key comes from. Serve it with `vizier_grpc::serve_with_shutdown(node.runtime(),
    /// node.grpc().clone(), …)`.
    pub async fn start_node(
        bus: Bus,
        config: VizierConfig,
        node_id: impl Into<String>,
        options: &crate::NodeOptions,
    ) -> vizier_core::Result<GatewayGrpcNode> {
        let grpc = config.fleet.as_ref().map(|fleet| fleet.grpc.clone()).unwrap_or_default();
        let mut runtime = Self::runtime_options(bus, config, node_id);
        runtime.database = options.database.clone();
        runtime.key_policy = options.key_policy;
        let runtime = VizierRuntime::start(runtime).await?;
        Ok(GatewayGrpcNode { runtime, grpc })
    }
}

/// A started gRPC gateway node: the runtime it serves, and how to serve it.
pub struct GatewayGrpcNode {
    runtime: VizierRuntime,
    grpc: FleetGrpcConfig,
}

impl GatewayGrpcNode {
    pub fn runtime(&self) -> &VizierRuntime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut VizierRuntime {
        &mut self.runtime
    }

    pub fn grpc(&self) -> &FleetGrpcConfig {
        &self.grpc
    }

    pub fn into_runtime(self) -> VizierRuntime {
        self.runtime
    }
}
