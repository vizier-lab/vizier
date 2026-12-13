//! The `worker` role (#168): runs agents (`VizierAgents`: supervisors and instances).
//!
//! It scales out, but an agent has exactly one owner worker (`lease.agent.{{id}}`), so a worker
//! takes an agent only when it holds that lease. Its local disk is cache and scratch: anything
//! an agent must see after a move lives in storage.
//!
//! The worker follows placement: for every agent the control leader placed here it competes for
//! the agent's lease, and once it holds it, takes the agent under the lease's token (which claims
//! the agent's fence and recovers what the previous owner left). When the lease is lost, or
//! placement moves the agent away, the agent is released at once and its turns are left for the
//! next owner: a worker that lost its lease never carries on with the agent's work.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use vizier_core::agents::AgentHostHandle;
use vizier_core::agents::placement::{PlacedAgent, Placement};
use vizier_core::config::VizierConfig;
use vizier_core::error::VizierError;
use vizier_core::runtime::{RuntimeOptions, VizierRuntime};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_core::storage::VizierStorage;
use vizier_core::storage::agent::AgentStorage;
use vizier_core::storage::turn::{TurnState, TurnStorage};
use vizier_schema::{Bus, Capabilities, FencingToken, Leases, StateEvent, StateWatch};

use crate::lease::LeaseKeeper;
use crate::nodes::{Heartbeat, NodeLoad, NodeRecord};
use crate::options::NodeOptions;
use crate::placement::{self, PLACEMENT_PREFIX, PlacementRecord, agent_lease, agent_of_key};

/// How long an agent lease lasts when the config names none.
const DEFAULT_AGENT_TTL: Duration = Duration::from_secs(15);

/// How long a take that failed (storage unreachable, a fence already newer) waits before it is
/// tried again under the same lease.
const TAKE_RETRY: Duration = Duration::from_secs(2);

/// One worker node: an engine running only the agent host, and the task that makes it follow
/// placement.
pub struct Worker {
    node_id: String,
    bus: Bus,
    runtime: VizierRuntime,
    host: AgentHostHandle,
    /// Sent on shutdown; dropping the node drops it too, which ends the background task the
    /// same way.
    stop: watch::Sender<bool>,
    follower: Option<JoinHandle<Arc<Heartbeat>>>,
}

impl Worker {
    /// Start a worker on `bus` under `node_id`, with a production node's options.
    pub async fn start(bus: Bus, config: VizierConfig, node_id: impl Into<String>) -> vizier_core::Result<Self> {
        Self::start_with(bus, config, node_id, NodeOptions::default()).await
    }

    /// [`Self::start`] with the options spelled out. Must be called inside a tokio runtime.
    pub async fn start_with(
        bus: Bus,
        config: VizierConfig,
        node_id: impl Into<String>,
        options: NodeOptions,
    ) -> vizier_core::Result<Self> {
        let node_id = node_id.into();
        let agent_ttl = config
            .fleet
            .as_ref()
            .map_or(DEFAULT_AGENT_TTL, |fleet| *fleet.leases.agent_ttl);
        let runtime = VizierRuntime::start(RuntimeOptions {
            config,
            roles: ServerRoleSet::only(ServerRole::Worker),
            bus: Some(bus.clone()),
            node_id: Some(node_id.clone()),
            // Nothing is held at start: every agent arrives through placement and its lease.
            placement: Some(Arc::new(Unplaced)),
            database: options.database.clone(),
            key_policy: options.key_policy,
            ..Default::default()
        })
        .await?;
        let host = runtime
            .agent_host()
            .ok_or_else(|| VizierError("the worker runtime has no agent host".into()))?;
        let record = NodeRecord::new(
            node_id.clone(),
            vec![ServerRole::Worker.as_str().to_string()],
            options.schema.clone(),
            options.capabilities.clone(),
            env!("CARGO_PKG_VERSION"),
        );
        let heartbeat = Arc::new(Heartbeat::start_with(
            bus.state.clone(),
            record,
            options.heartbeat_every,
            options.node_ttl,
        ));
        let (stop, stop_rx) = watch::channel(false);
        let follower = Follower {
            node: node_id.clone(),
            host: host.clone(),
            bus: bus.clone(),
            storage: runtime.deps().storage.clone(),
            ttl: agent_ttl,
            heartbeat,
            owners: HashMap::new(),
            stopping: HashMap::new(),
            epochs: HashMap::new(),
        };
        let follower = tokio::spawn(follower.run(stop_rx, options.heartbeat_every));
        Ok(Self { node_id, bus, runtime, host, stop, follower: Some(follower) })
    }

    /// What this role needs from the bus; startup refuses a backend that lacks any of it
    /// (`Bus::require`).
    pub fn needs() -> Capabilities {
        Capabilities { messaging: true, leases: true, shared_state: true }
    }

    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    /// The engine this worker runs.
    pub fn runtime(&self) -> &VizierRuntime {
        &self.runtime
    }

    /// The agents this worker holds now, sorted.
    pub async fn held(&self) -> Vec<String> {
        self.host.held().await.unwrap_or_default()
    }

    /// Stop gracefully: release every agent and its lease so the next owner takes over at once,
    /// delete the heartbeat so control sees this node leave, and stop the engine.
    pub async fn shutdown(mut self) -> vizier_core::Result<()> {
        let _ = self.stop.send(true);
        if let Some(follower) = self.follower.take()
            && let Ok(heartbeat) = follower.await
            && let Ok(heartbeat) = Arc::try_unwrap(heartbeat)
        {
            heartbeat.stop().await;
        }
        self.runtime.shutdown().await
    }
}


/// A worker's placement at start: nothing. Agents arrive one by one, each under its lease.
struct Unplaced;

#[async_trait]
impl Placement for Unplaced {
    async fn assign(&self) -> vizier_core::Result<Vec<PlacedAgent>> {
        Ok(vec![])
    }
}

/// One agent this worker should hold: the task competing for, holding and giving up its lease.
struct Owner {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// Follows `placement.agent.` and keeps one [`Owner`] per agent placed on this node.
struct Follower {
    node: String,
    host: AgentHostHandle,
    bus: Bus,
    storage: Arc<VizierStorage>,
    ttl: Duration,
    heartbeat: Arc<Heartbeat>,
    owners: HashMap<String, Owner>,
    /// Owners told to stop and still releasing; a new owner of the same agent waits for its
    /// predecessor, so a late release can never undo a fresh take.
    stopping: HashMap<String, JoinHandle<()>>,
    /// The newest epoch seen per agent; an older record is stale and ignored.
    epochs: HashMap<String, u64>,
}

impl Follower {
    /// Watch placement, and look it over in full every `rescan`: a watch only reports changes,
    /// so a record written before this worker started is found by the first look.
    async fn run(mut self, mut stop: watch::Receiver<bool>, rescan: Duration) -> Arc<Heartbeat> {
        let mut watch = self.watch().await;
        let mut tick = tokio::time::interval(rescan);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    if watch.is_none() {
                        watch = self.watch().await;
                    }
                    self.rescan().await;
                    self.report_load().await;
                }
                event = next_event(&mut watch) => match event {
                    Some(StateEvent::Put { key, value }) => {
                        if let Some(agent) = agent_of_key(&key) {
                            match PlacementRecord::decode(&value.value) {
                                Some(record) => self.apply(agent, Some(record)),
                                None => tracing::warn!(%key, "ignoring an unreadable placement record"),
                            }
                        }
                    }
                    Some(StateEvent::Delete { key }) => {
                        if let Some(agent) = agent_of_key(&key) {
                            self.apply(agent, None);
                        }
                    }
                    None => watch = None,
                },
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        break;
                    }
                }
            }
        }
        for (_, owner) in self.owners.drain() {
            let _ = owner.stop.send(true);
            let _ = owner.task.await;
        }
        for (_, task) in self.stopping.drain() {
            let _ = task.await;
        }
        self.heartbeat
    }

    async fn watch(&self) -> Option<StateWatch> {
        match self.bus.state.watch(PLACEMENT_PREFIX).await {
            Ok(watch) => Some(watch),
            Err(error) => {
                tracing::warn!(%error, "cannot watch placement; looking it over on every tick instead");
                None
            }
        }
    }

    /// Read the record of every stored agent and of every agent held, and act on each.
    async fn rescan(&mut self) {
        self.stopping.retain(|_, task| !task.is_finished());
        let mut agents: Vec<String> = match self.storage.list_agents().await {
            Ok(agents) => agents.into_iter().map(|(id, _)| id).collect(),
            Err(error) => {
                tracing::warn!(%error, "cannot list the stored agents; keeping placement as it is");
                return;
            }
        };
        for owned in self.owners.keys() {
            if !agents.contains(owned) {
                agents.push(owned.clone());
            }
        }
        for agent in agents {
            match placement::read(self.bus.state.as_ref(), &agent).await {
                Ok(record) => self.apply(agent, record),
                Err(error) => tracing::warn!(agent_id = %agent, %error, "cannot read the agent's placement"),
            }
        }
    }

    /// Act on one agent's record; `None` when it has none (deleted, or never placed).
    fn apply(&mut self, agent: String, record: Option<PlacementRecord>) {
        let here = match &record {
            Some(record) => {
                if self.epochs.get(&agent).is_some_and(|seen| record.epoch < *seen) {
                    return;
                }
                self.epochs.insert(agent.clone(), record.epoch);
                record.is_on(&self.node)
            }
            None => {
                self.epochs.remove(&agent);
                false
            }
        };
        if here && !self.owners.contains_key(&agent) {
            let previous = self.stopping.remove(&agent);
            let (stop, stop_rx) = watch::channel(false);
            let task = tokio::spawn(own(
                self.host.clone(),
                self.bus.leases.clone(),
                agent.clone(),
                self.ttl,
                previous,
                stop_rx,
            ));
            self.owners.insert(agent, Owner { stop, task });
        } else if !here && let Some(owner) = self.owners.remove(&agent) {
            tracing::info!(agent_id = %agent, "placement moved the agent away; releasing it");
            let _ = owner.stop.send(true);
            self.stopping.insert(agent, owner.task);
        }
    }

    /// What the next heartbeat says this worker is doing.
    async fn report_load(&self) {
        let held = self.host.held().await.unwrap_or_default();
        let mut running_turns = 0u32;
        for agent in &held {
            if let Ok(turns) = self.storage.pending_turns(agent).await {
                let running = turns.iter().filter(|turn| turn.state == TurnState::Running).count();
                running_turns = running_turns.saturating_add(u32::try_from(running).unwrap_or(u32::MAX));
            }
        }
        let held_agents = u32::try_from(held.len()).unwrap_or(u32::MAX);
        self.heartbeat.set_load(NodeLoad { running_turns, held_agents });
    }
}

async fn next_event(watch: &mut Option<StateWatch>) -> Option<StateEvent> {
    match watch {
        Some(watch) => watch.recv().await,
        None => std::future::pending().await,
    }
}

/// Hold one agent for as long as this node holds its lease and is told to.
///
/// Every token the keeper wins is a fresh take: the take claims the agent's fence with it, so a
/// take under an older token than the fence's is refused by storage, not by this loop.
async fn own(
    host: AgentHostHandle,
    leases: Arc<dyn Leases>,
    agent: String,
    ttl: Duration,
    previous: Option<JoinHandle<()>>,
    mut stop: watch::Receiver<bool>,
) {
    if let Some(previous) = previous {
        let _ = previous.await;
    }
    let keeper = LeaseKeeper::start(leases, agent_lease(&agent), ttl);
    let mut state = keeper.watch();
    let mut taken: Option<FencingToken> = None;
    let mut retry_at: Option<Instant> = None;
    loop {
        if *stop.borrow() {
            break;
        }
        let token = state.borrow_and_update().token();
        match token {
            Some(token) if taken != Some(token) => {
                if taken.take().is_some() {
                    release(&host, &agent).await;
                }
                if retry_at.is_none_or(|at| Instant::now() >= at) {
                    match host.take(agent.clone(), Some(token)).await {
                        Ok(()) => {
                            tracing::info!(agent_id = %agent, token = token.0, "took the agent");
                            taken = Some(token);
                            retry_at = None;
                        }
                        Err(error) => {
                            tracing::warn!(agent_id = %agent, "could not take the agent: {error:#}");
                            retry_at = Some(Instant::now() + TAKE_RETRY);
                        }
                    }
                }
            }
            None if taken.is_some() => {
                // Lost: stop now and do not resume here. The next owner resumes the turns.
                tracing::warn!(agent_id = %agent, "agent lease lost; releasing the agent");
                taken = None;
                release(&host, &agent).await;
            }
            _ => {}
        }
        let retry = retry_at.map(|at| at.saturating_duration_since(Instant::now()));
        tokio::select! {
            changed = state.changed() => {
                if changed.is_err() {
                    break;
                }
            }
            changed = stop.changed() => {
                if changed.is_err() {
                    break;
                }
            }
            _ = tokio::time::sleep(retry.unwrap_or_default()), if retry.is_some() => {}
        }
    }
    if taken.is_some() {
        release(&host, &agent).await;
    }
    // Released after the agent, so the next owner never runs it while this one still does.
    keeper.stop().await;
}

async fn release(host: &AgentHostHandle, agent: &str) {
    if let Err(error) = host.release(agent.to_string()).await {
        tracing::warn!(agent_id = %agent, "could not release the agent: {error:#}");
    }
}
