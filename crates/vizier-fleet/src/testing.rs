//! Testing one Fleet role on its own.
//!
//! # Writing a role test
//!
//! A role is built from a [`Bus`](vizier_schema::Bus), a config and the two storage traits, so a
//! test needs no other role running. [`Harness`] provides all of that in memory and on a
//! temporary directory, and a [`ScriptedPeer`] plays the role's neighbours.
//!
//! 1. Build the harness: `let h = Harness::new().await?;` It holds an in-process bus, an
//!    embedded SQLite database, a local blob store and a throwaway workspace.
//! 2. Start the role under test from it: `let worker = h.start_worker("w1").await?;`. Every
//!    node shares the harness's bus and database and has a workspace of its own.
//! 3. Play the neighbours: `let mut peer = h.peer();`.
//!    - `peer.on("agent.*.req", |subject, request| ...)` answers requests the role sends.
//!    - `peer.listen("session.>")` subscribes **before** you act; after the action,
//!      `listener.expect(timeout).await` asserts on what the role published.
//!    - `peer.publish(..)` / `peer.request(..)` drive the role from outside.
//! 4. Subjects and what each role may use are in `vizier_schema::contracts` and in the docs page
//!    `docs/src/fleet/bus-contract.md`.
//! 5. Start the runtime paused (`#[tokio::test(start_paused = true)]`) so timeouts and lease TTLs
//!    cost nothing.
//!
//! `tests/roles.rs` is a worked example. A role that needs a capability the backend lacks is
//! refused by [`Harness::require_for`], with the missing capability named.

use std::sync::Arc;
use std::time::Duration;

use tempfile::TempDir;
use vizier_core::config::VizierConfig;
use vizier_core::storage::blob::BlobStore;
use vizier_core::storage::sql::SqlStore;
use vizier_core::storage::sqlite::SqlStorage;
use vizier_core::storage::VizierStorage;
use vizier_schema::testing::ScriptedPeer;
use vizier_schema::{Bus, BusError, Capabilities, InProcess};

use crate::{Channels, Control, GatewayGrpc, GatewayGrpcNode, GatewayHttp, GatewayNode, NodeOptions, Worker};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// The encryption key file every node of a harness shares: 32 bytes of 7, base64.
const SHARED_KEY_FILE: &str = "vizier-key-v1\nBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=\n";

/// Everything a role needs, in memory or on a temporary directory.
pub struct Harness {
    pub bus: Bus,
    pub config: Arc<VizierConfig>,
    pub storage: VizierStorage,
    pub blobs: Arc<dyn BlobStore>,
    /// The database every node started from this harness shares, as a cluster shares one.
    pub sql: SqlStore,
    /// Removed when the harness drops.
    _workspace: TempDir,
}

impl Harness {
    /// An in-process bus advertising everything.
    pub async fn new() -> Result<Self, Error> {
        Self::with_bus(InProcess::new().bus()).await
    }

    /// The same harness on a bus you chose, for example one that lacks a capability.
    pub async fn with_bus(bus: Bus) -> Result<Self, Error> {
        let workspace = tempfile::tempdir()?;
        let config = Arc::new(VizierConfig::with_workspace(workspace.path().to_path_buf()));
        let sql = vizier_core::storage::open_store(&config)?;
        // A node converts the schema as it starts; tests store rows before the first node does.
        vizier_core::storage::migrations::apply_all(&sql.lock()?)?;
        let blobs = vizier_core::storage::blob::open(&config).await?;
        let storage = VizierStorage::new(SqlStorage::new(sql.clone()));
        Ok(Self { bus, config, storage, blobs, sql, _workspace: workspace })
    }

    /// A scripted peer on this harness's bus.
    pub fn peer(&self) -> ScriptedPeer {
        ScriptedPeer::new(&self.bus)
    }

    /// Refuse a role whose `needs` the bus does not meet, naming what is missing.
    pub fn require_for(&self, needs: &Capabilities) -> Result<(), BusError> {
        self.bus.require(needs)
    }

    /// A config for one node of this harness: its own workspace (an engine keeps files there),
    /// one-second leases, and the harness's database through [`Self::node_options`].
    pub fn node_config(&self, node_id: &str) -> Result<VizierConfig, Error> {
        let workspace = self._workspace.path().join("nodes").join(node_id);
        std::fs::create_dir_all(&workspace)?;
        // Every node reads the same key, as cluster nodes all get the operator's: a key of its
        // own would leave a node unable to read what the others encrypted.
        let key = workspace.join(".runtime").join("encryption.key");
        if !key.exists() {
            std::fs::create_dir_all(key.parent().unwrap_or(&workspace))?;
            std::fs::write(&key, SHARED_KEY_FILE)?;
        }
        let mut config = VizierConfig::with_workspace(workspace);
        config.storage = self.config.storage.clone();
        // A second lease: a node that stops renewing loses its work within a second.
        config.fleet = Some(vizier_core::config::fleet::FleetConfig {
            node_id: Some(node_id.to_string()),
            leases: serde_json::from_value(serde_json::json!({
                "leader_ttl": "1s", "agent_ttl": "1s", "reader_ttl": "1s"
            }))?,
            ..Default::default()
        });
        Ok(config)
    }

    /// Node options sharing the harness's database, with timings short enough for a test: a
    /// node that stops beating is gone within a second.
    pub fn node_options(&self) -> NodeOptions {
        NodeOptions {
            database: Some(self.sql.clone()),
            key_policy: vizier_core::runtime::KeyPolicy::Generate,
            heartbeat_every: Duration::from_millis(100),
            node_ttl: Duration::from_millis(500),
            settle: Duration::from_millis(250),
            placement_every: Duration::from_millis(100),
            ..NodeOptions::default()
        }
    }

    /// A worker node on this harness's bus and database.
    pub async fn start_worker(&self, node_id: &str) -> Result<Worker, Error> {
        Ok(Worker::start_with(self.bus.clone(), self.node_config(node_id)?, node_id, self.node_options()).await?)
    }

    /// An HTTP gateway node on this harness's bus and database; serve it with
    /// `vizier_http::serve_with_shutdown` when a test needs the routes.
    pub async fn start_gateway_http(&self, node_id: &str) -> Result<GatewayNode, Error> {
        let mut config = self.node_config(node_id)?;
        config.channels.http = Some(serde_json::from_value(serde_json::json!({
            "port": 0, "jwt_secret": "harness-only-secret"
        }))?);
        Ok(GatewayHttp::start_node(self.bus.clone(), config, node_id, &self.node_options()).await?)
    }

    /// A control node on this harness's bus and database.
    pub async fn start_control(&self, node_id: &str) -> Result<Control, Error> {
        Ok(Control::start_with(self.bus.clone(), self.node_config(node_id)?, node_id, self.node_options()).await?)
    }

    /// A channels node on this harness's bus and database.
    pub async fn start_channels(&self, node_id: &str) -> Result<Channels, Error> {
        Ok(Channels::start_with(self.bus.clone(), self.node_config(node_id)?, node_id, self.node_options()).await?)
    }

    pub fn build_gateway_http(&self) -> GatewayHttp {
        GatewayHttp::new(self.bus.clone(), self.config.clone(), self.storage.clone(), self.blobs.clone())
    }

    /// A gRPC gateway node on this harness's bus and database, with sign-in required; serve it
    /// with `vizier_grpc::serve_with_shutdown` when a test needs the rpcs.
    pub async fn start_gateway_grpc(&self, node_id: &str) -> Result<GatewayGrpcNode, Error> {
        let mut config = self.node_config(node_id)?;
        config.channels.http = Some(serde_json::from_value(serde_json::json!({
            "port": 0, "jwt_secret": "harness-only-secret"
        }))?);
        if let Some(fleet) = config.fleet.as_mut() {
            fleet.grpc.listen = "127.0.0.1:0".into();
        }
        Ok(GatewayGrpc::start_node(self.bus.clone(), config, node_id, &self.node_options()).await?)
    }

    /// A fake seam, so a role test can stand in for the agent side:
    /// the gateway side is tested against it with
    /// no agent host running.
    pub fn fake_agents(&self) -> vizier_core::agents_client::FakeAgentsClient {
        vizier_core::agents_client::FakeAgentsClient::new()
    }
}
