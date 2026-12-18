//! One running engine on one workspace.
//!
//! [`VizierRuntime::start`] opens storage, runs the startup migrations, registers the agents
//! and spawns the core subsystems the selected [`ServerRoleSet`] owns (agent manager, scheduler,
//! channel readers, the transport's command handler) onto the **caller's** tokio runtime. A
//! subsystem that stops is reported through [`VizierRuntime::wait`], [`VizierRuntime::events`]
//! and [`VizierRuntime::health`]; the runtime never exits the process. What to do about it is
//! the host's call: the server binary exits so it can be restarted whole (#51), an embedding app
//! may show it.

use std::{
    collections::HashMap,
    fs::File,
    future::Future,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use futures::FutureExt;
use tokio::{
    sync::{broadcast, mpsc},
    task::JoinSet,
};

use crate::{
    agents::{AgentHost, AgentHostHandle},
    agents::placement::Placement,
    channels::ChannelReaders,
    config::VizierConfig,
    dependencies::{DependencyOptions, VizierDependencies},
    error::VizierError,
    integrations::kind::IntegrationKind,
    scheduler::VizierScheduler,
    schema::AgentHealthStatus,
    server_role::{ServerRole, ServerRoleSet},
    transport::{SessionEvent, VizierTransport},
};

/// Where the engine's encryption key comes from; chosen by the host.
pub use crate::encryption::KeyPolicy;

/// Whether a subsystem may work right now (Fleet, #161/#159).
///
/// The scheduler and the channel readers ask before they do anything, so a node that holds no
/// lease stays idle instead of doing the same work twice. Core ships [`AlwaysYes`], which is the
/// single-node answer; `vizier-fleet` supplies the lease-backed one (#166, #167).
pub trait Gate: Send + Sync {
    /// `false` means "not now": do not run, and try again later.
    fn may_run(&self) -> bool;

    /// [`Self::may_run`] for one piece of work that can be held apart from the rest, such as one
    /// bot's reader. Asked only while [`Self::may_run`] is `true`, so a gate that holds
    /// everything or nothing keeps the default.
    fn may_run_for(&self, key: &GateKey) -> bool {
        let _ = key;
        self.may_run()
    }

    /// Ticks whenever an answer may have changed on its own (a lease won or lost), so work that
    /// asked can ask again at once rather than on its next event. `None` for a gate whose
    /// answers never change by themselves.
    fn changes(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
        None
    }
}

/// A piece of work a [`Gate`] can open on its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GateKey {
    /// The platform reader of one channel integration, by integration id: one bot token is
    /// read by one node at a time.
    Reader(String),
}

/// The gate of a node that holds everything by definition: the default, and today's behaviour.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlwaysYes;

impl Gate for AlwaysYes {
    fn may_run(&self) -> bool {
        true
    }
}

/// How a host that elects a leader claims the control scope.
///
/// Without one the runtime claims control as it starts, which is right for a node that is the
/// only control there is. A host that competes for leadership passes one: the runtime then
/// starts without claiming and hands [`ControlClaim::attach`] a [`ControlClaimer`], which the
/// host calls each time it becomes leader, with the token of the lease it won.
pub trait ControlClaim: Send + Sync {
    /// Called once, while the runtime starts, before any subsystem runs.
    fn attach(&self, claimer: ControlClaimer);
}

/// Claims the control scope for this node and recovers the control work a previous owner left
/// (open task runs). Handed to the host's [`ControlClaim`].
#[derive(Clone)]
pub struct ControlClaimer {
    deps: VizierDependencies,
    node: String,
}

impl std::fmt::Debug for ControlClaimer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlClaimer").field("node", &self.node).finish()
    }
}

impl ControlClaimer {
    /// Claim control under `lease` (`None` only in a single node), then recover. A recovery pass
    /// that could not finish is retried in the background with a backoff; once a newer owner has
    /// claimed control those retries' writes are refused by the fence, so they cannot interfere.
    pub async fn claim(&self, lease: Option<vizier_schema::FencingToken>) -> crate::Result<()> {
        use crate::storage::fence::{FenceStorage, Scope};
        let fence = self
            .deps
            .storage
            .claim(&Scope::Control, &self.node, lease)
            .await
            .map_err(|e| VizierError(format!("could not claim the control scope: {e:#}")))?;
        if !crate::recovery::recover_control(&self.deps, &fence).await.complete {
            let deps = self.deps.clone();
            tokio::spawn(async move {
                let mut delay = std::time::Duration::from_secs(2);
                loop {
                    tokio::time::sleep(delay).await;
                    if crate::recovery::recover_control(&deps, &fence).await.complete {
                        return;
                    }
                    delay = (delay * 2).min(std::time::Duration::from_secs(300));
                }
            });
        }
        Ok(())
    }

    /// The node control is claimed for.
    pub fn node(&self) -> &str {
        &self.node
    }
}

/// What [`VizierRuntime::start`] needs.
#[derive(Clone)]
#[derive(Default)]
pub struct RuntimeOptions {
    /// Must name its workspace explicitly: the engine never derives where data lives from the
    /// environment or the home directory.
    pub config: VizierConfig,
    /// The subsystems this process runs. Defaults to every role, which is one node doing
    /// everything: the same process, and the same behaviour as before Fleet.
    pub roles: ServerRoleSet,
    /// Asked by the scheduler and the channel readers before they work. `None` is
    /// [`AlwaysYes`]; anything else comes from the host (`vizier-fleet`).
    pub gate: Option<Arc<dyn Gate>>,
    /// The channel readers' gate, when it is not [`Self::gate`]: a node that is both a control
    /// standby and a channels node reads its bots whether or not it leads. `None` uses `gate`.
    pub reader_gate: Option<Arc<dyn Gate>>,
    /// Whether this host offers agent apps. Only the desktop app sets
    /// it; the server never does. It is ignored without the `subapp` feature, and with it the
    /// storage backend must be SQLite.
    pub apps: bool,
    /// Integration kinds only this host has, listed and installed like the built-in ones.
    pub addons: Vec<Arc<dyn IntegrationKind>>,
    /// The bus requests, commands and events travel on. `None` is a fresh in-process bus: one
    /// node talking to itself. A cluster host passes its network bus.
    pub bus: Option<vizier_schema::Bus>,
    /// Whether the engine may use a key file of its own when no key is supplied.
    pub key_policy: KeyPolicy,
    /// `None` claims control at start. A host that elects a leader passes its own.
    pub control_claim: Option<Arc<dyn ControlClaim>>,
    /// The name this node claims agents and control under, recorded as their owner. `None` is
    /// [`LOCAL_NODE`].
    pub node_id: Option<String>,
    /// Which agents the agent host starts with. `None` is every stored agent; a cluster worker
    /// starts with what placement gave it (often nothing) and takes the rest through
    /// [`VizierRuntime::agent_host`].
    pub placement: Option<Arc<dyn Placement>>,
    /// Let other runtimes of this process open the same workspace, as the nodes of a cluster
    /// share one database and one blob store. For tests that run several nodes in one process;
    /// a deployment never sets it, since two processes on one workspace would race.
    #[doc(hidden)]
    pub share_workspace: bool,
    /// How long a chat stays quiet before it is reflected on. For tests; a deployment keeps
    /// the default, which is tied to how long providers cache a prompt.
    #[doc(hidden)]
    pub quiet_period: Option<std::time::Duration>,
    /// A database already open, shared with other engines in this process. `None` opens the
    /// configured one.
    pub database: Option<crate::storage::sql::SqlStore>,
    /// Where the cleanup periods come from. A server reads its config file; the desktop app
    /// keeps them in the database and edits them from Settings.
    pub cleanup_source: crate::cleanup::CleanupSource,
}

/// The node id of a node that is the whole deployment.
pub const LOCAL_NODE: &str = "local";


impl std::fmt::Debug for RuntimeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeOptions")
            .field("config", &self.config)
            .field("roles", &self.roles)
            .field(
                "gate",
                &self.gate.as_ref().map_or("always-yes", |_| "from the host"),
            )
            .field(
                "reader_gate",
                &self.reader_gate.as_ref().map_or("the gate", |_| "from the host"),
            )
            .field("apps", &self.apps)
            .field("addons", &self.addons.iter().map(|kind| kind.id()).collect::<Vec<_>>())
            .field("bus", &self.bus.as_ref().map_or("in-process", |_| "from the host"))
            .field("key_policy", &self.key_policy)
            .field(
                "control_claim",
                &self.control_claim.as_ref().map_or("at start", |_| "from the host"),
            )
            .field("node_id", &self.node_id.as_deref().unwrap_or(LOCAL_NODE))
            .field(
                "placement",
                &self.placement.as_ref().map_or("every stored agent", |_| "from the host"),
            )
            .field("share_workspace", &self.share_workspace)
            .field("database", &self.database.as_ref().map_or("configured", |_| "from the host"))
            .finish()
    }
}

/// The runtime's lifecycle, broadcast to every [`VizierRuntime::events`] receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RuntimeEvent {
    /// Every core subsystem has been spawned. Each receiver gets it first.
    Started,
    /// A subsystem returned, failed or panicked. It is not restarted.
    SubsystemStopped { name: &'static str, outcome: String },
    /// An exit was requested over the transport (e.g. `vizier shutdown`).
    ExitRequested,
}

/// A receiver of [`RuntimeEvent`]s, from [`VizierRuntime::events`].
pub struct RuntimeEvents {
    started: bool,
    rx: broadcast::Receiver<RuntimeEvent>,
}

impl RuntimeEvents {
    /// The next event; `Err` once the runtime is gone, or `Lagged` if events were missed.
    pub async fn recv(&mut self) -> Result<RuntimeEvent, broadcast::error::RecvError> {
        if std::mem::take(&mut self.started) {
            return Ok(RuntimeEvent::Started);
        }
        self.rx.recv().await
    }
}

/// Why [`VizierRuntime::wait`] returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeExit {
    Requested,
    SubsystemStopped { name: &'static str, outcome: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubsystemState {
    Running,
    Stopped { outcome: String },
}

/// A snapshot of the runtime's subsystems and of every agent's health.
#[derive(Debug, Clone)]
pub struct HealthReport {
    /// The roles this process runs, in [`ServerRoleSet`] order.
    pub roles: ServerRoleSet,
    pub subsystems: Vec<(&'static str, SubsystemState)>,
    /// Empty when the agent manager doesn't answer.
    pub agents: Vec<AgentHealthStatus>,
}

/// A running engine. Dropping it aborts its subsystems, like [`VizierRuntime::shutdown`]
/// minus the wait, and releases the workspace.
pub struct VizierRuntime {
    deps: VizierDependencies,
    roles: ServerRoleSet,
    subsystems: Subsystems,
    readers: Option<Arc<ChannelReaders>>,
    agent_host: Option<AgentHostHandle>,
    events: broadcast::Sender<RuntimeEvent>,
    _lock: Option<WorkspaceLock>,
}

impl VizierRuntime {
    /// Starts the engine on `options.config.workspace`. Must be called inside a tokio
    /// multi-thread runtime. Fails if the workspace is empty or already in use by another
    /// vizier process, or if storage can't be opened.
    ///
    /// Only the subsystems the selected roles own are spawned. Storage, migrations and the
    /// transport are opened either way — every role needs them — so a role this process does not
    /// run simply has no subsystems in [`VizierRuntime::health`].
    pub async fn start(options: RuntimeOptions) -> crate::Result<Self> {
        let RuntimeOptions {
            config,
            roles,
            gate,
            reader_gate,
            apps,
            addons,
            bus,
            key_policy,
            control_claim,
            node_id,
            placement,
            share_workspace,
            database,
            quiet_period,
            cleanup_source,
        } = options;
        let node = node_id.unwrap_or_else(|| LOCAL_NODE.to_string());
        // Only a bus the host supplied can carry other nodes.
        let shared_bus = bus.is_some();
        if config.workspace.trim().is_empty() {
            return Err(VizierError(
                "the runtime needs an explicit workspace (config.workspace is empty)".into(),
            ));
        }
        #[cfg(feature = "subapp")]
        if apps && matches!(config.storage, crate::config::storage::StorageConfig::Postgres(_)) {
            return Err(VizierError("apps need the SQLite backend".into()));
        }
        #[cfg(not(feature = "subapp"))]
        let _ = apps;
        let lock = if share_workspace {
            None
        } else {
            Some(WorkspaceLock::acquire(Path::new(&config.workspace))?)
        };
        #[allow(unused_mut)]
        let mut deps = VizierDependencies::with_options(
            config,
            DependencyOptions { kinds: addons, bus, key_policy, node: Some(node.clone()), database },
        )
        .await
        .map_err(err)?;
        if let Some(quiet_period) = quiet_period {
            deps.learning.quiet_period = quiet_period;
        }
        deps.cleanup_source = cleanup_source;
        // The apps service exists only when the host asked for it, and everything that offers an
        // app surface looks for it.
        #[cfg(feature = "subapp")]
        if apps {
            deps.enable_apps().await.map_err(err)?;
        }
        let gate: Arc<dyn Gate> = gate.unwrap_or_else(|| Arc::new(AlwaysYes));
        // Triage and trigger runs start only where control is held.
        deps.triggers.set_gate(gate.clone());

        let (events, _) = broadcast::channel(64);
        let mut subsystems = Subsystems::reporting(events.clone());

        // The control scope is claimed and recovered before any agent starts, as the startup sweep
        // of open task runs was: a run's pending turn must still be pending when it is judged.
        // A single node claims it with no lease; a host electing a leader claims it on winning.
        if roles.contains(ServerRole::Control) {
            let claimer = ControlClaimer { deps: deps.clone(), node: node.clone() };
            match control_claim {
                Some(host) => host.attach(claimer),
                None => claimer.claim(None).await?,
            }
        }

        let mut readers = None;
        let mut agent_host = None;
        if roles.contains(ServerRole::Worker) {
            // Placement decides which agents the local host holds; the host runs only those.
            // In a single node that is every stored agent, so nothing changes. A host that
            // places agents itself is a cluster worker, whose creates come from control.
            let placed = placement.is_some();
            let placement = placement.unwrap_or_else(|| {
                Arc::new(crate::agents::placement::SingleNodePlacement::for_node(
                    deps.storage.clone(),
                    node.clone(),
                ))
            });
            let held = placement.assign().await.map_err(|e| VizierError(e.0))?;
            // Agents first: the host registers every agent's request channel, so the
            // scheduler's immediate first tick queues a due task instead of losing it (#26).
            let held: Vec<_> = held.into_iter().map(|agent| agent.agent_id).collect();
            let mut agents = if placed {
                AgentHost::placed(deps.clone(), held, node.clone()).await
            } else {
                AgentHost::with_node(deps.clone(), held, node.clone()).await
            }
            .map_err(err)?;
            agent_host = Some(agents.handle());
            // Each agent's jobs were recovered when it was taken (`recovery::recover_agent`).
            subsystems.spawn("agent manager", async move { agents.run().await });
        }

        if roles.contains(ServerRole::Control) {
            let mut scheduler = VizierScheduler::new(deps.clone(), gate.clone())
                .await
                .map_err(err)?;
            subsystems.spawn("scheduler", async move { scheduler.run().await });
        }

        if roles.contains(ServerRole::Channels) {
            let reads = reader_gate.unwrap_or_else(|| gate.clone());
            let running = Arc::new(ChannelReaders::new(deps.clone(), reads));
            let task = running.clone();
            subsystems.spawn("channel readers", async move { task.run().await });
            readers = Some(running);
        }

        // Reader health crosses nodes through shared state: published where the readers run,
        // mirrored everywhere else. A process on a bus of its own has every reader at hand.
        if shared_bus {
            let deps = deps.clone();
            if roles.contains(ServerRole::Channels) {
                let node = node.clone();
                subsystems.spawn("reader board", async move {
                    crate::channels::shared_board::publish(deps, node).await
                });
            } else {
                subsystems.spawn("reader board", async move { crate::channels::shared_board::mirror(deps).await });
            }
        }

        // Client tool calls for the sockets this process holds, from turns on other nodes. One
        // subscription however many gateways the process runs: they share the sockets. On a bus
        // of its own the process is the only node, and its turns find its sockets directly.
        if shared_bus && (roles.contains(ServerRole::GatewayHttp) || roles.contains(ServerRole::GatewayGrpc)) {
            let relay = crate::agents::client::relay::serve(
                deps.transport.bus().clone(),
                deps.client_connections.clone(),
            )
            .await?;
            subsystems.spawn("client relay", relay.run());
        }

        // The command handler is what `vizier shutdown`, `vizier agent ps` and the rest of the
        // command socket answer through, so it runs whatever else this process does.
        let transport = deps.clone();
        subsystems.spawn("command handler", async move { transport.run().await });

        // Live voice calls are held wherever a chat socket is served, so their idle sweeper runs
        // whatever the roles. It ends with `deps`.
        deps.live_voice.spawn_sweeper(crate::live_voice::IDLE_SWEEP);

        Ok(Self {
            deps,
            roles,
            subsystems,
            readers,
            agent_host,
            events,
            _lock: lock,
        })
    }

    /// Takes and releases agents on the running agent host. `None` when this process does not
    /// run the worker role.
    pub fn agent_host(&self) -> Option<AgentHostHandle> {
        self.agent_host.clone()
    }

    /// The roles this process runs.
    pub fn roles(&self) -> ServerRoleSet {
        self.roles
    }

    /// Where requests and agent commands go.
    pub fn transport(&self) -> &VizierTransport {
        &self.deps.transport
    }

    /// The engine's internals, for the HTTP adapter and the server binary until application
    /// services replace them. Not part of the API.
    #[doc(hidden)]
    pub fn deps(&self) -> &VizierDependencies {
        &self.deps
    }

    /// The application services: every operation a person can ask of the engine.
    pub fn services(&self) -> crate::service::Services {
        crate::service::Services::new(self.deps.clone())
    }

    /// Lifecycle events from now on, after a [`RuntimeEvent::Started`] (which happened
    /// before any receiver could exist).
    pub fn events(&self) -> RuntimeEvents {
        RuntimeEvents {
            started: true,
            rx: self.events.subscribe(),
        }
    }

    /// The frames pushed to whoever watches a session (background jobs, reactions, the turns
    /// of every WebUI conversation).
    pub fn session_events(&self) -> broadcast::Receiver<SessionEvent> {
        self.deps.transport.subscribe_session_events()
    }

    pub async fn health(&self) -> HealthReport {
        HealthReport {
            roles: self.roles,
            subsystems: self.subsystems.states(),
            agents: self.deps.transport.agent_health().await.unwrap_or_default(),
        }
    }

    /// Resolves when an exit is requested over the transport or a subsystem stops; each is
    /// also broadcast as an event. Cancel-safe.
    pub async fn wait(&mut self) -> RuntimeExit {
        let exit_signal = self.deps.transport.exit_signal();
        tokio::select! {
            _ = exit_signal => {
                let _ = self.events.send(RuntimeEvent::ExitRequested);
                RuntimeExit::Requested
            }
            (name, outcome) = self.subsystems.next_stopped() => {
                RuntimeExit::SubsystemStopped { name, outcome }
            }
        }
    }

    /// Stops every subsystem the way a requested exit does: running turns are aborted and
    /// resume on the next start. Releases the workspace.
    /// Stop every channel reader of this node now, ahead of [`Self::shutdown`]: a cluster node
    /// does it before letting its reader leases go, so no bot is read twice.
    pub async fn stop_channel_readers(&self) {
        if let Some(readers) = &self.readers {
            readers.shutdown().await;
        }
    }

    pub async fn shutdown(mut self) -> crate::Result<()> {
        self.subsystems.abort_all();
        if let Some(readers) = &self.readers {
            readers.shutdown().await;
        }
        Ok(())
    }

    /// Ends the named subsystem as if it had returned, so tests can watch the runtime report
    /// a stop. Not part of the API.
    #[doc(hidden)]
    pub fn stop_subsystem_for_test(&self, name: &'static str) -> bool {
        self.subsystems.stop_for_test(name)
    }
}

impl Drop for VizierRuntime {
    fn drop(&mut self) {
        self.subsystems.abort_all();
    }
}

fn err(e: anyhow::Error) -> VizierError {
    VizierError(format!("{e:#}"))
}

/// Long-lived tasks by name, each of which reports how it stopped. Shared with the server
/// binary, which runs the HTTP and command servers as its own subsystems next to the runtime.
#[doc(hidden)]
pub struct Subsystems {
    set: JoinSet<()>,
    states: Arc<Mutex<Vec<(&'static str, SubsystemState)>>>,
    stops: Arc<Mutex<HashMap<&'static str, tokio::sync::oneshot::Sender<()>>>>,
    stopped_tx: mpsc::UnboundedSender<(&'static str, String)>,
    stopped_rx: mpsc::UnboundedReceiver<(&'static str, String)>,
    events: Option<broadcast::Sender<RuntimeEvent>>,
}

impl Default for Subsystems {
    fn default() -> Self {
        let (stopped_tx, stopped_rx) = mpsc::unbounded_channel();
        Self {
            set: JoinSet::new(),
            states: Default::default(),
            stops: Default::default(),
            stopped_tx,
            stopped_rx,
            events: None,
        }
    }
}

impl Subsystems {
    /// Subsystems whose stops are also broadcast as [`RuntimeEvent::SubsystemStopped`].
    fn reporting(events: broadcast::Sender<RuntimeEvent>) -> Self {
        Self {
            events: Some(events),
            ..Default::default()
        }
    }

    pub fn spawn<E: std::fmt::Display>(
        &mut self,
        name: &'static str,
        task: impl Future<Output = Result<(), E>> + Send + 'static,
    ) {
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        if let Ok(mut stops) = self.stops.lock() {
            stops.insert(name, stop_tx);
        }
        if let Ok(mut states) = self.states.lock() {
            states.push((name, SubsystemState::Running));
        }
        let states = self.states.clone();
        let stopped = self.stopped_tx.clone();
        let events = self.events.clone();
        self.set.spawn(async move {
            let run = AssertUnwindSafe(task).catch_unwind();
            let outcome = tokio::select! {
                result = run => match result {
                    Ok(Ok(())) => "it returned".to_string(),
                    Ok(Err(e)) => format!("{e:#}"),
                    Err(_) => "it panicked".to_string(),
                },
                Ok(()) = stop_rx => "it returned".to_string(),
            };
            if let Ok(mut states) = states.lock()
                && let Some(entry) = states.iter_mut().find(|(n, _)| *n == name)
            {
                entry.1 = SubsystemState::Stopped {
                    outcome: outcome.clone(),
                };
            }
            if let Some(events) = &events {
                let _ = events.send(RuntimeEvent::SubsystemStopped {
                    name,
                    outcome: outcome.clone(),
                });
            }
            let _ = stopped.send((name, outcome));
        });
    }

    /// The next subsystem to stop, and how. Cancel-safe; pends forever if none ever stops.
    pub async fn next_stopped(&mut self) -> (&'static str, String) {
        match self.stopped_rx.recv().await {
            Some(stopped) => stopped,
            None => std::future::pending().await,
        }
    }

    pub fn states(&self) -> Vec<(&'static str, SubsystemState)> {
        self.states.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn abort_all(&mut self) {
        self.set.abort_all();
    }

    fn stop_for_test(&self, name: &'static str) -> bool {
        let stop = self.stops.lock().ok().and_then(|mut s| s.remove(name));
        stop.is_some_and(|tx| tx.send(()).is_ok())
    }
}

/// An exclusive lock on `{workspace}/.runtime/vizier.lock`, held for the runtime's life: two
/// engines on one workspace would race on the same database and documents.
pub(crate) struct WorkspaceLock(File);

impl Drop for WorkspaceLock {
    /// Unlocks rather than leaving it to the file closing: a child process being started
    /// anywhere in this process holds a copy of the file until it runs its program, and the
    /// lock would stay held that long.
    fn drop(&mut self) {
        if let Err(e) = self.0.unlock() {
            tracing::warn!("cannot release the workspace lock: {e}");
        }
    }
}

impl WorkspaceLock {
    pub(crate) fn acquire(workspace: &Path) -> crate::Result<Self> {
        let dir: PathBuf = workspace.join(".runtime");
        std::fs::create_dir_all(&dir).map_err(|e| {
            VizierError(format!("cannot create {}: {e}", dir.display()))
        })?;
        let path = dir.join("vizier.lock");
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| VizierError(format!("cannot open {}: {e}", path.display())))?;
        match file.try_lock() {
            Ok(()) => Ok(Self(file)),
            Err(std::fs::TryLockError::WouldBlock) => Err(VizierError(format!(
                "workspace {} is already in use by another vizier process",
                workspace.display()
            ))),
            Err(std::fs::TryLockError::Error(e)) => {
                Err(VizierError(format!("cannot lock {}: {e}", path.display())))
            }
        }
    }
}

#[cfg(test)]
mod workspace_lock_tests {
    use super::WorkspaceLock;

    #[test]
    fn dropping_the_lock_frees_the_workspace_while_a_copy_of_its_file_is_open() {
        let dir = tempfile::tempdir().unwrap();
        let held = WorkspaceLock::acquire(dir.path()).unwrap();
        assert!(WorkspaceLock::acquire(dir.path()).is_err(), "one engine at a time");
        // What a child process has between being forked and starting its program.
        let copy = held.0.try_clone().unwrap();
        drop(held);
        WorkspaceLock::acquire(dir.path()).expect("free once the runtime let go");
        drop(copy);
    }
}

#[cfg(test)]
mod fleet_option_tests {
    use std::sync::OnceLock;

    use async_trait::async_trait;
    use vizier_schema::FencingToken;

    use super::*;
    use crate::agents::placement::PlacedAgent;
    use crate::storage::agent::AgentStorage;
    use crate::storage::sql::{SqlStore, params};

    fn agent_config(name: &str) -> crate::schema::AgentConfig {
        serde_json::from_value(serde_json::json!({
            "name": name, "owner_id": null, "system_prompt": null, "description": null,
            "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
            "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
            "prompt_timeout": "1m", "heartbeat_interval": "1m"
        }))
        .unwrap()
    }

    fn workspace(dir: &tempfile::TempDir) -> String {
        dir.path().to_string_lossy().to_string()
    }

    fn options(dir: &tempfile::TempDir) -> RuntimeOptions {
        RuntimeOptions {
            config: VizierConfig { workspace: workspace(dir), ..Default::default() },
            ..Default::default()
        }
    }

    /// The node recorded as owning `scope`, read through a connection of its own.
    fn owner_node(dir: &tempfile::TempDir, scope: &str) -> Option<String> {
        let conn = crate::storage::sqlite::SqlStorage::open_connection(&workspace(dir)).unwrap();
        let store = SqlStore::sqlite(conn);
        let conn = store.lock().unwrap();
        conn.query_all("SELECT node FROM owner_fence WHERE scope = ?1", params![scope])
            .unwrap()
            .first()
            .map(|row| row.get::<_, String>(0).unwrap())
    }

    /// A workspace with the agent `alpha` stored and never run.
    async fn with_alpha(dir: &tempfile::TempDir) {
        let runtime = VizierRuntime::start(RuntimeOptions {
            roles: ServerRoleSet::only(ServerRole::GatewayHttp),
            ..options(dir)
        })
        .await
        .unwrap();
        runtime.deps().storage.create_agent("alpha", &agent_config("alpha")).await.unwrap();
        runtime.shutdown().await.unwrap();
    }

    struct NothingHere;

    #[async_trait]
    impl Placement for NothingHere {
        async fn assign(&self) -> crate::Result<Vec<PlacedAgent>> {
            Ok(vec![])
        }
    }

    #[derive(Default)]
    struct OnLeadership(OnceLock<ControlClaimer>);

    impl ControlClaim for OnLeadership {
        fn attach(&self, claimer: ControlClaimer) {
            let _ = self.0.set(claimer);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn default_options_claim_control_as_local_and_hold_every_agent() {
        let dir = tempfile::tempdir().unwrap();
        with_alpha(&dir).await;

        let runtime = VizierRuntime::start(options(&dir)).await.unwrap();
        let host = runtime.agent_host().expect("the default runs the worker role");
        assert_eq!(host.held().await.unwrap(), ["alpha"]);
        assert_eq!(owner_node(&dir, "control").as_deref(), Some(LOCAL_NODE));
        assert_eq!(owner_node(&dir, "agent:alpha").as_deref(), Some(LOCAL_NODE));
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_worker_with_an_empty_placement_holds_nothing_until_told() {
        let dir = tempfile::tempdir().unwrap();
        with_alpha(&dir).await;

        let runtime = VizierRuntime::start(RuntimeOptions {
            roles: ServerRoleSet::only(ServerRole::Worker),
            node_id: Some("w1".into()),
            placement: Some(Arc::new(NothingHere)),
            ..options(&dir)
        })
        .await
        .unwrap();
        let host = runtime.agent_host().unwrap();
        assert!(host.held().await.unwrap().is_empty());
        assert_eq!(owner_node(&dir, "agent:alpha"), None);

        host.take("alpha".into(), Some(FencingToken(7))).await.unwrap();
        assert_eq!(host.held().await.unwrap(), ["alpha"]);
        assert_eq!(owner_node(&dir, "agent:alpha").as_deref(), Some("w1"));
        // Taking an agent it already holds changes nothing.
        host.take("alpha".into(), Some(FencingToken(7))).await.unwrap();

        host.release("alpha".into()).await.unwrap();
        assert!(host.held().await.unwrap().is_empty());
        assert!(host.take("ghost".into(), None).await.is_err(), "an agent that is not stored");
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_host_claim_leaves_control_unclaimed_until_the_host_wins() {
        let dir = tempfile::tempdir().unwrap();
        let claim = Arc::new(OnLeadership::default());
        let runtime = VizierRuntime::start(RuntimeOptions {
            roles: ServerRoleSet::only(ServerRole::Control),
            node_id: Some("c1".into()),
            control_claim: Some(claim.clone()),
            ..options(&dir)
        })
        .await
        .unwrap();
        assert!(runtime.agent_host().is_none());
        assert_eq!(owner_node(&dir, "control"), None);

        let claimer = claim.0.get().expect("attached while starting");
        assert_eq!(claimer.node(), "c1");
        claimer.claim(Some(FencingToken(3))).await.unwrap();
        assert_eq!(owner_node(&dir, "control").as_deref(), Some("c1"));
        runtime.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_engine_runs_on_the_bus_the_host_gave_it() {
        let dir = tempfile::tempdir().unwrap();
        let shared = vizier_schema::InProcess::new();
        let runtime = VizierRuntime::start(RuntimeOptions {
            roles: ServerRoleSet::only(ServerRole::GatewayHttp),
            bus: Some(shared.bus()),
            ..options(&dir)
        })
        .await
        .unwrap();
        runtime.transport().bus().state.put("probe", b"x".to_vec()).await.unwrap();
        let seen = vizier_schema::SharedState::get(&shared, "probe").await.unwrap();
        assert_eq!(seen.map(|v| v.value), Some(b"x".to_vec()));
        runtime.shutdown().await.unwrap();
    }

    #[test]
    fn debug_names_what_the_host_supplied() {
        let text = format!("{:?}", RuntimeOptions::default());
        for expected in ["in-process", "at start", "every stored agent", "Generate", "\"local\""] {
            assert!(text.contains(expected), "{expected} missing from {text}");
        }
    }
}
