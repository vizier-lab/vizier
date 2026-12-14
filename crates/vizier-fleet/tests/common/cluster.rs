//! What the control and worker tests share: a stored dummyplug agent, scripted worker
//! heartbeats, placement reads and a bounded wait.

#![allow(dead_code)] // each test file uses its own part

use std::future::Future;
use std::time::Duration;

use vizier_core::storage::agent::AgentStorage;
use vizier_fleet::nodes::{Heartbeat, NodeLoad, NodeRecord};
use vizier_fleet::placement::{self, PlacementRecord};
use vizier_fleet::testing::Harness;

/// Long enough for any wait in these tests on a slow CI machine; a pass ends much sooner.
pub const WAIT: Duration = Duration::from_secs(20);

/// An agent that answers with the offline dummyplug model.
pub fn agent_config(name: &str) -> vizier_core::schema::AgentConfig {
    serde_json::from_value(serde_json::json!({
        "name": name, "owner_id": null, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .expect("an agent config")
}

/// Store `agent_id` in the harness's database, as a create would.
pub async fn store_agent(harness: &Harness, agent_id: &str) {
    harness.storage.create_agent(agent_id, &agent_config(agent_id)).await.expect("stored");
}

/// A worker that exists only as its heartbeat: placement sees it, nothing runs on it.
pub fn scripted_worker(harness: &Harness, node_id: &str, running_turns: u32) -> Heartbeat {
    let mut record = NodeRecord::new(node_id, vec!["worker".into()], "", vec![], "0");
    record.load = NodeLoad { running_turns, held_agents: 0 };
    let options = harness.node_options();
    Heartbeat::start_with(harness.bus.state.clone(), record, options.heartbeat_every, options.node_ttl)
}

/// The agent's placement record, if any.
pub async fn placed(harness: &Harness, agent_id: &str) -> Option<PlacementRecord> {
    placement::read(harness.bus.state.as_ref(), agent_id).await.expect("placement reads")
}

/// The node the agent is placed on, if any.
pub async fn node_of(harness: &Harness, agent_id: &str) -> Option<String> {
    placed(harness, agent_id).await.and_then(|record| record.node)
}

/// Poll `check` until it returns `Some`, failing the test with `what` after [`WAIT`].
pub async fn eventually<T, F, Fut>(what: &str, mut check: F) -> T
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if let Some(value) = check().await {
            return value;
        }
        assert!(tokio::time::Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The in-process leases with renews that can be made to fail, as on a node cut off from the
/// bus: the node loses its leases while everything else about it carries on.
pub struct FailingRenews {
    inner: vizier_schema::InProcess,
    failing: std::sync::atomic::AtomicBool,
}

impl FailingRenews {
    pub fn new(inner: vizier_schema::InProcess) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self { inner, failing: std::sync::atomic::AtomicBool::new(false) })
    }

    pub fn fail(&self, failing: bool) {
        self.failing.store(failing, std::sync::atomic::Ordering::SeqCst);
    }
}

#[async_trait::async_trait]
impl vizier_schema::Leases for FailingRenews {
    async fn acquire(&self, name: &str, ttl: Duration) -> Result<vizier_schema::Lease, vizier_schema::BusError> {
        if self.failing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(vizier_schema::BusError::LeaseHeld);
        }
        self.inner.acquire(name, ttl).await
    }

    async fn renew(&self, lease: &vizier_schema::Lease) -> Result<vizier_schema::Lease, vizier_schema::BusError> {
        if self.failing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(vizier_schema::BusError::LeaseLost);
        }
        self.inner.renew(lease).await
    }

    async fn release(&self, lease: vizier_schema::Lease) -> Result<(), vizier_schema::BusError> {
        self.inner.release(lease).await
    }

    async fn watch(&self, name: &str) -> Result<vizier_schema::LeaseWatch, vizier_schema::BusError> {
        self.inner.watch(name).await
    }
}

/// A bus over `backend` whose leases are `leases`.
pub fn bus_with_leases(
    backend: &vizier_schema::InProcess,
    leases: std::sync::Arc<dyn vizier_schema::Leases>,
) -> vizier_schema::Bus {
    vizier_schema::Bus::new(
        std::sync::Arc::new(backend.clone()),
        leases,
        std::sync::Arc::new(backend.clone()),
        vizier_schema::Capabilities { messaging: true, leases: true, shared_state: true },
    )
}

/// Write the agent's placement record, as the control leader would.
pub async fn place(harness: &Harness, agent_id: &str, node: &str, epoch: u64) {
    harness
        .bus
        .state
        .put(&placement::placement_key(agent_id), PlacementRecord::assigned(node, epoch).encode())
        .await
        .expect("placement written");
}
