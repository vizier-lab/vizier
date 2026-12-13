//! The `control` role (#166): the scheduler (cron, one-shot, dreams), retention purge,
//! migrations, catalogue refresh and agent placement.
//!
//! One leader at a time (`lease.leader`) with standbys: a node that fails to renew stops the
//! leased work immediately, before the lease can expire, so a paused node cannot fire cron jobs
//! after another one took over.
//!
//! While leader, a control node claims the control scope under the lease's token, places agents
//! (see [`crate::placement`]) and serves `agents.cmd`: a create is stored and placed here, every
//! other command about one agent is forwarded to its owner on `agent.{id}.cmd`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use vizier_core::config::VizierConfig;
use vizier_core::dependencies::VizierDependencies;
use vizier_core::runtime::{ControlClaim, ControlClaimer, Gate, RuntimeOptions, VizierRuntime};
use vizier_core::schema::{AgentCommand, AgentCommandResult, AgentConfig, AgentSummary};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_core::storage::agent::AgentStorage;
use vizier_core::storage::user::UserStorage;
use vizier_core::transport::AgentCommands;
use vizier_schema::{Bus, Capabilities, FencingToken, Subject};

use crate::gates::LEADER_LEASE;
use crate::lease::{LeaseKeeper, LeaseState};
use crate::nodes::{Heartbeat, NodeEvent, NodeRecord, NodeRegistry};
use crate::options::NodeOptions;
use crate::placement::{self, PlacementRecord, is_worker, placement_key};

/// How long the leader lease lasts when the config names none.
const DEFAULT_LEADER_TTL: Duration = Duration::from_secs(15);

/// How long a create waits for the new agent's owner to answer before it reports the agent
/// created anyway: it is stored and placed, and runs as soon as its worker takes it.
const OWNER_WAIT: Duration = Duration::from_secs(10);

/// How long a forwarded command may take on the owner; an update rebuilds the agent.
const FORWARD_TIMEOUT: Duration = Duration::from_secs(120);

/// One control node: the leader, or a standby waiting for the lease.
pub struct Control {
    node_id: String,
    bus: Bus,
    runtime: VizierRuntime,
    gate: Arc<ClaimedLeader>,
    /// Sent on shutdown; dropping the node drops it too, which ends the background task the
    /// same way.
    stop: watch::Sender<bool>,
    leader: Option<JoinHandle<()>>,
    heartbeat: Option<Heartbeat>,
}

impl Control {
    /// Start a control node on `bus` under `node_id`, with a production node's options.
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
        let leader_ttl = config
            .fleet
            .as_ref()
            .map_or(DEFAULT_LEADER_TTL, |fleet| *fleet.leases.leader_ttl);
        // Listening to heartbeats starts first, so the settle window runs while the engine opens.
        let registry = Arc::new(
            NodeRegistry::start(bus.state.clone())
                .await
                .map_err(|e| vizier_core::error::VizierError(format!("cannot watch the node records: {e}")))?,
        );
        let settle_until = Instant::now() + options.settle;
        let keeper = Arc::new(LeaseKeeper::start(bus.leases.clone(), LEADER_LEASE, leader_ttl));
        let gate = Arc::new(ClaimedLeader { keeper: keeper.clone(), claimed: Arc::new(AtomicU64::new(0)) });
        let claim = Arc::new(HostClaim::default());
        let runtime = VizierRuntime::start(RuntimeOptions {
            config,
            roles: ServerRoleSet::only(ServerRole::Control),
            gate: Some(gate.clone()),
            bus: Some(bus.clone()),
            control_claim: Some(claim.clone()),
            node_id: Some(node_id.clone()),
            database: options.database.clone(),
            key_policy: options.key_policy,
            ..Default::default()
        })
        .await?;
        let record = NodeRecord::new(
            node_id.clone(),
            vec![ServerRole::Control.as_str().to_string()],
            options.schema.clone(),
            options.capabilities.clone(),
            env!("CARGO_PKG_VERSION"),
        );
        let heartbeat = Heartbeat::start_with(bus.state.clone(), record, options.heartbeat_every, options.node_ttl);
        let (stop, stop_rx) = watch::channel(false);
        let leader = Leader {
            bus: bus.clone(),
            deps: runtime.deps().clone(),
            keeper,
            claim,
            claimed: gate.claimed.clone(),
            registry,
            settle_until,
            every: options.placement_every,
        };
        let leader = tokio::spawn(leader.run(stop_rx));
        Ok(Self { node_id, bus, runtime, gate, stop, leader: Some(leader), heartbeat: Some(heartbeat) })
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

    /// The engine this node runs.
    pub fn runtime(&self) -> &VizierRuntime {
        &self.runtime
    }

    /// Whether this node leads now: it holds the lease and has claimed control under it.
    pub fn is_leader(&self) -> bool {
        self.gate.may_run()
    }

    /// Stop leading and standing by, release the lease so a standby takes over without waiting it
    /// out, delete the heartbeat and stop the engine.
    pub async fn shutdown(mut self) -> vizier_core::Result<()> {
        let _ = self.stop.send(true);
        if let Some(leader) = self.leader.take() {
            let _ = leader.await;
        }
        // The engine keeps the gate, and so the keeper, for as long as it lives: the lease is
        // let go of here, explicitly, rather than when the last copy drops.
        self.gate.keeper.halt().await;
        if let Some(heartbeat) = self.heartbeat.take() {
            heartbeat.stop().await;
        }
        self.runtime.shutdown().await
    }
}


/// The runtime's gate on a control node: open while the lease is held **and** control has been
/// claimed under that same lease, so the scheduler never runs ahead of the claim's recovery.
struct ClaimedLeader {
    keeper: Arc<LeaseKeeper>,
    /// The token control was last claimed under, `0` when not claimed.
    claimed: Arc<AtomicU64>,
}

impl Gate for ClaimedLeader {
    fn may_run(&self) -> bool {
        let claimed = self.claimed.load(Ordering::Acquire);
        claimed != 0 && self.keeper.held() == Some(FencingToken(claimed))
    }
}

/// Keeps the claimer the runtime hands over, for the leader to claim with on every win.
#[derive(Default)]
struct HostClaim(OnceLock<ControlClaimer>);

impl ControlClaim for HostClaim {
    fn attach(&self, claimer: ControlClaimer) {
        let _ = self.0.set(claimer);
    }
}

/// The background half of a control node: waits for the lease and leads while it holds it.
struct Leader {
    bus: Bus,
    deps: VizierDependencies,
    keeper: Arc<LeaseKeeper>,
    claim: Arc<HostClaim>,
    claimed: Arc<AtomicU64>,
    registry: Arc<NodeRegistry>,
    settle_until: Instant,
    every: Duration,
}

impl Leader {
    async fn run(self, mut stop: watch::Receiver<bool>) {
        let mut state = self.keeper.watch();
        loop {
            let token = loop {
                if *stop.borrow() {
                    return;
                }
                if let Some(token) = state.borrow_and_update().token() {
                    break token;
                }
                tokio::select! {
                    changed = state.changed() => if changed.is_err() { return },
                    changed = stop.changed() => if changed.is_err() { return },
                }
            };
            match self.claim.0.get() {
                Some(claimer) => match claimer.claim(Some(token)).await {
                    Ok(()) => self.claimed.store(token.0, Ordering::Release),
                    Err(error) => {
                        // A newer leader already claimed: this lease is about to be lost.
                        tracing::warn!(token = token.0, "won the leader lease but could not claim control: {error}");
                        let _ = state.changed().await;
                        continue;
                    }
                },
                None => tracing::warn!("the runtime attached no control claimer"),
            }
            tracing::info!(token = token.0, "leading");
            let stopped = self.lead(token, &mut state, &mut stop).await;
            self.claimed.store(0, Ordering::Release);
            if stopped {
                return;
            }
            tracing::warn!(token = token.0, "no longer leading");
        }
    }

    /// Lead under `token` until the lease is lost (`false`) or the node stops (`true`).
    async fn lead(
        &self,
        token: FencingToken,
        state: &mut watch::Receiver<LeaseState>,
        stop: &mut watch::Receiver<bool>,
    ) -> bool {
        let mut commands = match self.deps.transport.serve_agent_commands().await {
            Ok(commands) => Some(commands),
            Err(error) => {
                tracing::error!("cannot serve agents.cmd: {error:#}");
                None
            }
        };
        let mut events = self.registry.events();
        let (deleted_tx, mut deleted_rx) = mpsc::unbounded_channel();
        let mut book = Book { token, placements: BTreeMap::new(), loaded: false, rebalance: false };
        let mut settled = Instant::now() >= self.settle_until;
        if settled {
            self.pass(&mut book).await;
        }
        let mut tick = tokio::time::interval(self.every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(self.settle_until), if !settled => {
                    settled = true;
                    self.pass(&mut book).await;
                }
                _ = tick.tick(), if settled => self.pass(&mut book).await,
                event = events.recv() => {
                    match event {
                        Ok(NodeEvent::Joined(node)) if is_worker(&node) => book.rebalance = true,
                        Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => events = self.registry.events(),
                    }
                    if settled {
                        self.pass(&mut book).await;
                    }
                }
                command = fleet_command(&mut commands) => match command {
                    Some(command) => self.command(command, &mut book, settled, &deleted_tx).await,
                    None => {
                        tracing::error!("agents.cmd closed; this leader no longer takes creates");
                        commands = None;
                    }
                },
                Some(agent) = deleted_rx.recv() => self.forget_if_deleted(&agent, &mut book).await,
                changed = state.changed() => {
                    if changed.is_err() || state.borrow_and_update().token() != Some(token) {
                        return false;
                    }
                }
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        return true;
                    }
                }
            }
        }
    }

    fn leading(&self, book: &Book) -> bool {
        self.keeper.held() == Some(book.token)
    }

    /// Look placement over once and write what changed.
    async fn pass(&self, book: &mut Book) {
        let agents: Vec<String> = match self.deps.storage.list_agents().await {
            Ok(agents) => agents.into_iter().map(|(id, _)| id).collect(),
            Err(error) => {
                tracing::warn!(%error, "cannot list the stored agents; placement waits");
                return;
            }
        };
        // What earlier leaders wrote is read once per agent, so epochs keep rising across them.
        for agent in &agents {
            if book.loaded && book.placements.contains_key(agent) {
                continue;
            }
            match placement::read(self.bus.state.as_ref(), agent).await {
                Ok(Some(record)) => {
                    book.placements.insert(agent.clone(), record);
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(agent_id = %agent, %error, "cannot read the agent's placement; placement waits");
                    return;
                }
            }
        }
        book.loaded = true;
        let plan = placement::plan(&agents, &book.placements, &self.registry.live(), book.rebalance);
        for (agent, record) in plan.writes {
            if !self.leading(book) {
                return;
            }
            match self.bus.state.put(&placement_key(&agent), record.encode()).await {
                Ok(_) => {
                    match &record.node {
                        Some(node) => tracing::info!(agent_id = %agent, node, epoch = record.epoch, "placed"),
                        None => tracing::warn!(agent_id = %agent, reason = ?record.unplaceable, "unplaceable"),
                    }
                    book.placements.insert(agent, record);
                }
                Err(error) => tracing::warn!(agent_id = %agent, %error, "cannot write the agent's placement"),
            }
        }
        for agent in plan.deletes {
            self.delete_record(&agent, book).await;
        }
        if plan.balanced {
            book.rebalance = false;
        }
    }

    async fn delete_record(&self, agent: &str, book: &mut Book) {
        if !self.leading(book) {
            return;
        }
        match self.bus.state.delete(&placement_key(agent)).await {
            Ok(()) => {
                book.placements.remove(agent);
            }
            Err(error) => tracing::warn!(agent_id = %agent, %error, "cannot remove the agent's placement"),
        }
    }

    /// A forwarded delete went through: drop the record now rather than at the next look.
    async fn forget_if_deleted(&self, agent: &str, book: &mut Book) {
        if matches!(self.deps.storage.get_agent(agent).await, Ok(None)) {
            self.delete_record(agent, book).await;
        }
    }

    async fn command(
        &self,
        command: AgentCommand,
        book: &mut Book,
        settled: bool,
        deleted: &mpsc::UnboundedSender<String>,
    ) {
        match command {
            AgentCommand::Create { agent_id, config, resp } => {
                let result = self.create(&agent_id, &config).await;
                let AgentCommandResult::Ok(summary) = result else {
                    let _ = resp.send(result);
                    return;
                };
                if settled {
                    self.pass(book).await;
                }
                let placed = book.placements.get(&agent_id).is_some_and(|record| record.node.is_some());
                let deps = self.deps.clone();
                tokio::spawn(async move {
                    if placed {
                        wait_for_owner(&deps, &agent_id, OWNER_WAIT).await;
                    }
                    let _ = resp.send(AgentCommandResult::Ok(summary));
                });
            }
            AgentCommand::HealthCheck { resp } => {
                let deps = self.deps.clone();
                tokio::spawn(async move {
                    let agents = deps.storage.list_agents().await.unwrap_or_default();
                    let mut statuses = Vec::with_capacity(agents.len());
                    for (agent_id, _) in agents {
                        if let Some(status) = vizier_core::agents::views::read_health(&deps, &agent_id).await {
                            statuses.push(status);
                        }
                    }
                    let _ = resp.send(statuses);
                });
            }
            command => {
                let agent_id = command.agent_id().to_string();
                let is_delete = matches!(command, AgentCommand::Delete { .. });
                let (deps, deleted) = (self.deps.clone(), deleted.clone());
                tokio::spawn(async move {
                    // An agent nobody holds drops the command's slot: the sender reads the
                    // failure rather than a wrong answer.
                    if let Err(error) = deps.transport.send_agent_command_to(&agent_id, command, FORWARD_TIMEOUT).await {
                        tracing::warn!(agent_id, "could not forward a command to the agent's owner: {error:#}");
                    }
                    if is_delete {
                        let _ = deleted.send(agent_id);
                    }
                });
            }
        }
    }

    /// Store a new agent. Its build happens on the worker that takes it; a config that cannot
    /// start shows there as a failed agent.
    async fn create(&self, agent_id: &str, config: &AgentConfig) -> AgentCommandResult {
        if Subject::parse(Subject::agent_cmd(agent_id).as_str()).is_err() {
            return AgentCommandResult::Error(format!("'{agent_id}' cannot be an agent id"));
        }
        match self.deps.storage.get_agent(agent_id).await {
            Ok(Some(_)) => return AgentCommandResult::Error(format!("agent '{agent_id}' already exists")),
            Ok(None) => {}
            Err(error) => return AgentCommandResult::Error(format!("failed to read agent '{agent_id}': {error}")),
        }
        if let Err(error) = self.deps.storage.create_agent(agent_id, config).await {
            return AgentCommandResult::Error(format!("failed to persist agent: {error}"));
        }
        let owner_username = match &config.owner_id {
            Some(owner) => self.deps.storage.get_user_by_id(owner).await.ok().flatten().map(|u| u.username),
            None => None,
        };
        AgentCommandResult::Ok(AgentSummary {
            agent_id: agent_id.to_string(),
            name: config.name.clone(),
            description: config.description.clone(),
            avatar_url: config.avatar_url.clone(),
            profile: config.profile.clone(),
            owner_username,
            owner_id: config.owner_id.clone(),
            shared_to: config.shared_to.iter().map(|s| s.user_id.clone()).collect(),
        })
    }
}

/// What the leader knows while it leads under one token.
struct Book {
    token: FencingToken,
    placements: BTreeMap<String, PlacementRecord>,
    /// Whether the records earlier leaders wrote have been read.
    loaded: bool,
    /// Set when a worker joins; cleared once loads differ by at most one.
    rebalance: bool,
}

async fn fleet_command(commands: &mut Option<AgentCommands>) -> Option<AgentCommand> {
    match commands {
        Some(commands) => commands.recv().await,
        None => std::future::pending().await,
    }
}

/// Until the agent's owner answers on `agent.{id}.cmd`, or `within` passes.
async fn wait_for_owner(deps: &VizierDependencies, agent_id: &str, within: Duration) {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        let (resp, answer) = tokio::sync::oneshot::channel();
        let asked = deps
            .transport
            .send_agent_command_to(
                agent_id,
                AgentCommand::AgentHealth { agent_id: agent_id.to_string(), resp },
                Duration::from_secs(1),
            )
            .await;
        if asked.is_ok() && answer.await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tracing::warn!(agent_id, "the new agent's owner did not answer in time; it runs once taken");
}
