//! The `worker` role (#168): runs agents (`VizierAgents`: supervisors and instances).
//!
//! It scales out, but an agent has exactly one owner worker (`lease.agent.{{id}}`), so a worker
//! takes an agent only when it holds that lease. Its local disk is cache and scratch: anything
//! an agent must see after a move lives in storage.
//!
//! The worker follows placement: for every agent the control leader placed here it competes for
//! the agent's lease, and once it holds it, takes the agent under the lease's token (which claims
//! the agent's fence and recovers what the previous owner left). When the lease is lost, or the
//! agent is deleted, it is released at once and its turns are left for the next owner: a worker
//! that lost its lease never carries on with the agent's work.
//!
//! A planned move is gentler: when placement names another worker, or this one shuts down, the
//! agent drains. This worker keeps the lease, starts no new turn and lets the running ones end,
//! up to `fleet.drain_deadline`; then it releases, and the next owner resumes only what the
//! deadline cut.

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
use vizier_core::runtime::VizierRuntime;
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_core::storage::VizierStorage;
use vizier_core::storage::agent::AgentStorage;
use vizier_core::storage::turn::{TurnState, TurnStorage};
use vizier_schema::{Bus, Capabilities, FencingToken, Leases, StateEvent, StateWatch};

use tracing::Instrument;

use crate::drain::{self, DrainRecord};
use crate::lease::{LeaseKeeper, LeaseState};
use crate::node::Node;
use crate::nodes::{Heartbeat, NodeLoad};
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
    node: Node,
}

impl Worker {
    /// Start a worker on `bus` under `node_id`, with a production node's options.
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
        let node = Node::start(bus, config, node_id, ServerRoleSet::only(ServerRole::Worker), options).await?;
        Ok(Self { node })
    }

    /// What this role needs from the bus; startup refuses a backend that lacks any of it
    /// (`Bus::require`).
    pub fn needs() -> Capabilities {
        Capabilities { messaging: true, leases: true, shared_state: true }
    }

    pub fn bus(&self) -> &Bus {
        self.node.bus()
    }

    pub fn node_id(&self) -> &str {
        self.node.node_id()
    }

    /// The engine this worker runs.
    pub fn runtime(&self) -> &VizierRuntime {
        self.node.runtime()
    }

    /// The agents this worker holds now, sorted.
    pub async fn held(&self) -> Vec<String> {
        self.node.held().await
    }

    /// Stop gracefully: say the node is draining, let every agent's running turns end (up to the
    /// drain deadline, all agents at once), release them and their leases so the next owners take
    /// over, delete the heartbeat so control sees this node leave, and stop the engine.
    pub async fn shutdown(self) -> vizier_core::Result<()> {
        self.node.shutdown().await
    }
}

/// How long an agent lease lasts on this node.
pub(crate) fn agent_ttl(config: &VizierConfig) -> Duration {
    config.fleet.as_ref().map_or(DEFAULT_AGENT_TTL, |fleet| *fleet.leases.agent_ttl)
}

/// A worker's placement at start: nothing.
pub(crate) fn unplaced() -> Arc<dyn Placement> {
    Arc::new(Unplaced)
}

/// How long a planned move waits for the running turns on this node.
pub(crate) fn drain_deadline(config: &VizierConfig) -> Duration {
    config
        .fleet
        .as_ref()
        .map_or(vizier_core::config::fleet::DEFAULT_DRAIN_DEADLINE, |fleet| fleet.drain_deadline())
}

/// Follow placement for `host` until `stop`; the task hands the heartbeat back when it ends.
#[allow(clippy::too_many_arguments)]
pub(crate) fn follow(
    node: String,
    host: AgentHostHandle,
    bus: Bus,
    storage: Arc<VizierStorage>,
    ttl: Duration,
    drain: Duration,
    heartbeat: Arc<Heartbeat>,
    stop: watch::Receiver<bool>,
    every: Duration,
) -> JoinHandle<Arc<Heartbeat>> {
    let follower = Follower {
        node,
        host,
        bus,
        storage,
        ttl,
        drain,
        heartbeat,
        owners: HashMap::new(),
        stopping: HashMap::new(),
        epochs: HashMap::new(),
    };
    tokio::spawn(follower.run(stop, every).in_current_span())
}

/// A worker's placement at start: nothing. Agents arrive one by one, each under its lease.
struct Unplaced;

#[async_trait]
impl Placement for Unplaced {
    async fn assign(&self) -> vizier_core::Result<Vec<PlacedAgent>> {
        Ok(vec![])
    }
}

/// What an [`Owner`] is told to do with its agent.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Hold {
    Keep,
    /// Let it go once its running turns end: placement moved it (to `to`, when it names a
    /// worker), or this node is shutting down.
    Drain { to: Option<String> },
    /// Let it go now: it was deleted.
    Drop,
}

/// One agent this worker should hold: the task competing for, holding and giving up its lease.
struct Owner {
    hold: watch::Sender<Hold>,
    task: JoinHandle<()>,
}

/// Follows `placement.agent.` and keeps one [`Owner`] per agent placed on this node.
struct Follower {
    node: String,
    host: AgentHostHandle,
    bus: Bus,
    storage: Arc<VizierStorage>,
    ttl: Duration,
    /// How long a planned move waits for running turns; zero releases at once.
    drain: Duration,
    heartbeat: Arc<Heartbeat>,
    owners: HashMap<String, Owner>,
    /// Owners told to stop and still releasing (or draining); a new owner of the same agent
    /// waits for its predecessor, so a late release can never undo a fresh take.
    stopping: HashMap<String, Owner>,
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
        // A graceful stop: placement moves these agents away while they drain, all at once, so
        // the node is gone within one deadline whatever it holds.
        self.heartbeat.set_draining();
        let owners: Vec<Owner> = self.owners.drain().map(|(_, owner)| owner).collect();
        for owner in &owners {
            let _ = owner.hold.send(Hold::Drain { to: None });
        }
        for owner in owners {
            let _ = owner.task.await;
        }
        for (_, owner) in self.stopping.drain() {
            let _ = owner.task.await;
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
        self.stopping.retain(|_, owner| !owner.task.is_finished());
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
            let previous = self.stopping.remove(&agent).map(|owner| owner.task);
            let (hold, hold_rx) = watch::channel(Hold::Keep);
            let task = tokio::spawn(Instrument::in_current_span(own(
                Holding {
                    host: self.host.clone(),
                    bus: self.bus.clone(),
                    node: self.node.clone(),
                    agent: agent.clone(),
                    ttl: self.ttl,
                    drain: self.drain,
                },
                previous,
                hold_rx,
            )));
            self.owners.insert(agent, Owner { hold, task });
            return;
        }
        if here {
            return;
        }
        // A record naming another worker (or none, while no worker is alive) is a planned move;
        // no record at all means the agent was deleted, and nothing of it is worth finishing.
        let next = match &record {
            Some(record) => Hold::Drain { to: record.node.clone() },
            None => Hold::Drop,
        };
        if let Some(owner) = self.owners.remove(&agent) {
            match &next {
                Hold::Drain { to } => tracing::info!(agent_id = %agent, to = ?to, "placement moved the agent away; draining it"),
                _ => tracing::info!(agent_id = %agent, "the agent is gone; releasing it"),
            }
            let _ = owner.hold.send(next);
            self.stopping.insert(agent, owner);
        } else if next == Hold::Drop
            && let Some(owner) = self.stopping.get(&agent)
        {
            // Deleted mid-drain: stop waiting.
            let _ = owner.hold.send(Hold::Drop);
        }
    }

    /// What the next heartbeat says this worker is doing.
    async fn report_load(&self) {
        let held = self.host.held().await.unwrap_or_default();
        let mut running_turns = 0u32;
        let mut queued = 0u64;
        for agent in &held {
            if let Ok(turns) = self.storage.pending_turns(agent).await {
                let running = turns.iter().filter(|turn| turn.state == TurnState::Running).count();
                running_turns = running_turns.saturating_add(u32::try_from(running).unwrap_or(u32::MAX));
                queued = queued.saturating_add((turns.len() - running) as u64);
            }
        }
        let held_agents = u32::try_from(held.len()).unwrap_or(u32::MAX);
        vizier_core::telemetry::metrics::worker_load(&self.node, running_turns.into(), held_agents.into(), queued);
        self.heartbeat.set_load(NodeLoad { running_turns, held_agents });
    }
}

async fn next_event(watch: &mut Option<StateWatch>) -> Option<StateEvent> {
    match watch {
        Some(watch) => watch.recv().await,
        None => std::future::pending().await,
    }
}

/// Everything an owner needs to hold one agent.
struct Holding {
    host: AgentHostHandle,
    bus: Bus,
    node: String,
    agent: String,
    ttl: Duration,
    drain: Duration,
}

/// Hold one agent for as long as this node holds its lease and is told to.
///
/// Every token the keeper wins is a fresh take: the take claims the agent's fence with it, so a
/// take under an older token than the fence's is refused by storage, not by this loop.
async fn own(holding: Holding, previous: Option<JoinHandle<()>>, mut hold: watch::Receiver<Hold>) {
    if let Some(previous) = previous {
        let _ = previous.await;
    }
    let Holding { host, bus, node, agent, ttl, drain } = holding;
    let leases: Arc<dyn Leases> = bus.leases.clone();
    let keeper = LeaseKeeper::start(leases, agent_lease(&agent), ttl);
    let mut state = keeper.watch();
    let mut taken: Option<FencingToken> = None;
    let mut retry_at: Option<Instant> = None;
    loop {
        if *hold.borrow() != Hold::Keep {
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
            changed = hold.changed() => {
                if changed.is_err() {
                    break;
                }
            }
            _ = tokio::time::sleep(retry.unwrap_or_default()), if retry.is_some() => {}
        }
    }
    if let Some(token) = taken {
        let how = hold.borrow().clone();
        let outcome = match how {
            Hold::Drain { .. } if drain.is_zero() => {
                release(&host, &agent).await;
                "disabled"
            }
            Hold::Drain { to } => {
                let drain = Drain { host: &host, bus: &bus, node: &node, agent: &agent, ttl, deadline: drain, token };
                drain.run(to, &mut state, &mut hold).await
            }
            Hold::Drop | Hold::Keep => {
                release(&host, &agent).await;
                "gone"
            }
        };
        vizier_core::telemetry::metrics::drain(outcome);
        tracing::info!(agent_id = %agent, outcome, "let the agent go");
    }
    // Released after the agent, so the next owner never runs it while this one still does.
    keeper.stop().await;
}

/// One agent draining off this worker, under the lease it still holds.
struct Drain<'a> {
    host: &'a AgentHostHandle,
    bus: &'a Bus,
    node: &'a str,
    agent: &'a str,
    ttl: Duration,
    deadline: Duration,
    token: FencingToken,
}

impl Drain<'_> {
    /// Wait for the running turns to end, then release; sooner if the lease is lost or the agent
    /// is deleted meanwhile. Returns the outcome, for the log and the metric.
    async fn run(
        self,
        to: Option<String>,
        state: &mut watch::Receiver<LeaseState>,
        hold: &mut watch::Receiver<Hold>,
    ) -> &'static str {
        let record = DrainRecord::starting(self.node, to, self.deadline);
        self.publish(&record).await;
        let drained = self.host.drain(self.agent.to_string(), self.deadline);
        tokio::pin!(drained);
        // Rewritten well inside its TTL, as long as the lease it describes lives.
        let mut refresh = tokio::time::interval(self.ttl / 3);
        refresh.tick().await;
        let outcome = loop {
            tokio::select! {
                result = &mut drained => break match result {
                    Ok(vizier_core::agents::DrainOutcome::Finished) => "finished",
                    Ok(vizier_core::agents::DrainOutcome::Deadline) => "deadline",
                    Err(error) => {
                        tracing::warn!(agent_id = %self.agent, "could not drain the agent: {error:#}");
                        release(self.host, self.agent).await;
                        "deadline"
                    }
                },
                changed = state.changed() => {
                    if changed.is_err() || state.borrow_and_update().token() != Some(self.token) {
                        tracing::warn!(agent_id = %self.agent, "agent lease lost while draining; releasing the agent");
                        release(self.host, self.agent).await;
                        break "lease_lost";
                    }
                }
                changed = hold.changed() => {
                    if changed.is_err() || *hold.borrow() == Hold::Drop {
                        release(self.host, self.agent).await;
                        break "gone";
                    }
                }
                _ = refresh.tick() => self.publish(&record).await,
            }
        };
        if let Err(error) = drain::clear(self.bus.state.as_ref(), self.agent).await {
            tracing::debug!(agent_id = %self.agent, %error, "could not remove the drain record; it will expire");
        }
        outcome
    }

    async fn publish(&self, record: &DrainRecord) {
        if let Err(error) = drain::write(self.bus.state.as_ref(), self.agent, record, self.ttl).await {
            tracing::debug!(agent_id = %self.agent, %error, "could not write the drain record");
        }
    }
}

async fn release(host: &AgentHostHandle, agent: &str) {
    if let Err(error) = host.release(agent.to_string()).await {
        tracing::warn!(agent_id = %agent, "could not release the agent: {error:#}");
    }
}
