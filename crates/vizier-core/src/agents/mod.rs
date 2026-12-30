use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::agents::supervisor::{
    AgentStatus, BuiltAgent, CurrentAgent, SharedStatus, StopMode, Supervisor,
};
use crate::constant::CORE_MD;
use crate::dependencies::VizierDependencies;
use crate::runtime::LOCAL_NODE;
use crate::schema::{
    AgentCommand, AgentCommandResult, AgentConfig, AgentHealthStatus, AgentId, AgentSummary,
    IntegrationChanged, RevisionOrigin, RevisionTrigger,
};
use crate::storage::agent::AgentStorage;
use crate::storage::fence::{Fence, FenceStorage, Scope};
use crate::storage::integration::IntegrationStorage;
use crate::storage::user::UserStorage;
use crate::transport::VizierRequestEnvelope;
use crate::utils::agent_workspace;
use std::sync::Arc;

pub mod agent;
pub mod asker;
pub mod client;
pub mod delivery;
pub mod detached;
pub mod handoff;
pub mod hook;
pub mod mcp;
pub mod memory_ops;
pub mod placement;
pub mod views;
pub mod process;
pub mod shell;
pub mod steer;
pub mod skill;
pub mod subagents;
pub mod steps;
pub mod supervisor;
pub mod tools;

/// How long an update waits for the old agent to stop before aborting it.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);


/// The supervisor's backoff (2 s doubling to 5 min), which an incomplete recovery pass follows too.
const RECOVERY_RETRY_FIRST: Duration = Duration::from_secs(2);
const RECOVERY_RETRY_MAX: Duration = Duration::from_secs(300);

/// How often the host refreshes the published health views. A view is good for ten
/// seconds, so it is refreshed well inside that.
const VIEW_REFRESH: Duration = Duration::from_secs(5);

/// How often the host republishes what its agents can call, inside the hour that view is good
/// for, so an idle agent is still checked against an app's requirements.
const NAMES_REFRESH: Duration = Duration::from_millis(
    crate::agents::views::TOOL_NAMES_TTL_MS as u64 / 2,
);

/// Where a command came from: the fleet-wide subject, or one agent's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scoped {
    /// `agents.cmd`: the fleet-wide commands, the create among them.
    Fleet,
    /// `agent.{id}.cmd`: a command about one agent, which this host must hold.
    Agent,
}

/// What an [`AgentHostHandle`] asks of the running host. Handled on the host's command loop, so
/// a take or release never races a command about the same agent.
enum HostRequest {
    Take {
        agent_id: AgentId,
        lease: Option<vizier_schema::FencingToken>,
        resp: oneshot::Sender<Result<()>>,
    },
    Release {
        agent_id: AgentId,
        resp: oneshot::Sender<Result<()>>,
    },
    Held {
        resp: oneshot::Sender<Vec<AgentId>>,
    },
    /// Start draining an agent; answers with what to wait on, `None` when it is not held.
    Drain {
        agent_id: AgentId,
        resp: oneshot::Sender<Option<watch::Receiver<usize>>>,
    },
}

/// How a drained agent was let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainOutcome {
    /// No turn was running any more: nothing was cut short.
    Finished,
    /// The deadline passed with turns running; they stopped and the next owner resumes them.
    Deadline,
}

/// Drives a running [`AgentHost`] from outside: a Fleet worker takes and releases agents as
/// placement and its leases decide. Cloneable; every clone talks to the same host.
#[derive(Clone)]
pub struct AgentHostHandle {
    tx: mpsc::UnboundedSender<HostRequest>,
}

impl std::fmt::Debug for AgentHostHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AgentHostHandle")
    }
}

impl AgentHostHandle {
    async fn ask<T>(&self, request: impl FnOnce(oneshot::Sender<T>) -> HostRequest) -> Result<T> {
        let (resp, answer) = oneshot::channel();
        self.tx
            .send(request(resp))
            .map_err(|_| anyhow::anyhow!("the agent host is not running"))?;
        answer
            .await
            .map_err(|_| anyhow::anyhow!("the agent host stopped before answering"))
    }

    /// Start holding a stored agent: claim its scope (under `lease`, the bus fencing token of the
    /// agent's lease, in a cluster), recover what its previous owner left, and run it. Holding it
    /// already is not an error.
    pub async fn take(
        &self,
        agent_id: AgentId,
        lease: Option<vizier_schema::FencingToken>,
    ) -> Result<()> {
        self.ask(|resp| HostRequest::Take { agent_id, lease, resp }).await?
    }

    /// Stop holding an agent. Its running turns end without being resumed here; the next owner
    /// resumes them.
    pub async fn release(&self, agent_id: AgentId) -> Result<()> {
        self.ask(|resp| HostRequest::Release { agent_id, resp }).await?
    }

    /// The agents the host holds now, sorted.
    pub async fn held(&self) -> Result<Vec<AgentId>> {
        self.ask(|resp| HostRequest::Held { resp }).await
    }

    /// Let an agent go once the turns it is running end, or `deadline` passes: it starts no new
    /// turn meanwhile, and what is queued waits for the next owner. Then it is released as by
    /// [`Self::release`]. A release asked for meanwhile happens at once and ends the wait.
    pub async fn drain(&self, agent_id: AgentId, deadline: Duration) -> Result<DrainOutcome> {
        let running = self.ask(|resp| HostRequest::Drain { agent_id: agent_id.clone(), resp }).await?;
        let outcome = match running {
            None => DrainOutcome::Finished,
            Some(mut running) => match tokio::time::timeout(deadline, running.wait_for(|turns| *turns == 0)).await {
                // Ended, or the process is gone: either way nothing runs any more.
                Ok(_) => DrainOutcome::Finished,
                Err(_) => DrainOutcome::Deadline,
            },
        };
        self.release(agent_id).await?;
        Ok(outcome)
    }
}

fn not_running() -> crate::schema::SpeechFailure {
    crate::schema::SpeechFailure::Failed("the agent is still starting; try again in a moment".into())
}

/// The next `agents.cmd` command; never resolves on a host that does not serve them.
async fn fleet_command(commands: &mut Option<crate::transport::AgentCommands>) -> Option<AgentCommand> {
    match commands {
        Some(commands) => commands.recv().await,
        None => std::future::pending().await,
    }
}

/// One agent's supervisor. Every agent in storage has one, whether it is running, starting
/// or failed, so update and delete always find it (#42).
struct AgentProcess {
    handle: JoinHandle<()>,
    shutdown: watch::Sender<bool>,
    /// Set before a stop that is not a replacement: a replacement instance (update, restart)
    /// resumes the turns this one was running, a delete or a hand-over does not.
    stop_mode: StopMode,
    status: SharedStatus,
    current: CurrentAgent,
    /// The agent's request channel, registered once and handed from one supervisor to the
    /// next across updates, so nothing sent during a swap is lost (#43).
    recv: crate::transport::Inbox,
}

impl AgentProcess {
    /// Ask the supervisor to stop, and wait for it to, up to `STOP_TIMEOUT`.
    async fn stop(self, agent_id: &str) {
        let _ = self.shutdown.send(true);
        let abort = self.handle.abort_handle();
        if tokio::time::timeout(STOP_TIMEOUT, self.handle)
            .await
            .is_err()
        {
            tracing::warn!(agent_id, "agent did not stop in time, aborting it");
            abort.abort();
        }
    }
}

/// A create or update whose new config is being built, off the command loop.
struct PendingBuild {
    agent_id: AgentId,
    config: AgentConfig,
    kind: BuildKind,
    built: Result<BuiltAgent>,
    resp: oneshot::Sender<AgentCommandResult>,
}

#[derive(Clone, Copy)]
enum BuildKind {
    Create,
    Update,
}

/// The agent host: it builds and runs **only** the agents it was told to hold.
///
/// Which agents those are is placement's decision, not the host's.
/// The host keeps the
/// supervisors, the running instances, the builds and the resumption of pending turns.
pub struct AgentHost {
    deps: VizierDependencies,
    /// Commands from `agents.cmd`, subscribed before this struct exists so none is missed.
    /// `None` on a cluster worker: the fleet-wide creates belong to the control leader there,
    /// and a second subscriber would answer them too.
    commands: Option<crate::transport::AgentCommands>,
    processes: HashMap<AgentId, AgentProcess>,
    /// Builds run as their own tasks, so one slow build (an Ollama pull, an embedder) does
    /// not hold up every other agent's commands and health checks (#52).
    builds: JoinSet<PendingBuild>,
    /// Agents with a build in flight. Other creates, updates and deletes of them are
    /// refused until it finishes, so two swaps of one agent never race.
    building: HashSet<AgentId>,
    /// The agents this host holds, and the subscription that carries their commands. A
    /// command reaches exactly one handler because only the owner subscribes to
    /// `agent.{id}.cmd`.
    scoped: HashMap<AgentId, JoinHandle<()>>,
    /// Where the scoped subscriptions hand the commands they read.
    scoped_tx: mpsc::UnboundedSender<AgentCommand>,
    /// The commands the scoped subscriptions read, handled on the command loop like the
    /// fleet-wide ones.
    scoped_rx: mpsc::UnboundedReceiver<AgentCommand>,
    /// The node this host claims its agents under.
    node: String,
    /// Where each agent's ownership watcher reports that a newer owner has taken it.
    lost_tx: mpsc::UnboundedSender<AgentId>,
    lost_rx: mpsc::UnboundedReceiver<AgentId>,
    /// The tasks tied to a held agent: its ownership watcher and any recovery retry. Aborted when
    /// the agent is released.
    owned_tasks: HashMap<AgentId, Vec<JoinHandle<()>>>,
    /// What [`AgentHostHandle`]s ask, read on the command loop.
    requests_tx: mpsc::UnboundedSender<HostRequest>,
    requests_rx: mpsc::UnboundedReceiver<HostRequest>,
}

impl AgentHost {
    /// Start the host with the agents it is told to hold.
    ///
    /// The host never reads the agent list itself: `held` is placement's answer. Each
    /// agent's *configuration* is read from storage, which is stored state and not the
    /// running agent's state.
    pub async fn new(deps: VizierDependencies, held: Vec<AgentId>) -> Result<Self> {
        Self::with_node(deps, held, LOCAL_NODE).await
    }

    /// [`Self::new`] for a host that claims its agents under `node` (a Fleet worker's id).
    pub async fn with_node(
        deps: VizierDependencies,
        held: Vec<AgentId>,
        node: impl Into<String>,
    ) -> Result<Self> {
        let commands = deps.transport.serve_agent_commands().await?;
        Self::build(deps, held, node.into(), Some(commands)).await
    }

    /// A cluster worker's host: it answers only for the agents it holds, on their own subjects,
    /// and leaves `agents.cmd` to the control leader.
    pub async fn placed(
        deps: VizierDependencies,
        held: Vec<AgentId>,
        node: impl Into<String>,
    ) -> Result<Self> {
        Self::build(deps, held, node.into(), None).await
    }

    async fn build(
        deps: VizierDependencies,
        held: Vec<AgentId>,
        node: String,
        commands: Option<crate::transport::AgentCommands>,
    ) -> Result<Self> {
        let (scoped_tx, scoped_rx) = mpsc::unbounded_channel();
        let (lost_tx, lost_rx) = mpsc::unbounded_channel();
        let (requests_tx, requests_rx) = mpsc::unbounded_channel();
        let mut agents = Self {
            deps,
            commands,
            processes: HashMap::new(),
            builds: JoinSet::new(),
            building: HashSet::new(),
            scoped: HashMap::new(),
            scoped_tx,
            scoped_rx,
            node,
            lost_tx,
            lost_rx,
            owned_tasks: HashMap::new(),
            requests_tx,
            requests_rx,
        };

        for agent_id in held {
            let Some(config) = agents.deps.storage.get_agent(&agent_id).await? else {
                // Placed but not stored: nothing to run.
                tracing::warn!(agent_id = %agent_id, "the placement named an agent that is not stored");
                continue;
            };
            agents.take(agent_id, config).await?;
        }

        Ok(agents)
    }

    /// Take an agent on: subscribe to its subjects, register its request channel, claim its
    /// ownership scope, recover what the previous owner left (re-sending its pending turns), and
    /// start it.
    pub async fn take(&mut self, agent_id: AgentId, config: AgentConfig) -> Result<()> {
        self.take_leased(agent_id, config, None).await
    }

    /// [`Self::take`] under `lease`, the fencing token of the agent's bus lease: the claim is
    /// refused if a newer lease already claimed the agent.
    pub async fn take_leased(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        lease: Option<vizier_schema::FencingToken>,
    ) -> Result<()> {
        tracing::info!("starting agent: {}", agent_id);
        let recv = self.deps.transport.register_agent(agent_id.clone()).await;
        self.subscribe_scoped(&agent_id).await?;
        let fence = match self.claim(&agent_id, lease).await {
            Ok(fence) => fence,
            Err(e) => {
                // Not ours to run: leave its channel and commands to whoever owns it.
                self.release_scoped(&agent_id);
                self.deps.transport.unregister_agent(&agent_id).await;
                return Err(e);
            }
        };
        let recovered = crate::recovery::recover_agent(&self.deps, &agent_id, &fence).await;
        if !recovered.complete {
            self.retry_recovery(&agent_id, fence);
        }
        self.start(agent_id.clone(), config, recv, None);
        self.publish_health(&agent_id);
        Ok(())
    }

    /// Claim `agent:{id}` for this host (single node: no lease, so it always succeeds) and watch
    /// for the claim being superseded, which releases the agent (contract rule 6).
    async fn claim(
        &mut self,
        agent_id: &AgentId,
        lease: Option<vizier_schema::FencingToken>,
    ) -> Result<Fence> {
        let scope = Scope::Agent(agent_id.clone());
        let fence = self
            .deps
            .storage
            .claim(&scope, &self.node, lease)
            .await
            .map_err(|e| anyhow::anyhow!("could not claim agent '{agent_id}': {e:#}"))?;
        let mut lost = self.deps.storage.ownership_lost(&scope);
        let (tx, id) = (self.lost_tx.clone(), agent_id.clone());
        let watcher = tokio::spawn(async move {
            loop {
                if *lost.borrow() {
                    let _ = tx.send(id);
                    return;
                }
                if lost.changed().await.is_err() {
                    return;
                }
            }
        });
        self.owned_tasks
            .entry(agent_id.clone())
            .or_default()
            .push(watcher);
        Ok(fence)
    }

    /// An incomplete recovery pass is repeated in the background with the supervisor's backoff,
    /// until it is complete. A repeat does nothing twice.
    fn retry_recovery(&mut self, agent_id: &AgentId, fence: Fence) {
        let (deps, id) = (self.deps.clone(), agent_id.clone());
        let retry = tokio::spawn(async move {
            let mut delay = RECOVERY_RETRY_FIRST;
            loop {
                tokio::time::sleep(delay).await;
                if crate::recovery::recover_agent(&deps, &id, &fence).await.complete {
                    return;
                }
                delay = (delay * 2).min(RECOVERY_RETRY_MAX);
            }
        });
        self.owned_tasks
            .entry(agent_id.clone())
            .or_default()
            .push(retry);
    }

    /// Publish an agent's health view, so a gateway can read it without asking the owner.
    fn publish_health(&self, agent_id: &AgentId) {
        let Some((id, process)) = self.processes.get_key_value(agent_id) else {
            return;
        };
        let status = AgentStatus::health(
            &process.status,
            &self.deps.channel_board,
            &self.deps.sso_failures,
            id,
        );
        crate::agents::views::publish_health(&self.deps, id, &status);
    }

    /// Let an agent go to another node. Its running turns stop without being resumed or closed
    /// here, and its scripts and consultations are kept: the next owner's recovery picks them up.
    pub async fn release(&mut self, agent_id: &AgentId) -> Result<()> {
        for task in self.owned_tasks.remove(agent_id).unwrap_or_default() {
            task.abort();
        }
        self.release_scoped(agent_id);
        self.deps.transport.unregister_agent(agent_id).await;
        if let Some(process) = self.processes.remove(agent_id) {
            process.stop_mode.hand_over();
            process.stop(agent_id).await;
        }
        Ok(())
    }

    /// A handle for taking and releasing agents while [`Self::run`] runs.
    pub fn handle(&self) -> AgentHostHandle {
        AgentHostHandle { tx: self.requests_tx.clone() }
    }

    async fn handle_request(&mut self, request: HostRequest) {
        match request {
            HostRequest::Take { agent_id, lease, resp } => {
                let result = if self.processes.contains_key(&agent_id) {
                    Ok(())
                } else {
                    match self.deps.storage.get_agent(&agent_id).await {
                        Ok(Some(config)) => self.take_leased(agent_id, config, lease).await,
                        Ok(None) => Err(anyhow::anyhow!("agent '{agent_id}' is not stored")),
                        Err(e) => Err(e),
                    }
                };
                let _ = resp.send(result);
            }
            HostRequest::Release { agent_id, resp } => {
                let _ = resp.send(self.release(&agent_id).await);
            }
            HostRequest::Held { resp } => {
                let mut held: Vec<AgentId> = self.processes.keys().cloned().collect();
                held.sort();
                let _ = resp.send(held);
            }
            HostRequest::Drain { agent_id, resp } => {
                let running = self.processes.get(&agent_id).map(|process| {
                    process.stop_mode.start_draining();
                    process.stop_mode.running()
                });
                let _ = resp.send(running);
            }
        }
    }

    /// Subscribe to one agent's commands, so the seam can reach it.
    ///
    /// Only the agent's owner subscribes to its subject, so a command reaches exactly one
    /// handler: the bus delivers at most once, so a command a non-owner consumed would be
    /// lost. An agent this host does not hold has no subscription, so a command for it is
    /// answered by nobody - the *no owner* answer, at once.
    async fn subscribe_scoped(&mut self, agent_id: &AgentId) -> Result<()> {
        if self.scoped.contains_key(agent_id) {
            return Ok(());
        }
        let mut commands = self.deps.transport.serve_agent_commands_for(agent_id).await?;
        let tx = self.scoped_tx.clone();
        let handle = tokio::spawn(async move {
            while let Some(cmd) = commands.recv().await {
                if tx.send(cmd).is_err() {
                    break;
                }
            }
        });
        self.scoped.insert(agent_id.clone(), handle);
        Ok(())
    }

    /// Stop answering commands for an agent this host no longer holds.
    fn release_scoped(&mut self, agent_id: &AgentId) {
        if let Some(handle) = self.scoped.remove(agent_id) {
            handle.abort();
        }
    }

    /// Spawn a supervisor for the agent on an already-registered request channel.
    fn start(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        recv: crate::transport::Inbox,
        prebuilt: Option<BuiltAgent>,
    ) {
        let (shutdown, shutdown_rx) = watch::channel(false);
        let status = SharedStatus::default();
        let current = CurrentAgent::default();
        let stop_mode = StopMode::default();
        let supervisor = Supervisor {
            stop_mode: stop_mode.clone(),
            current: current.clone(),
            agent_id: agent_id.clone(),
            deps: self.deps.clone(),
            config,
            recv: recv.clone(),
            shutdown_rx,
            status: status.clone(),
        };
        let handle = tokio::spawn(supervisor.run(prebuilt));
        self.processes.insert(
            agent_id,
            AgentProcess {
                handle,
                shutdown,
                stop_mode,
                status,
                current,
                recv,
            },
        );
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut integration_changes = self.deps.transport.subscribe_integration_changes();
        // A published view is good for ten seconds, so the host refreshes them before that.
        // Without the refresh an idle agent's
        // view would expire and the WebUI would show it as unknown.
        let mut refresh = tokio::time::interval(VIEW_REFRESH);
        refresh.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        refresh.tick().await;
        let mut names_due = tokio::time::Instant::now() + NAMES_REFRESH;
        loop {
            tokio::select! {
                _ = refresh.tick() => {
                    let ids: Vec<AgentId> = self.processes.keys().cloned().collect();
                    for agent_id in &ids {
                        self.publish_health(agent_id);
                    }
                    if tokio::time::Instant::now() >= names_due {
                        names_due += NAMES_REFRESH;
                        for agent in ids.iter().filter_map(|id| self.current(id)) {
                            tokio::spawn(async move { agent.publish_tool_names().await });
                        }
                    }
                }
                // A newer owner claimed an agent this host holds: stop it here, and let the new
                // owner resume its turns (specs/057 contract rule 6).
                Some(agent_id) = self.lost_rx.recv() => {
                    if self.processes.contains_key(&agent_id) {
                        tracing::warn!(agent_id = %agent_id, "ownership moved to another node; released");
                        let _ = self.release(&agent_id).await;
                    }
                }
                Some(request) = self.requests_rx.recv() => self.handle_request(request).await,
                cmd = fleet_command(&mut self.commands) => match cmd {
                    Some(cmd) => self.handle_command(cmd, Scoped::Fleet).await,
                    None => return Err(anyhow::anyhow!("the agent command channel closed")),
                },
                // The commands of the agents this host holds, read on `agent.{id}.cmd`.
                cmd = self.scoped_rx.recv() => match cmd {
                    Some(cmd) => self.handle_command(cmd, Scoped::Agent).await,
                    None => return Err(anyhow::anyhow!("the agent command channel closed")),
                },
                change = integration_changes.recv() => match change {
                    Ok(change) => {
                        for agent_id in &change.agents {
                            self.refresh_integrations(agent_id);
                        }
                    }
                    // Missed some: every running agent re-reads its integrations.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let ids: Vec<AgentId> = self.processes.keys().cloned().collect();
                        for agent_id in &ids {
                            self.refresh_integrations(agent_id);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        integration_changes = self.deps.transport.subscribe_integration_changes();
                    }
                },
                Some(done) = self.builds.join_next(), if !self.builds.is_empty() => match done {
                    Ok(done) => self.finish_build(done).await,
                    // `start_build` catches a panicking build, so only an abort lands here.
                    Err(e) => tracing::error!("agent build task ended: {e}"),
                },
            }
        }
    }

    async fn handle_command(&mut self, cmd: AgentCommand, scoped: Scoped) {
        if scoped == Scoped::Agent {
            // A command about one agent reaches only the host that holds it. An agent this
            // host does not hold is not its to act on: the slot is dropped, so the caller
            // reads the *owner lost* failure rather than a wrong answer.
            let agent_id = cmd.agent_id().to_string();
            if !self.processes.contains_key(&agent_id) {
                tracing::warn!(agent_id, "refusing a command for an agent this host does not hold");
                return;
            }
        }
        match cmd {
            AgentCommand::Create {
                agent_id,
                config,
                resp,
            } => self.handle_create(agent_id, config, resp).await,
            AgentCommand::Update {
                agent_id,
                config,
                resp,
            } => self.handle_update(agent_id, config, resp).await,
            AgentCommand::Delete {
                agent_id,
                delete_workspace,
                resp,
            } => {
                let result = self.handle_delete(&agent_id, delete_workspace).await;
                let _ = resp.send(result);
            }
            AgentCommand::Restart { agent_id, resp } => {
                let result = self.handle_restart(agent_id).await;
                let _ = resp.send(result);
            }
            AgentCommand::HealthCheck { resp } => {
                let statuses: Vec<AgentHealthStatus> = self
                    .processes
                    .iter()
                    .map(|(id, process)| {
                        AgentStatus::health(
                            &process.status,
                            &self.deps.channel_board,
                            &self.deps.sso_failures,
                            id,
                        )
                    })
                    .collect();
                let _ = resp.send(statuses);
            }
            AgentCommand::AgentHealth { agent_id, resp } => {
                // One agent's health. An agent this host does not hold has no answer: the
                // slot is dropped and the caller reads the *owner lost* failure.
                let status = self.processes.get(&agent_id).map(|process| {
                    AgentStatus::health(
                        &process.status,
                        &self.deps.channel_board,
                        &self.deps.sso_failures,
                        &agent_id,
                    )
                });
                if let Some(status) = status {
                    let _ = resp.send(status);
                }
            }
            AgentCommand::RefreshIntegrations { agent_id } => self.refresh_integrations(&agent_id),
            AgentCommand::RunCheck { agent_id, check, resp } => match self.current(&agent_id) {
                // Off the command loop: a check runs a script.
                Some(agent) => {
                    tokio::spawn(async move {
                        let _ = resp.send(agent.run_check(check).await);
                    });
                }
                None => {
                    let _ = resp.send(crate::schema::trigger::CheckOutcome::unavailable("the agent is not running"));
                }
            },
            // Both off the command loop, and beside whatever turn is running.
            AgentCommand::Transcribe { agent_id, session, recording, resp } => match self.current(&agent_id) {
                Some(agent) => {
                    tokio::spawn(async move {
                        let _ = resp.send(agent.hear(session, &recording).await);
                    });
                }
                None => {
                    let _ = resp.send(Err(not_running()));
                }
            },
            AgentCommand::Speak { agent_id, session, text, resp } => match self.current(&agent_id) {
                Some(agent) => {
                    tokio::spawn(async move {
                        let _ = resp.send(agent.say(session, &text).await);
                    });
                }
                None => {
                    let _ = resp.send(Err(not_running()));
                }
            },
            AgentCommand::IntegrationStatus { agent_id, resp } => match self.current(&agent_id) {
                // Off the command loop: it reads storage.
                Some(agent) => {
                    tokio::spawn(async move {
                        let _ = resp.send(agent.integration_status().await);
                    });
                }
                None => {
                    let _ = resp.send(Default::default());
                }
            },
        }
    }

    /// The agent's running instance, if it has one.
    fn current(&self, agent_id: &str) -> Option<std::sync::Arc<agent::VizierAgent>> {
        self.processes
            .get(agent_id)?
            .current
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Rebuild a running agent's integration tools, as its own task so the command loop
    /// never waits on it. An agent that isn't running reads storage when it is next built.
    fn refresh_integrations(&self, agent_id: &str) {
        if let Some(agent) = self.current(agent_id) {
            tokio::spawn(async move { agent.refresh_integrations().await });
        }
    }

    fn busy(agent_id: &str) -> AgentCommandResult {
        AgentCommandResult::Error(format!(
            "agent '{agent_id}' is still being created or updated; try again once that finishes"
        ))
    }

    /// Build the config as its own task; `finish_build` picks up the result.
    fn start_build(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        kind: BuildKind,
        resp: oneshot::Sender<AgentCommandResult>,
    ) {
        self.building.insert(agent_id.clone());
        let deps = self.deps.clone();
        self.builds.spawn(async move {
            // Its own task, so a panicking build is an error for this one command.
            let build = tokio::spawn({
                let (deps, agent_id, config) = (deps.clone(), agent_id.clone(), config.clone());
                async move { BuiltAgent::build(&deps, &agent_id, &config).await }
            });
            let built = match build.await {
                Ok(built) => built,
                Err(e) => Err(anyhow::anyhow!("building the agent panicked: {e}")),
            };
            PendingBuild {
                agent_id,
                config,
                kind,
                built,
                resp,
            }
        });
    }

    async fn finish_build(&mut self, done: PendingBuild) {
        let PendingBuild {
            agent_id,
            config,
            kind,
            built,
            resp,
        } = done;
        self.building.remove(&agent_id);
        let result = match (kind, built) {
            (BuildKind::Create, Err(e)) => {
                AgentCommandResult::Error(format!("failed to start agent: {e:#}"))
            }
            (BuildKind::Update, Err(e)) => AgentCommandResult::Error(format!(
                "the new config failed to start, so the agent keeps its previous one: {e:#}"
            )),
            (BuildKind::Create, Ok(built)) => self.finish_create(agent_id, config, built).await,
            (BuildKind::Update, Ok(built)) => self.finish_update(agent_id, config, built).await,
        };
        let _ = resp.send(result);
    }

    async fn summary(&self, agent_id: &str, config: &AgentConfig) -> AgentSummary {
        let owner_username = if let Some(ref owner_id) = config.owner_id {
            self.deps
                .storage
                .get_user_by_id(owner_id)
                .await
                .ok()
                .flatten()
                .map(|u| u.username)
        } else {
            None
        };
        AgentSummary {
            agent_id: agent_id.to_string(),
            name: config.name.clone(),
            description: config.description.clone(),
            avatar_url: config.avatar_url.clone(),
            profile: config.profile.clone(),
            owner_username,
            owner_id: config.owner_id.clone(),
            shared_to: config.shared_to.iter().map(|s| s.user_id.clone()).collect(),
            stopped_work: crate::model_access::stopped_work(&self.deps.storage, agent_id, config)
                .await,
        }
    }

    async fn exists(&self, agent_id: &str) -> bool {
        self.processes.contains_key(agent_id)
            || self
                .deps
                .storage
                .get_agent(agent_id)
                .await
                .ok()
                .flatten()
                .is_some()
    }

    /// Built before it is persisted, so a config that can't start is refused rather than
    /// stored as an agent that never runs.
    async fn handle_create(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        resp: oneshot::Sender<AgentCommandResult>,
    ) {
        if self.building.contains(&agent_id) {
            let _ = resp.send(Self::busy(&agent_id));
            return;
        }
        if self.exists(&agent_id).await {
            let _ = resp.send(AgentCommandResult::Error(format!(
                "agent '{}' already exists",
                agent_id
            )));
            return;
        }
        self.start_build(agent_id, config, BuildKind::Create, resp);
    }

    async fn finish_create(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        built: BuiltAgent,
    ) -> AgentCommandResult {
        if let Err(e) = self.deps.storage.create_agent(&agent_id, &config).await {
            return AgentCommandResult::Error(format!("failed to persist agent: {}", e));
        }

        // A new agent's identity is seeded as the memory document `core/soul` when it starts.
        // Writing the legacy `agent_core` row here would
        // give every new agent a "carried over from the identity record" provenance line
        // describing a record that never held anything of its own.

        // No addon is seeded here: a new agent starts with no integrations and the Office
        // addon is installed from its Addons page like any other.

        let recv = self.deps.transport.register_agent(agent_id.clone()).await;
        // The new agent is held from here on, so its own command subject is answered by
        // this host.
        if let Err(e) = self.subscribe_scoped(&agent_id).await {
            return AgentCommandResult::Error(format!(
                "failed to answer commands for agent '{}': {e}",
                agent_id
            ));
        }
        // A new agent has nothing to recover, but it is owned like any other.
        if let Err(e) = self.claim(&agent_id, None).await {
            return AgentCommandResult::Error(format!("{e:#}"));
        }
        // Without a starting point now, the next restart would give it one after its chats.
        let now = crate::time::now();
        if let Err(e) = crate::learning::run::start_from(&self.deps.storage, &agent_id, now).await {
            tracing::warn!(%agent_id, "could not record when the agent started learning: {e}");
        }
        let summary = self.summary(&agent_id, &config).await;
        self.start(agent_id.clone(), config, recv, Some(built));
        // Reads the integrations left behind by an earlier agent of the same id: the process
        // did not exist yet when any such change was announced.
        self.refresh_integrations(&agent_id);
        AgentCommandResult::Ok(summary)
    }

    /// Build the new config first and swap only once it has started: a config that can't
    /// start is refused and the agent keeps running as it was (#43). Requests sent during
    /// the swap wait in the agent's channel, which the new supervisor inherits.
    async fn handle_update(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        resp: oneshot::Sender<AgentCommandResult>,
    ) {
        if self.building.contains(&agent_id) {
            let _ = resp.send(Self::busy(&agent_id));
            return;
        }
        if !self.exists(&agent_id).await {
            let _ = resp.send(AgentCommandResult::Error(format!(
                "agent '{}' not found",
                agent_id
            )));
            return;
        }
        self.start_build(agent_id, config, BuildKind::Update, resp);
    }

    async fn finish_update(
        &mut self,
        agent_id: AgentId,
        config: AgentConfig,
        built: BuiltAgent,
    ) -> AgentCommandResult {
        if let Err(e) = self.deps.storage.update_agent(&agent_id, &config).await {
            return AgentCommandResult::Error(format!("failed to persist agent: {}", e));
        }

        let recv = match self.processes.remove(&agent_id) {
            Some(old) => {
                let recv = old.recv.clone();
                old.stop(&agent_id).await;
                recv
            }
            None => self.deps.transport.register_agent(agent_id.clone()).await,
        };

        let summary = self.summary(&agent_id, &config).await;
        self.start(agent_id, config, recv, Some(built));
        AgentCommandResult::Ok(summary)
    }

    /// The supervisor builds from the stored config; a build that fails is retried with
    /// backoff and shows as `Failed`, like at boot.
    async fn handle_restart(&mut self, agent_id: AgentId) -> AgentCommandResult {
        if self.building.contains(&agent_id) {
            return Self::busy(&agent_id);
        }
        // A restart covers new credentials and clears every model pause on this node.
        self.deps.model_pauses.clear();
        let config = match self.deps.storage.get_agent(&agent_id).await {
            Ok(Some(config)) => config,
            Ok(None) => return AgentCommandResult::Error(format!("agent '{agent_id}' not found")),
            Err(e) => return AgentCommandResult::Error(e.to_string()),
        };
        let recv = match self.processes.remove(&agent_id) {
            Some(old) => {
                let recv = old.recv.clone();
                old.stop(&agent_id).await;
                recv
            }
            None => self.deps.transport.register_agent(agent_id.clone()).await,
        };
        let summary = self.summary(&agent_id, &config).await;
        self.start(agent_id, config, recv, None);
        AgentCommandResult::Ok(summary)
    }

    /// Works for an agent in any state, and for one that exists only in storage.
    async fn handle_delete(
        &mut self,
        agent_id: &str,
        delete_workspace: bool,
    ) -> AgentCommandResult {
        if self.building.contains(agent_id) {
            return Self::busy(agent_id);
        }
        if !self.exists(agent_id).await {
            return AgentCommandResult::Error(format!("agent '{}' not found", agent_id));
        }

        // Read before the delete drops the attachments, so the bots it had can be stopped.
        let attached = self
            .deps
            .storage
            .list_agent_integrations(agent_id)
            .await
            .unwrap_or_default();
        // Collect the transient files before the storage delete drops their rows, so their
        // blobs can be removed afterwards.
        let files = self
            .deps
            .session_files
            .files_for_agent(agent_id)
            .await
            .unwrap_or_default();
        // The instance stops *before* its rows are deleted: stopping seals open tool calls,
        // tells senders their turn stopped and settles workers, all of which write history. Run
        // after the delete, those writes outlived the agent (a deleted agent's conversations
        // came back). The fence is still held here, so those writes are allowed.
        //
        // Marked before the inbox closes: a closed inbox ends the request loop at once, and a
        // loop that ended before the mark took the update/restart teardown (consultations of
        // this agent never stopped, its detached scripts interrupted instead of forgotten).
        if let Some(process) = self.processes.get(agent_id) {
            process.stop_mode.delete();
        }
        self.deps
            .transport
            .unregister_agent(&agent_id.to_string())
            .await;
        // The agent is going, so nothing answers its command subject any more.
        self.release_scoped(&agent_id.to_string());
        match self.processes.remove(agent_id) {
            Some(process) => process.stop(agent_id).await,
            // No instance ran its delete teardown, so forget its scripts and workers here.
            None => {
                self.deps.detached.delete_agent(agent_id).await;
                let elsewhere = self.deps.subagents.delete_agent(agent_id).await;
                crate::agents::subagents::delete_worker_conversations(
                    &self.deps.session_files,
                    elsewhere,
                )
                .await;
            }
        }

        if let Err(e) = self.deps.storage.delete_agent(agent_id).await {
            // Nothing was deleted (one transaction): bring the agent back up as it was.
            tracing::error!(agent_id, "failed to delete agent: {e}");
            if let Ok(Some(config)) = self.deps.storage.get_agent(agent_id).await {
                let recv = self
                    .deps
                    .transport
                    .register_agent(agent_id.to_string())
                    .await;
                self.start(agent_id.to_string(), config, recv, None);
            }
            return AgentCommandResult::Error(format!("failed to delete agent: {}", e));
        }
        self.deps.session_files.delete_blobs(&files).await;
        self.deps.artifacts.delete_agent_files(agent_id).await;
        self.deps.ui_pages.delete_agent_blobs(agent_id).await;
        // Its blob folder (`agents/<agent>/...`), which holds the memory files from before memory
        // moved into the database (#82); on a local backend the rest of its folder lives there.
        match crate::storage::blob::BlobKey::new(&format!("agents/{agent_id}")) {
            Ok(prefix) => {
                if let Err(e) = self.deps.blobs.delete_prefix(&prefix).await {
                    tracing::warn!(agent_id, "failed to delete the agent's files: {e}");
                }
            }
            Err(e) => tracing::warn!(agent_id, "no blob prefix for the agent: {e}"),
        }
        for integration in attached {
            self.deps
                .transport
                .publish_integration_change(IntegrationChanged {
                    integration_id: integration.id,
                    family: integration.family,
                    agents: vec![agent_id.to_string()],
                });
        }

        // Everything of the agent goes, so its folder does too. `delete_workspace` is still
        // accepted from old clients and no longer changes anything (#82).
        let _ = delete_workspace;
        let workspace = agent_workspace(&self.deps.config.workspace, agent_id);
        if workspace.exists()
            && let Err(e) = std::fs::remove_dir_all(&workspace) {
                tracing::warn!("failed to delete workspace for '{}': {}", agent_id, e);
            }

        AgentCommandResult::Ok(AgentSummary {
            agent_id: agent_id.to_string(),
            name: String::new(),
            description: None,
            avatar_url: None,
            profile: None,
            owner_username: None,
            owner_id: None,
            shared_to: Vec::new(),
            stopped_work: Vec::new(),
        })
    }
}
