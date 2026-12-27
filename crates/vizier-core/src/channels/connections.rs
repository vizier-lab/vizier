//! Every Discord/Telegram bot the process runs, one supervised reader per enabled, assigned
//! channel connection. Readers belong to the connection, not to an agent
//! instance: an agent update or restart never touches them, and changing one connection never
//! touches another (contracts/runtime.md G6–G8).
//!
//! `reconcile` compares storage with what is running and starts, stops or restarts the
//! difference. It is level-triggered: it runs at startup, on every channel `IntegrationChanged`
//! when the event stream lags, when the install's switches changed and, while a channel refers to
//! a secret, every few seconds. It always reads storage rather than the event.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;

use crate::channels::readers::{HealthSlot, Reader, supervise};
use crate::dependencies::VizierDependencies;
use crate::integrations::resolve;
use crate::runtime::{Gate, GateKey};
use crate::schema::{
    AgentId, ChannelHealth, ChannelState, IntegrationFamily, IntegrationStatus,
};
use crate::secrets::SecretRedactor;
use crate::storage::{install_integration::InstallIntegrationStorage, integration::IntegrationStorage};

/// How long a stopping reader may take to close before it is aborted. A Telegram long poll
/// doesn't notice a stop, so it is aborted after this.
const STOP_TIMEOUT: Duration = Duration::from_secs(3);

/// A running connection's agent and reader health.
#[derive(Clone)]
pub struct BoardEntry {
    pub agent_id: AgentId,
    pub health: HealthSlot,
}

/// Each running connection's health by integration id, shared with agent health and
/// integration status.
pub type ChannelBoard = Arc<RwLock<HashMap<String, BoardEntry>>>;

/// The readers running for `agent_id`, as `AgentHealthStatus.channels` reports them.
pub fn health_for(board: &ChannelBoard, agent_id: &str) -> Vec<ChannelHealth> {
    let board = board.read().unwrap_or_else(|p| p.into_inner());
    let mut health: Vec<ChannelHealth> = board
        .values()
        .filter(|entry| entry.agent_id == agent_id)
        .map(|entry| entry.health.read().unwrap_or_else(|p| p.into_inner()).clone())
        .collect();
    health.sort_by_key(|h| h.platform.to_string());
    health
}

/// A running connection's status, or `None` when no reader runs for it.
pub fn status_of(
    board: &ChannelBoard,
    pairing: &ChannelPairing,
    integration_id: &str,
) -> Option<IntegrationStatus> {
    let board = board.read().unwrap_or_else(|p| p.into_inner());
    let health = board
        .get(integration_id)?
        .health
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let last_error = health.last_error.unwrap_or_default();
    let waiting = pairing
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .get(integration_id)
        .cloned();
    Some(match health.state {
        ChannelState::Running if waiting.is_some() => {
            let Pairing { code, expires_at } = waiting.unwrap_or_default();
            IntegrationStatus::Pairing { code, expires_at }
        }
        ChannelState::Running => IntegrationStatus::Running { tools: None },
        ChannelState::Reconnecting => IntegrationStatus::Reconnecting {
            last_error,
            next_retry_at: health.next_retry_at,
        },
        ChannelState::Failed => IntegrationStatus::Failed { last_error },
    })
}

/// A connection waiting to be linked to an account (WhatsApp): the code to enter on the phone,
/// once the platform has given one.
#[derive(Debug, Clone, Default)]
pub struct Pairing {
    pub code: Option<String>,
    pub expires_at: Option<crate::time::Timestamp>,
}

/// The connections waiting to be linked, by integration id; written by their readers.
/// In process, like [`ChannelBoard`]: running the channel readers on another node would need
/// both carried across.
pub type ChannelPairing = Arc<RwLock<HashMap<String, Pairing>>>;

/// What a reader runs as: its agent, and its settings as they were when it started.
type Running = (AgentId, String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Start(String),
    Stop(String),
    Restart(String),
}

/// What to do to turn `running` into `desired`, both keyed by integration id. A reader that
/// is unchanged is left alone, even a failed one: it waits for its token to change.
pub fn plan(desired: &HashMap<String, Running>, running: &HashMap<String, Running>) -> Vec<Step> {
    let ids: BTreeSet<&String> = desired.keys().chain(running.keys()).collect();
    ids.into_iter()
        .filter_map(|id| match (desired.get(id), running.get(id)) {
            (Some(_), None) => Some(Step::Start(id.clone())),
            (None, Some(_)) => Some(Step::Stop(id.clone())),
            (Some(want), Some(have)) if want != have => Some(Step::Restart(id.clone())),
            _ => None,
        })
        .collect()
}

/// How often a node looks for switches whose event it missed.
#[cfg(not(test))]
const INSTALL_POLL: Duration = Duration::from_secs(5);
#[cfg(test)]
const INSTALL_POLL: Duration = Duration::from_millis(50);

struct RunningReader {
    running: Running,
    reader: Reader,
    stopping: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

pub struct ChannelConnections {
    deps: VizierDependencies,
    /// Which readers this node owns (Fleet, #161/#167), asked per integration. A closed key
    /// means another node owns it, so the next reconcile stops this node's reader for it.
    gate: Arc<dyn Gate>,
    readers: Mutex<HashMap<String, RunningReader>>,
    /// The install revision the last reconcile applied.
    applied: AtomicI64,
    /// Whether the last look found a channel that refers to a secret: one can be replaced
    /// without anything about the channel changing.
    uses_secrets: AtomicBool,
}

impl ChannelConnections {
    pub fn new(deps: VizierDependencies, gate: Arc<dyn Gate>) -> Self {
        Self {
            deps,
            gate,
            readers: Mutex::new(HashMap::new()),
            applied: AtomicI64::new(-1),
            uses_secrets: AtomicBool::new(false),
        }
    }

    /// Bring the running readers in line with storage, for the integrations the gate lets this
    /// node read. A reader whose key is closed is stopped: a node that lost a bot's lease must
    /// not keep its reader alive next to the one that took over.
    pub async fn reconcile(&self) {
        // A closed gate holds no reader at all, whatever it would say per key.
        let open = self.gate.may_run();
        let reads = |id: &str| open && self.gate.may_run_for(&GateKey::Reader(id.to_string()));
        let listed = if open { self.allowed().await } else { Ok(Vec::new()) };
        let integrations = match listed {
            Ok(integrations) => integrations,
            Err(e) => {
                tracing::warn!("cannot read channel connections, leaving open readers as they are: {e}");
                let mut readers = self.readers.lock().await;
                let closed: Vec<String> = readers.keys().filter(|id| !reads(id)).cloned().collect();
                for id in closed {
                    if let Some(reader) = readers.remove(&id) {
                        self.board().remove(&id);
                        stop_reader(reader).await;
                    }
                }
                return;
            }
        };
        let kinds = &self.deps.integration_kinds;
        // The gate is asked last, and only about integrations that would run, since a
        // lease-backed gate starts competing for every key it is asked about.
        let desired: HashMap<String, (Running, crate::schema::Integration)> = integrations
            .into_iter()
            .filter(|i| i.agents.len() == 1)
            .filter(|i| kinds.get(&i.kind).is_some_and(|k| k.missing(&i.settings).is_empty()))
            .filter(|i| reads(&i.id))
            .map(|i| {
                let running = (i.agents[0].clone(), i.settings.to_string());
                (i.id.clone(), (running, i))
            })
            .collect();

        let mut readers = self.readers.lock().await;
        let have: HashMap<String, Running> =
            readers.iter().map(|(id, r)| (id.clone(), r.running.clone())).collect();
        let want: HashMap<String, Running> =
            desired.iter().map(|(id, (running, _))| (id.clone(), running.clone())).collect();

        for step in plan(&want, &have) {
            let (stop, start) = match &step {
                Step::Start(id) => (None, Some(id)),
                Step::Stop(id) => (Some(id), None),
                Step::Restart(id) => (Some(id), Some(id)),
            };
            if let Some(id) = stop
                && let Some(reader) = readers.remove(id)
            {
                self.board().remove(id);
                stop_reader(reader).await;
            }
            if let Some(id) = start
                && let Some((running, integration)) = desired.get(id)
                && let Some(reader) = self.start(integration, running.clone())
            {
                readers.insert(id.clone(), reader);
            }
        }
    }

    fn board(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, BoardEntry>> {
        self.deps.channel_board.write().unwrap_or_else(|p| p.into_inner())
    }

    fn start(&self, integration: &crate::schema::Integration, running: Running) -> Option<RunningReader> {
        let kind = self.deps.integration_kinds.get(&integration.kind)?;
        let agent_id = running.0.clone();
        let (platform, reader) = kind.reader(integration, &agent_id, &self.deps)?;
        tracing::info!(integration = %integration.id, agent_id, %platform, "starting {platform} reader");

        let health: HealthSlot = Arc::new(RwLock::new(ChannelHealth {
            platform,
            state: ChannelState::Running,
            last_error: None,
            failures: 0,
            next_retry_at: None,
        }));
        self.board().insert(
            integration.id.clone(),
            BoardEntry { agent_id: agent_id.clone(), health: health.clone() },
        );
        let stopping = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(supervise(
            agent_id,
            platform,
            reader.clone(),
            stopping.clone(),
            health,
            SecretRedactor::with_values(integration.secret_values.iter().cloned()),
        ));
        Some(RunningReader { running, reader, stopping, task })
    }

    /// The channels that are on, of kinds the install has on, with the secrets they refer to filled
    /// in. One whose secret is missing or doesn't fit is left out, so its reader stops.
    async fn allowed(&self) -> anyhow::Result<Vec<crate::schema::Integration>> {
        let storage = &self.deps.storage;
        // Before the rest, so a change landing in between is applied by the next look.
        let revision = storage.install_revision().await?;
        let off = crate::integrations::effective::kinds_off(storage).await?;
        let mut integrations = storage.list_integrations().await?;
        integrations.retain(|i| i.family == IntegrationFamily::Channel && i.enabled && !off.contains(&i.kind));
        let kinds = &self.deps.integration_kinds;
        // Before reading them, so a failure is tried again on the next look.
        self.uses_secrets.store(resolve::uses_agent_secrets(kinds, &integrations), Ordering::SeqCst);
        let resolved = resolve::resolve(storage, kinds, integrations).await?;
        self.applied.store(revision, Ordering::SeqCst);
        Ok(resolved.usable)
    }

    /// Whether a kind may have been turned on or off since the last reconcile. An unanswered
    /// question is asked again next time.
    async fn install_changed(&self) -> bool {
        self.gate.may_run()
            && self
                .deps
                .storage
                .install_revision()
                .await
                .is_ok_and(|newest| newest > self.applied.load(Ordering::SeqCst))
    }

    /// Reconcile now, on every channel change, whenever the gate's answers change (a reader
    /// lease won or lost), and when the install turned a kind on or off, until the process stops.
    pub async fn watch(self: Arc<Self>) {
        let mut events = self.deps.transport.subscribe_integration_changes();
        let mut gate = self.gate.changes();
        // Only once subscribed: this first look is what makes a lease-backed gate compete, and a
        // lease won before anyone listens would leave its bot held by this node but unread.
        self.reconcile().await;
        // The event of a switch can be lost on a cluster, and a bot must not outlive its switch.
        let mut look = tokio::time::interval(INSTALL_POLL);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let gate_changed = async {
                match gate.as_mut() {
                    Some(changes) => changes.changed().await.is_ok(),
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = look.tick() => if self.uses_secrets.load(Ordering::SeqCst) || self.install_changed().await {
                    self.reconcile().await;
                },
                event = events.recv() => match event {
                    Ok(event) if event.family == IntegrationFamily::Channel => self.reconcile().await,
                    Ok(_) => {}
                    Err(RecvError::Lagged(_)) => self.reconcile().await,
                    Err(RecvError::Closed) => return,
                },
                open = gate_changed => match open {
                    true => self.reconcile().await,
                    // The gate stopped reporting: carry on with channel changes alone.
                    false => gate = None,
                },
            }
        }
    }

    /// Close every reader, on process stop.
    pub async fn shutdown_all(&self) {
        let mut readers = self.readers.lock().await;
        for (id, reader) in readers.drain() {
            self.board().remove(&id);
            stop_reader(reader).await;
        }
    }
}

async fn stop_reader(reader: RunningReader) {
    reader.stopping.store(true, Ordering::SeqCst);
    if let Err(e) = reader.reader.shutdown().await {
        tracing::warn!("channel reader did not close cleanly: {e:#}");
    }
    let abort = reader.task.abort_handle();
    if tokio::time::timeout(STOP_TIMEOUT, reader.task).await.is_err() {
        abort.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(&str, &str, &str)]) -> HashMap<String, Running> {
        entries
            .iter()
            .map(|(id, agent, settings)| (id.to_string(), (agent.to_string(), settings.to_string())))
            .collect()
    }

    #[test]
    fn starts_what_is_missing_and_stops_what_is_gone() {
        let steps = plan(&map(&[("a", "dp-a", "t1")]), &map(&[("b", "dp-b", "t2")]));
        assert_eq!(steps, [Step::Start("a".into()), Step::Stop("b".into())]);
    }

    #[test]
    fn restarts_on_a_token_or_agent_change() {
        let running = map(&[("a", "dp-a", "t1"), ("b", "dp-b", "t2")]);
        let desired = map(&[("a", "dp-a", "t1-new"), ("b", "dp-c", "t2")]);
        assert_eq!(plan(&desired, &running), [Step::Restart("a".into()), Step::Restart("b".into())]);
    }

    #[test]
    fn leaves_an_unchanged_reader_alone_even_a_failed_one() {
        let running = map(&[("a", "dp-a", "t1")]);
        assert!(plan(&running.clone(), &running).is_empty());
    }

    #[test]
    fn health_and_status_come_from_the_board() {
        let board = ChannelBoard::default();
        let slot: HealthSlot = Arc::new(RwLock::new(ChannelHealth {
            platform: crate::schema::ChannelPlatform::Telegram,
            state: ChannelState::Failed,
            last_error: Some("Unauthorized".into()),
            failures: 1,
            next_retry_at: None,
        }));
        board.write().unwrap().insert("t".into(), BoardEntry { agent_id: "dp-a".into(), health: slot });
        assert_eq!(health_for(&board, "dp-a").len(), 1);
        assert!(health_for(&board, "dp-b").is_empty());
        let pairing = ChannelPairing::default();
        assert_eq!(
            status_of(&board, &pairing, "t"),
            Some(IntegrationStatus::Failed { last_error: "Unauthorized".into() })
        );
        assert_eq!(status_of(&board, &pairing, "other"), None);

        board.read().unwrap()["t"].health.write().unwrap().state = ChannelState::Running;
        pairing.write().unwrap().insert("t".into(), Pairing::default());
        assert_eq!(
            status_of(&board, &pairing, "t"),
            Some(IntegrationStatus::Pairing { code: None, expires_at: None })
        );
    }

    #[test]
    fn a_pairing_code_can_be_withheld() {
        let expires_at = Some(crate::time::now());
        let status = IntegrationStatus::Pairing { code: Some("ABCD1234".into()), expires_at };
        assert_eq!(status.without_pairing_code(), IntegrationStatus::Pairing { code: None, expires_at });
        assert_eq!(IntegrationStatus::Connecting.without_pairing_code(), IntegrationStatus::Connecting);
    }

    mod gated {
        use std::collections::HashSet;
        use std::sync::Mutex as StdMutex;

        use super::*;
        use crate::integrations::kind::{AgentToolContext, Contribution, IntegrationKind, KindListing};
        use crate::schema::{ChannelPlatform, EventAction, EventDraft, Integration, Requester};
        use crate::storage::secret::SecretStorage;

        /// A channel kind whose reader idles until stopped, counting how often one starts.
        struct IdleChannel {
            started: Arc<std::sync::atomic::AtomicUsize>,
        }

        struct IdleReader;

        #[async_trait::async_trait]
        impl crate::channels::VizierChannel for IdleReader {
            async fn run(&self) -> anyhow::Result<()> {
                std::future::pending().await
            }
        }

        impl IntegrationKind for IdleChannel {
            fn id(&self) -> &'static str {
                "idle-channel"
            }
            fn family(&self) -> IntegrationFamily {
                IntegrationFamily::Channel
            }
            fn listing(&self) -> KindListing {
                KindListing { name: "Idle".into(), description: "test".into(), icon: "idle".into(), fields: crate::integrations::kinds::token_fields() }
            }
            fn validate(&self, _: &str, _: &serde_json::Value) -> std::result::Result<(), String> {
                Ok(())
            }
            fn contribute(&self, _: &Integration, _: &AgentToolContext) -> Contribution {
                Contribution::default()
            }
            fn reader(
                &self,
                _: &Integration,
                _: &str,
                _: &VizierDependencies,
            ) -> Option<(ChannelPlatform, Reader)> {
                self.started.fetch_add(1, Ordering::SeqCst);
                Some((ChannelPlatform::Telegram, Arc::new(IdleReader)))
            }
        }

        /// Open for everything except the readers it was told another node holds.
        #[derive(Default)]
        struct HeldElsewhere(StdMutex<HashSet<String>>);

        impl Gate for HeldElsewhere {
            fn may_run(&self) -> bool {
                true
            }
            fn may_run_for(&self, key: &GateKey) -> bool {
                let GateKey::Reader(id) = key;
                !self.0.lock().unwrap().contains(id)
            }
        }

        async fn save(deps: &VizierDependencies, id: &str, agent: &str) {
            let integration = Integration {
                id: id.into(),
                kind: "idle-channel".into(),
                family: IntegrationFamily::Channel,
                name: id.into(),
                settings: serde_json::json!({"token": id}),
                enabled: true,
                creator: None,
                agents: vec![],
                created_at: crate::time::now(),
                updated_at: crate::time::now(),
                global: false,
                secret_values: Default::default(),
            };
            let event = EventDraft {
                actor: Requester::User("admin".into()),
                action: EventAction::Created,
                fields: vec![],
                session: None,
            };
            deps.storage.save_integration(&integration, Some(agent), &[event]).await.unwrap();
        }

        async fn running(connections: &ChannelConnections) -> Vec<String> {
            let mut ids: Vec<String> = connections.readers.lock().await.keys().cloned().collect();
            ids.sort();
            ids
        }

        #[tokio::test]
        async fn a_closed_key_stops_only_that_integrations_reader() {
            let dir = tempfile::tempdir().unwrap();
            let config = crate::config::VizierConfig {
                workspace: dir.path().to_string_lossy().to_string(),
                ..Default::default()
            };
            let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let kind = Arc::new(IdleChannel { started: started.clone() });
            let deps = VizierDependencies::with_kinds(config, vec![kind]).await.unwrap();
            save(&deps, "conn-a", "agent-a").await;
            save(&deps, "conn-b", "agent-b").await;

            let gate = Arc::new(HeldElsewhere::default());
            let connections = ChannelConnections::new(deps.clone(), gate.clone());
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a", "conn-b"]);
            assert_eq!(started.load(Ordering::SeqCst), 2);

            gate.0.lock().unwrap().insert("conn-b".into());
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a"]);
            assert_eq!(started.load(Ordering::SeqCst), 2, "the open reader was left alone");

            gate.0.lock().unwrap().clear();
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a", "conn-b"]);
            assert_eq!(started.load(Ordering::SeqCst), 3);
        }

        /// Says no to the first question and opens right after it, as a lease won at once does.
        struct OpensOnceAsked {
            asked: AtomicBool,
            changes: tokio::sync::watch::Sender<u64>,
        }

        impl Gate for OpensOnceAsked {
            fn may_run(&self) -> bool {
                true
            }
            fn may_run_for(&self, _: &GateKey) -> bool {
                let open = self.asked.swap(true, Ordering::SeqCst);
                if !open {
                    self.changes.send_modify(|n| *n += 1);
                }
                open
            }
            fn changes(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
                Some(self.changes.subscribe())
            }
        }

        #[tokio::test]
        async fn a_gate_that_opens_during_the_first_look_still_starts_the_reader() {
            let dir = tempfile::tempdir().unwrap();
            let config = crate::config::VizierConfig {
                workspace: dir.path().to_string_lossy().to_string(),
                ..Default::default()
            };
            let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let kind = Arc::new(IdleChannel { started: started.clone() });
            let deps = VizierDependencies::with_kinds(config, vec![kind]).await.unwrap();
            save(&deps, "conn-a", "agent-a").await;

            let gate = OpensOnceAsked { asked: AtomicBool::new(false), changes: tokio::sync::watch::channel(0).0 };
            let readers = crate::channels::ChannelReaders::new(deps, Arc::new(gate));
            let wait_for_start = async {
                while started.load(Ordering::SeqCst) == 0 {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            tokio::select! {
                _ = readers.run() => panic!("the channel watcher stopped"),
                done = tokio::time::timeout(Duration::from_secs(5), wait_for_start) => {
                    done.expect("the reader starts once its gate opens");
                }
            }
            readers.shutdown().await;
        }

        async fn idle(agents: &[&str]) -> (VizierDependencies, Arc<std::sync::atomic::AtomicUsize>, tempfile::TempDir) {
            let dir = tempfile::tempdir().unwrap();
            let config = crate::config::VizierConfig {
                workspace: dir.path().to_string_lossy().to_string(),
                ..Default::default()
            };
            let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let kind = Arc::new(IdleChannel { started: started.clone() });
            let deps = VizierDependencies::with_kinds(config, vec![kind]).await.unwrap();
            for agent in agents {
                save(&deps, &format!("conn-{agent}"), agent).await;
            }
            (deps, started, dir)
        }

        #[tokio::test]
        async fn install_integrations_stop_every_reader_of_a_channel_that_is_off() {
            let (deps, started, _dir) = idle(&["a", "b"]).await;
            let connections = ChannelConnections::new(deps.clone(), Arc::new(crate::runtime::AlwaysYes));
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a", "conn-b"]);

            deps.storage.set_kind_on("idle-channel", "Idle", false, "root").await.unwrap();
            connections.reconcile().await;
            assert!(running(&connections).await.is_empty());
            assert!(deps.storage.get_integration("conn-a").await.unwrap().unwrap().enabled, "its setup is kept");

            deps.storage.set_kind_on("idle-channel", "Idle", true, "root").await.unwrap();
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a", "conn-b"]);
            assert_eq!(started.load(Ordering::SeqCst), 4);
        }

        /// Storage is written directly, so no event is published: the lost-event case.
        #[tokio::test]
        async fn install_integrations_reach_the_readers_without_the_event() {
            let (deps, _, _dir) = idle(&["a"]).await;
            let connections = Arc::new(ChannelConnections::new(deps.clone(), Arc::new(crate::runtime::AlwaysYes)));
            let watching = tokio::spawn(connections.clone().watch());
            for (on, expected) in [(true, 1), (false, 0), (true, 1)] {
                deps.storage.set_kind_on("idle-channel", "Idle", on, "root").await.unwrap();
                tokio::time::timeout(Duration::from_secs(5), async {
                    while running(&connections).await.len() != expected {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .unwrap_or_else(|_| panic!("on: {on}"));
            }
            watching.abort();
        }

        #[tokio::test]
        async fn install_integrations_that_cannot_be_read_leave_running_readers_and_start_none() {
            let (deps, _, _dir) = idle(&["a"]).await;
            let connections = ChannelConnections::new(deps.clone(), Arc::new(crate::runtime::AlwaysYes));
            connections.reconcile().await;
            save(&deps, "conn-b", "b").await;
            rusqlite::Connection::open(std::path::Path::new(&deps.config.workspace).join(".runtime/vizier.db"))
                .unwrap()
                .execute_batch("DROP TABLE integration_kind_off")
                .unwrap();
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a"]);
        }

        async fn refer(deps: &VizierDependencies, agent: &str) {
            let mut bot = deps.storage.get_integration(&format!("conn-{agent}")).await.unwrap().unwrap();
            bot.settings = serde_json::json!({"token": "${secret:BOT}"});
            let event = EventDraft::new(Requester::User("admin".into()), EventAction::Edited);
            deps.storage.save_integration(&bot, None, &[event]).await.unwrap();
        }

        async fn store(deps: &VizierDependencies, agent: &str, value: &str) {
            deps.storage.set_agent_secret(agent, "BOT", value, &Requester::User("ann".into())).await.unwrap();
        }

        async fn tokens(connections: &ChannelConnections) -> Vec<String> {
            let readers = connections.readers.lock().await;
            let mut tokens: Vec<String> = readers.values().map(|r| r.running.1.clone()).collect();
            tokens.sort();
            tokens
        }

        /// Storage is written directly, so nothing announces the secret: the lost-event case.
        #[tokio::test]
        async fn secret_refs_restart_only_the_reader_whose_secret_changed() {
            let (deps, started, _dir) = idle(&["a", "b"]).await;
            refer(&deps, "a").await;
            store(&deps, "a", "one").await;
            let connections = Arc::new(ChannelConnections::new(deps.clone(), Arc::new(crate::runtime::AlwaysYes)));
            let watching = tokio::spawn(connections.clone().watch());
            let until = |wanted: &'static [&'static str], what: &'static str| {
                let connections = connections.clone();
                async move {
                    tokio::time::timeout(Duration::from_secs(5), async {
                        while tokens(&connections).await != wanted {
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                    })
                    .await
                    .unwrap_or_else(|_| panic!("{what}"));
                }
            };
            until(&[r#"{"token":"conn-b"}"#, r#"{"token":"one"}"#], "both run").await;
            assert_eq!(started.load(Ordering::SeqCst), 2);

            store(&deps, "a", "two").await;
            until(&[r#"{"token":"conn-b"}"#, r#"{"token":"two"}"#], "replaced").await;
            assert_eq!(started.load(Ordering::SeqCst), 3, "the other reader was left alone");

            let ann = Requester::User("ann".into());
            deps.storage.delete_agent_secret("a", "BOT", &ann).await.unwrap();
            until(&[r#"{"token":"conn-b"}"#], "deleted").await;
            store(&deps, "a", "three").await;
            until(&[r#"{"token":"conn-b"}"#, r#"{"token":"three"}"#], "added again").await;
            assert_eq!(started.load(Ordering::SeqCst), 4);
            watching.abort();
        }

        #[tokio::test]
        async fn secret_refs_that_cannot_be_read_leave_running_readers_and_start_none() {
            let (deps, _, _dir) = idle(&["a"]).await;
            refer(&deps, "a").await;
            store(&deps, "a", "one").await;
            let connections = ChannelConnections::new(deps.clone(), Arc::new(crate::runtime::AlwaysYes));
            connections.reconcile().await;
            save(&deps, "conn-b", "b").await;
            rusqlite::Connection::open(std::path::Path::new(&deps.config.workspace).join(".runtime/vizier.db"))
                .unwrap()
                .execute_batch("UPDATE agent_secret SET value = 'broken'")
                .unwrap();
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a"]);
            assert_eq!(tokens(&connections).await, [r#"{"token":"one"}"#]);
        }

        #[tokio::test]
        async fn always_yes_runs_every_reader() {
            let dir = tempfile::tempdir().unwrap();
            let config = crate::config::VizierConfig {
                workspace: dir.path().to_string_lossy().to_string(),
                ..Default::default()
            };
            let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let deps = VizierDependencies::with_kinds(config, vec![Arc::new(IdleChannel { started })])
                .await
                .unwrap();
            save(&deps, "conn-a", "agent-a").await;
            let connections = ChannelConnections::new(deps, Arc::new(crate::runtime::AlwaysYes));
            connections.reconcile().await;
            assert_eq!(running(&connections).await, ["conn-a"]);
        }
    }
}
