//! Which nodes are alive: every node writes a heartbeat record, and a registry watches them.
//!
//! A node's record lives under `node.{node_id}` with a TTL, rewritten well inside it, so a node
//! that crashes simply stops being there; a node that shuts down deletes its record at once. A
//! record that expires is how the cluster learns a node **left**.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use vizier_schema::{BusError, FLEET_PROTOCOL, SharedState, StateEvent};

/// The shared-state prefix every node record lives under.
pub const NODE_PREFIX: &str = "node.";
/// How long a record outlives its last write.
pub const NODE_TTL: Duration = Duration::from_secs(15);
/// How often a node rewrites its record: three tries before it expires.
pub const HEARTBEAT_EVERY: Duration = Duration::from_secs(5);

/// The shared-state key of a node's record.
pub fn node_key(node_id: &str) -> String {
    format!("{NODE_PREFIX}{node_id}")
}

/// This node's id: the configured one, else the host name plus a random suffix.
///
/// The suffix is drawn at every start and never persisted, so a restarted node is a new node and
/// can never be mistaken for the one whose record is still expiring. This is the one place the
/// fleet reads the environment for it.
pub fn node_id(configured: Option<&str>) -> String {
    if let Some(id) = configured.map(str::trim).filter(|id| !id.is_empty()) {
        return id.to_string();
    }
    let host = ["HOSTNAME", "COMPUTERNAME"]
        .iter()
        .find_map(|var| std::env::var(var).ok())
        .map(|name| sanitize(&name))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "node".to_string());
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    format!("{host}-{}", &suffix[..8])
}

/// Keeps a host name usable as one key token on every backend: lowercase letters, digits, `-`.
fn sanitize(name: &str) -> String {
    let mapped: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    mapped.trim_matches('-').chars().take(48).collect()
}

/// What a node is doing right now; only workers report anything but zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeLoad {
    pub running_turns: u32,
    pub held_agents: u32,
}

/// One node's heartbeat record, as JSON under [`node_key`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRecord {
    pub node_id: String,
    /// The role names this node runs.
    pub roles: Vec<String>,
    /// The Fleet protocol this node speaks.
    pub protocol: u32,
    /// The latest storage migration this node applied.
    pub schema: String,
    /// The build capabilities this node was compiled with, sorted.
    pub capabilities: Vec<String>,
    /// The vizier version.
    pub version: String,
    #[serde(default)]
    pub load: NodeLoad,
    /// When the node started, in the stored text form.
    pub started_at: String,
    /// The node is shutting down and letting its agents finish: live, but not a placement
    /// target.
    #[serde(default)]
    pub draining: bool,
}

impl NodeRecord {
    /// A record for a node starting now, speaking this build's protocol.
    pub fn new(
        node_id: impl Into<String>,
        roles: Vec<String>,
        schema: impl Into<String>,
        mut capabilities: Vec<String>,
        version: impl Into<String>,
    ) -> Self {
        capabilities.sort();
        Self {
            node_id: node_id.into(),
            roles,
            protocol: FLEET_PROTOCOL,
            schema: schema.into(),
            capabilities,
            version: version.into(),
            load: NodeLoad::default(),
            started_at: vizier_core::time::stored_now(),
            draining: false,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Writes this node's record every [`HEARTBEAT_EVERY`] until stopped.
///
/// [`Heartbeat::stop`] deletes the record so the cluster sees the node leave at once; dropping
/// the heartbeat does the same in the background.
pub struct Heartbeat {
    record: Arc<Mutex<NodeRecord>>,
    stop: watch::Sender<bool>,
    /// Writes the record now rather than at the next beat.
    poke: Arc<tokio::sync::Notify>,
    task: Option<JoinHandle<()>>,
}

impl Heartbeat {
    /// Write the record now and keep it alive. Must be called inside a tokio runtime.
    pub fn start(state: Arc<dyn SharedState>, record: NodeRecord) -> Self {
        Self::start_with(state, record, HEARTBEAT_EVERY, NODE_TTL)
    }

    /// [`Self::start`] with other timings, for tests.
    pub fn start_with(state: Arc<dyn SharedState>, record: NodeRecord, every: Duration, ttl: Duration) -> Self {
        let record = Arc::new(Mutex::new(record));
        let (stop, mut stop_rx) = watch::channel(false);
        let shared = record.clone();
        let poke = Arc::new(tokio::sync::Notify::new());
        let poked = poke.clone();
        let task = tokio::spawn(async move {
            loop {
                let (key, bytes) = {
                    let record = lock(&shared);
                    (node_key(&record.node_id), serde_json::to_vec(&*record))
                };
                match bytes {
                    Ok(bytes) => {
                        if let Err(error) = state.put_ttl(&key, bytes, ttl).await {
                            tracing::warn!(%key, %error, "could not write the node heartbeat");
                        }
                    }
                    Err(error) => tracing::warn!(%key, %error, "could not encode the node record"),
                }
                tokio::select! {
                    _ = tokio::time::sleep(every) => {}
                    _ = poked.notified() => {}
                    _ = stop_rx.changed() => {}
                }
                if *stop_rx.borrow() {
                    if let Err(error) = state.delete(&key).await {
                        tracing::warn!(%key, %error, "could not delete the node record; it will expire");
                    }
                    return;
                }
            }
        });
        Self { record, stop, poke, task: Some(task) }
    }

    /// The load the next heartbeat reports.
    pub fn set_load(&self, load: NodeLoad) {
        lock(&self.record).load = load;
    }

    /// Say at once that this node is shutting down: placement stops sending it agents and moves
    /// its own away.
    pub fn set_draining(&self) {
        lock(&self.record).draining = true;
        self.poke.notify_one();
    }

    pub fn record(&self) -> NodeRecord {
        lock(&self.record).clone()
    }

    /// Stop writing and delete the record, waiting for both.
    pub async fn stop(mut self) {
        let _ = self.stop.send(true);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

/// A node arriving or going.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeEvent {
    Joined(NodeRecord),
    /// By node id: the record was deleted or expired.
    Left(String),
}

/// The live nodes, as their heartbeats say.
///
/// The registry learns of a node from its next write after the registry started, so a node
/// already running shows up within one [`HEARTBEAT_EVERY`].
pub struct NodeRegistry {
    nodes: Arc<Mutex<BTreeMap<String, NodeRecord>>>,
    events: broadcast::Sender<NodeEvent>,
    task: JoinHandle<()>,
}

impl NodeRegistry {
    /// Start watching the node records. Must be called inside a tokio runtime.
    pub async fn start(state: Arc<dyn SharedState>) -> Result<Self, BusError> {
        let mut watch = state.watch(NODE_PREFIX).await?;
        let nodes = Arc::new(Mutex::new(BTreeMap::new()));
        let (events, _) = broadcast::channel(256);
        let (shared, tx) = (nodes.clone(), events.clone());
        let task = tokio::spawn(async move {
            while let Some(event) = watch.recv().await {
                match event {
                    StateEvent::Put { key, value } => {
                        let Some(id) = key.strip_prefix(NODE_PREFIX) else { continue };
                        let record: NodeRecord = match serde_json::from_slice(&value.value) {
                            Ok(record) => record,
                            Err(error) => {
                                tracing::warn!(%key, %error, "ignoring an unreadable node record");
                                continue;
                            }
                        };
                        // The map changes before the event goes out, so a listener that hears
                        // `Joined` finds the node in `live()`.
                        let joined = lock(&shared).insert(id.to_string(), record.clone()).is_none();
                        if joined {
                            tracing::info!(node = %id, "node joined");
                            let _ = tx.send(NodeEvent::Joined(record));
                        }
                    }
                    StateEvent::Delete { key } => {
                        let Some(id) = key.strip_prefix(NODE_PREFIX) else { continue };
                        if lock(&shared).remove(id).is_some() {
                            tracing::info!(node = %id, "node left");
                            let _ = tx.send(NodeEvent::Left(id.to_string()));
                        }
                    }
                }
            }
        });
        Ok(Self { nodes, events, task })
    }

    /// Every live node, by id.
    pub fn live(&self) -> Vec<NodeRecord> {
        lock(&self.nodes).values().cloned().collect()
    }

    pub fn get(&self, node_id: &str) -> Option<NodeRecord> {
        lock(&self.nodes).get(node_id).cloned()
    }

    /// Joins and leaves from now on.
    pub fn events(&self) -> broadcast::Receiver<NodeEvent> {
        self.events.subscribe()
    }
}

impl Drop for NodeRegistry {
    fn drop(&mut self) {
        self.task.abort();
    }
}
