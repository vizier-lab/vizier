//! Keeps one agent running (#42, #43).
//!
//! The manager registers an agent's request channel before anything about the agent is
//! built, and hands the receiving end to a supervisor that keeps it across restarts: requests
//! sent while the agent is starting or restarting wait in the channel instead of failing with
//! "not registered". The supervisor builds the agent, runs it, and when either step fails
//! (an error, or a panic in the request loop) records why and tries again with backoff,
//! answering requests with an error while it waits.

use crate::time::Timestamp;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::Result;

use tokio::sync::watch;
use tokio::time::Instant;

use crate::agents::agent::VizierAgent;
use crate::agents::memory_ops;
use crate::agents::process::agent_process;
use crate::channels::connections::{ChannelBoard, health_for};
use crate::config::provider::ProviderId;
use crate::dependencies::VizierDependencies;
use crate::embedding::VizierEmbedder;
use crate::indexer::VizierIndexer;
use crate::schema::{
    AgentConfig, AgentHealthStatus, AgentId, AgentRunState, ErrorKind, VizierResponse,
    VizierResponseContent,
};
use crate::storage::memory::MemoryStorage;
use crate::storage::provider::ProviderStorage;
use crate::storage::state::StateStorage;
use crate::transport::VizierRequestEnvelope;

const RESTART_BASE: Duration = Duration::from_secs(2);
const RESTART_MAX: Duration = Duration::from_secs(300);
/// An agent (or a channel reader) that ran this long before failing starts its backoff over.
pub(crate) const HEALTHY_RUN: Duration = Duration::from_secs(60);

/// How long to wait before the next restart, after `failures` failures in a row.
pub(crate) fn restart_delay(failures: u32) -> Duration {
    RESTART_BASE
        .saturating_mul(1u32 << failures.saturating_sub(1).min(16))
        .min(RESTART_MAX)
}

/// A ready notification is worth recording when this build downloaded something, or the
/// supervisor is recovering from a failure episode. A download-less quick restart (a config
/// save, an update) is only live setup, never inbox noise.
fn records_ready(setup_downloaded: bool, failures: u32) -> bool {
    setup_downloaded || failures > 0
}

/// What a requested stop of an agent's instance is for, set before the stop: its running turns
/// end differently. A replacement (an update, a restart) resumes them on the next instance here,
/// a delete ends them for good, and a hand-over leaves them as stored for the agent's next owner,
/// on another node, to resume.
///
/// It also carries the drain a hand-over may start with: while draining, the agent finishes the
/// turns it is running but starts no new one, so the next owner takes it with nothing cut short.
#[derive(Debug, Clone, Default)]
pub struct StopMode(Arc<StopState>);

#[derive(Debug)]
pub struct StopState {
    mode: std::sync::atomic::AtomicU8,
    draining: std::sync::atomic::AtomicBool,
    /// How many turns the agent's process is running, kept by the process.
    running: watch::Sender<usize>,
}

impl Default for StopState {
    fn default() -> Self {
        Self {
            mode: std::sync::atomic::AtomicU8::new(StopMode::REPLACE),
            draining: std::sync::atomic::AtomicBool::new(false),
            running: watch::channel(0).0,
        }
    }
}

impl StopMode {
    const REPLACE: u8 = 0;
    const DELETE: u8 = 1;
    const HAND_OVER: u8 = 2;

    pub fn delete(&self) {
        self.0.mode.store(Self::DELETE, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn hand_over(&self) {
        self.0.mode.store(Self::HAND_OVER, std::sync::atomic::Ordering::SeqCst);
    }

    fn get(&self) -> u8 {
        self.0.mode.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Finish the running turns and start no new one.
    pub fn start_draining(&self) {
        self.0.draining.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_draining(&self) -> bool {
        self.0.draining.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Record how many turns the process runs now.
    pub fn set_running(&self, turns: usize) {
        self.0.running.send_if_modified(|running| std::mem::replace(running, turns) != turns);
    }

    /// Follows how many turns the process runs.
    pub fn running(&self) -> watch::Receiver<usize> {
        self.0.running.subscribe()
    }

    pub fn is_replace(&self) -> bool {
        self.get() == Self::REPLACE
    }

    pub fn is_hand_over(&self) -> bool {
        self.get() == Self::HAND_OVER
    }
}

/// A failure opens a notification episode only when none is open and the stop was not asked
/// for by delete, hand-over or shutdown. Retries reuse the episode; a requested stop is not news.
fn opens_failure_episode(episode_open: bool, leaving: bool, shut_down: bool) -> bool {
    !episode_open && !leaving && !shut_down
}

/// What it takes to run an agent, built before anything already running is stopped.
pub struct BuiltAgent {
    agent: Arc<VizierAgent>,
    indexer: Option<VizierIndexer>,
    /// One id per build; keys its ready notification.
    pub build_id: String,
    /// Whether this build started at least one model/embedding/voice download.
    pub setup_downloaded: bool,
}

impl BuiltAgent {
    /// Everything that can fail about starting an agent: pulling an Ollama model, building
    /// the embedder and indexer, and the agent itself (provider, tools, skills).
    ///
    /// Wraps [`Self::build_quietly`] so the agent's setup shows up in the WebUI from the
    /// moment a build starts — a boot build or a form submit. The guard reports a failure
    /// if this future is dropped or panics, so the WebUI never keeps a stale "building".
    pub async fn build(
        deps: &VizierDependencies,
        agent_id: &AgentId,
        config: &AgentConfig,
    ) -> Result<Self> {
        let guard = deps.setup.build_started(
            agent_id,
            config.name.clone(),
            config.owner_id.clone(),
            format!("Building agent '{}'", config.name),
        );
        let result = Self::build_quietly(deps, agent_id, config).await;
        match &result {
            Ok(_) => guard.finished(),
            Err(e) => guard.failed(format!("{e:#}")),
        }
        result
    }

    /// The build without a setup entry of its own, for the supervisor's retries: an agent
    /// that keeps failing would otherwise flash "Building agent" at every backoff. Any model
    /// download it starts still reports itself.
    pub async fn build_quietly(
        deps: &VizierDependencies,
        agent_id: &AgentId,
        config: &AgentConfig,
    ) -> Result<Self> {
        let build_id = uuid::Uuid::new_v4().to_string();
        let before = deps.setup.download_epoch(agent_id);
        let (agent, indexer) = Self::assemble(deps, agent_id, config).await?;
        let setup_downloaded = deps.setup.download_epoch(agent_id) > before;
        Ok(Self {
            agent,
            indexer,
            build_id,
            setup_downloaded,
        })
    }

    /// The parts a build produces, with no setup bookkeeping of its own.
    async fn assemble(
        deps: &VizierDependencies,
        agent_id: &AgentId,
        config: &AgentConfig,
    ) -> Result<(Arc<VizierAgent>, Option<VizierIndexer>)> {
        for (provider, model, _) in config.models_in_use() {
            if provider != ProviderId::OLLAMA {
                continue;
            }
            match pull_model(deps, agent_id, &model).await {
                Ok(()) => {}
                Err(e) if config.is_chat_model(&provider, &model) => return Err(e),
                // Only the runs that use this model fail; the agent still chats.
                Err(e) => tracing::warn!(agent_id, model, "could not get a model: {e}"),
            }
        }

        let indexer = build_indexer(deps, agent_id, config).await?;
        let agent =
            Arc::new(VizierAgent::new(agent_id.clone(), deps, config, indexer.clone()).await?);
        Ok((agent, indexer))
    }
}

async fn pull_model(deps: &VizierDependencies, agent_id: &AgentId, model: &str) -> Result<()> {
    // The `ollama` built-in's base URL: saved, `OLLAMA_BASE_URL`, or the default.
    let resolved =
        crate::llm::resolve::resolve(deps, &ProviderId::OLLAMA, model, &Default::default()).await?;
    crate::utils::ollama::ollama_pull_model(
        &resolved.base_url,
        model,
        &deps.setup,
        agent_id,
        crate::setup::DownloadKind::Model,
    )
    .await
}

async fn build_indexer(
    deps: &VizierDependencies,
    agent_id: &AgentId,
    config: &AgentConfig,
) -> Result<Option<VizierIndexer>> {
    let (emb_settings, _idx_cfg) = match (&config.embedding, &config.indexer) {
        (Some(e), Some(i)) => (e, i),
        _ => return Ok(None),
    };

    let embedder = Arc::new(
        VizierEmbedder::from_agent_settings(emb_settings, deps, &deps.config.workspace, agent_id)
            .await?,
    );
    let opened = crate::indexer::open(deps.sql.clone(), embedder).await?;
    note_index_dimension(deps, agent_id, opened.dimension, opened.keeps_legacy_table).await;
    Ok(Some(opened.indexer))
}

/// The width this agent's memories were last embedded at. A different one means it now writes to
/// another `vec0` table (one per dimension), where none of its passages exist yet — so its stored
/// passage coordinates are dropped and this start reindexes the corpus, which is what
/// `reconcile_agent_passages` does for a document with no rows.
async fn note_index_dimension(
    deps: &VizierDependencies,
    agent_id: &AgentId,
    dim: usize,
    legacy_table: bool,
) {
    let key = format!("memory.index_dimension.{agent_id}");
    let last = match deps.storage.get_state(key.clone()).await {
        Ok(Some(value)) => value.as_u64(),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(agent_id, "could not read the memory index dimension: {e}");
            return;
        }
    };
    if last == Some(dim as u64) {
        return;
    }
    // A first record on the original table is an upgrade: its vectors are already where it looks,
    // so nothing is dropped. Any other first record may have left vectors in another width's table,
    // and a new agent simply has no rows to drop.
    let fresh_on_legacy = last.is_none() && legacy_table;
    if !fresh_on_legacy && let Err(e) = deps.storage.reset_agent_passages(agent_id).await {
        tracing::warn!(
            agent_id,
            "could not reset memory passages after an embedding change; semantic search stays \
             empty until the next start: {e}"
        );
        return;
    }
    if let Err(e) = deps.storage.save_state(key, serde_json::json!(dim)).await {
        tracing::warn!(agent_id, "could not record the memory index dimension: {e}");
    }
}

/// The supervisor's view of its agent, read by `HealthCheck`.
#[derive(Debug, Clone, Default)]
pub struct AgentStatus {
    pub state: AgentRunState,
    pub last_error: Option<String>,
    pub failures: u32,
    pub next_retry_at: Option<Timestamp>,
    pub model: Option<crate::schema::AgentModelInfo>,
    pub warnings: Vec<String>,
}

pub type SharedStatus = Arc<RwLock<AgentStatus>>;

/// The agent instance a supervisor is running right now, if any: what an integration refresh
/// or status query reaches without going through the request queue.
pub type CurrentAgent = Arc<RwLock<Option<Arc<VizierAgent>>>>;

impl AgentStatus {
    /// `channels` are the readers of the connections attached to the agent, which run
    /// whatever state the agent is in.
    ///
    /// `failures` are the connections' last session failures: an agent whose model sits on such
    /// a connection reports the cause while staying available, until a sign-in clears it.
    pub fn health(
        status: &SharedStatus,
        board: &ChannelBoard,
        failures: &crate::llm::sso::SessionFailures,
        agent_id: &AgentId,
    ) -> AgentHealthStatus {
        let status = status.read().unwrap_or_else(|p| p.into_inner()).clone();
        let session_failure = status
            .model
            .as_ref()
            .and_then(|model| failures.get(&model.provider));
        AgentHealthStatus {
            channels: health_for(board, agent_id),
            agent_id: agent_id.clone(),
            alive: status.state == AgentRunState::Running,
            live: false,
            state: status.state,
            last_error: status.last_error,
            failures: status.failures,
            next_retry_at: status.next_retry_at,
            model: status.model,
            warnings: status.warnings,
            session_failure,
        }
    }
}

/// Change the agent's status and publish the new health view.
///
/// The view is what a gateway reads, so it has to follow every change of the agent's state.
fn set_status(
    deps: &crate::dependencies::VizierDependencies,
    agent_id: &AgentId,
    status: &SharedStatus,
    f: impl FnOnce(&mut AgentStatus),
) {
    f(&mut status.write().unwrap_or_else(|p| p.into_inner()));
    let health = AgentStatus::health(status, &deps.channel_board, &deps.sso_failures, agent_id);
    crate::agents::views::publish_health(deps, agent_id, &health);
}

pub struct Supervisor {
    pub agent_id: AgentId,
    pub deps: VizierDependencies,
    pub config: AgentConfig,
    pub recv: crate::transport::Inbox,
    pub shutdown_rx: watch::Receiver<bool>,
    /// What the stop in progress is for (see `AgentProcess::stop_mode`).
    pub stop_mode: StopMode,
    pub status: SharedStatus,
    pub current: CurrentAgent,
}

impl Supervisor {
    /// Run the agent until shut down, restarting it whenever building or running it fails.
    /// `prebuilt` is used for the first run, so an update can build before it swaps.
    pub async fn run(mut self, mut prebuilt: Option<BuiltAgent>) {
        let mut failures: u32 = 0;
        // The failure episode a start-failure notification belongs to: opened at the first
        // failure after a successful start, reused by retries, cleared on a successful start.
        let mut failure_episode: Option<String> = None;
        loop {
            let built = match prebuilt.take() {
                Some(built) => Ok(built),
                None => {
                    set_status(&self.deps, &self.agent_id, &self.status, |s| s.state = AgentRunState::Starting);
                    tokio::select! {
                        built = async {
                            if failures == 0 {
                                BuiltAgent::build(&self.deps, &self.agent_id, &self.config).await
                            } else {
                                BuiltAgent::build_quietly(&self.deps, &self.agent_id, &self.config)
                                    .await
                            }
                        } => built,
                        _ = wait_for_shutdown(&mut self.shutdown_rx) => break,
                    }
                }
            };

            let error = match built {
                Ok(built) => {
                    if failures > 0 {
                        tracing::info!(agent_id = %self.agent_id, "agent recovered");
                    }
                    let info = built.agent.model_info();
                    let choice = built.agent.model_choice();
                    let model = Some(crate::schema::AgentModelInfo {
                        provider: choice.provider.clone(),
                        model: choice.model.clone(),
                        context_window: info.context_window,
                        max_output: info.max_output,
                        context_source: info.context_source,
                        effort: built.agent.chat_effort(),
                    });
                    let warnings = built.agent.health_warnings();
                    set_status(&self.deps, &self.agent_id, &self.status, |s| {
                        *s = AgentStatus {
                            state: AgentRunState::Running,
                            failures: s.failures,
                            model,
                            warnings,
                            ..Default::default()
                        }
                    });
                    // After the agent is Running: a build that downloaded something, or a
                    // retry that recovered from a failure, closes the loop for the person.
                    if records_ready(built.setup_downloaded, failures) {
                        self.deps
                            .notifications
                            .agent_ready(
                                &self.agent_id,
                                &built.build_id,
                                &self.config.name,
                                crate::time::now(),
                            )
                            .await;
                    }
                    failure_episode = None;
                    let started = Instant::now();
                    match self.run_once(built).await {
                        Ok(()) => break,
                        Err(e) => {
                            if started.elapsed() >= HEALTHY_RUN {
                                failures = 0;
                            }
                            format!("agent stopped unexpectedly: {e}")
                        }
                    }
                }
                Err(e) => format!("agent failed to start: {e:#}"),
            };

            failures += 1;
            let wait = restart_delay(failures);
            tracing::error!(
                agent_id = %self.agent_id,
                failures,
                retry_in_secs = wait.as_secs(),
                "{error}"
            );
            set_status(&self.deps, &self.agent_id, &self.status, |s| {
                *s = AgentStatus {
                    state: AgentRunState::Failed,
                    last_error: Some(error.clone()),
                    failures,
                    next_retry_at: chrono::Duration::from_std(wait)
                        .ok()
                        .map(|w| crate::time::now() + w),
                    ..Default::default()
                }
            });

            // One notification per failure episode. A retry that keeps failing is the same
            // episode; a successful start cleared it, so a later failure is a new one.
            if opens_failure_episode(
                failure_episode.is_some(),
                !self.stop_mode.is_replace(),
                self.is_shut_down(),
            ) {
                let episode = uuid::Uuid::new_v4().to_string();
                self.deps
                    .notifications
                    .agent_start_failed(
                        &self.agent_id,
                        &episode,
                        &error,
                        Some(wait.as_secs() as i64),
                        crate::time::now(),
                    )
                    .await;
                failure_episode = Some(episode);
            }

            if !self.wait_to_retry(wait, &error).await {
                break;
            }
        }
        set_status(&self.deps, &self.agent_id, &self.status, |s| s.state = AgentRunState::Stopped);
    }

    /// Serve requests with a built agent until it stops. `Ok` is a requested stop (shutdown,
    /// or the request channel closed by a delete); `Err` is anything else, a panic included.
    async fn run_once(&mut self, built: BuiltAgent) -> Result<()> {
        let BuiltAgent { agent, indexer, .. } = built;
        // Runs for every agent, indexer or not: an agent with no embedding config still has an
        // identity, and the seed must not depend on a capability the agent may not have.
        self.start_memory_maintenance(indexer.as_ref());
        let memory_ops = self.start_memory_ops(indexer.as_ref()).await;

        *self.current.write().unwrap_or_else(|p| p.into_inner()) = Some(agent.clone());
        // An integration saved while the agent was being built may not be in what it read;
        // one refresh catches it up, reusing everything that didn't change.
        tokio::spawn({
            let agent = agent.clone();
            async move { agent.refresh_integrations().await }
        });

        // Its own task, so a panic in the request loop ends this run instead of the supervisor.
        // Aborted with the supervisor (a stop that timed out), rather than detached (#52).
        let mut process = AbortOnDrop(tokio::spawn(agent_process(
            agent,
            self.agent_id.clone(),
            self.deps.clone(),
            self.config.clone(),
            indexer,
            self.recv.clone(),
            self.shutdown_rx.clone(),
            self.stop_mode.clone(),
        )));
        let result = (&mut process.0).await;
        *self.current.write().unwrap_or_else(|p| p.into_inner()) = None;

        if let Some(handle) = memory_ops {
            // Aborting the handler drops its inbox, which ends the subscription.
            handle.abort();
        }

        match result {
            Ok(Ok(())) if self.is_shut_down() || self.recv.is_disconnected() => Ok(()),
            Ok(Ok(())) => Err(anyhow::anyhow!("request loop ended")),
            Ok(Err(e)) => Err(e),
            Err(e) if e.is_panic() => Err(anyhow::anyhow!("request loop panicked")),
            Err(e) => Err(e.into()),
        }
    }

    /// The identity seed, and — when the agent has an indexer — the one-time passage
    /// conversion. Runs for **every** agent: an identity is not conditional on embeddings, so
    /// the seed uses a no-op indexer when there is none and leaves the passages to a later
    /// reconcile.
    fn start_memory_maintenance(&self, indexer: Option<&VizierIndexer>) {
        let storage = self.deps.storage.clone();
        let agent_id = self.agent_id.clone();
        let limits = self.config.chunking.clone();
        let legacy_core = self.config.core.clone();
        let idx = indexer.cloned();

        // One-time passage conversion for this agent's existing corpus.
        //
        // It lives here, and not in `dependencies.rs` where every other migration lives,
        // because **the indexer does not exist there**: it is built per agent from that
        // agent's own embedding config, which is why the two memory migrations in
        // `dependencies.rs` pass `NoopIndexer` and leave semantic search to catch up (research
        // Decision 8). It must also use *this* agent's indexer rather than any shared one,
        // since two agents configured with different embedding models write into one
        // fixed-dimension vector table.
        //
        // Spawned detached rather than awaited, so the agent serves requests throughout.
        // It holds neither the agent's request channel nor the sqlite write lock for
        // the duration: `reconcile_all_passages` takes the connection lock per statement and
        // yields between bundles.
        tokio::spawn(async move {
            use crate::indexer::noop::NoopIndexer;

            // Seed `core/soul` before the reconcile, in the same task, so the identity
            // document's passages are converted on this start rather than the next one — an
            // identity that exists but is unsearchable is the one document this could least
            // afford to degrade. A failure is logged and retried next
            // start; the agent keeps serving either way.
            let noop;
            let seed_indexer = match &idx {
                Some(indexer) => indexer,
                None => {
                    noop = VizierIndexer::build(NoopIndexer);
                    &noop
                }
            };
            match storage
                .seed_identity(&agent_id, legacy_core, seed_indexer, &limits)
                .await
            {
                Ok(true) => tracing::info!(agent_id, "seeded the identity memory at core/soul"),
                Ok(false) => {}
                Err(e) => tracing::warn!(
                    agent_id,
                    "failed to seed the identity memory; it is retried on the next start: {e}"
                ),
            }

            // Passages are this agent's own; with no indexer there is nothing to convert with,
            // and the next start that has one catches the whole corpus up.
            let Some(idx) = idx else { return };
            let started = std::time::Instant::now();
            match storage
                .reconcile_agent_passages(&agent_id, &limits, &idx)
                .await
            {
                // FR-042: counts processed, counts failed, and the reason for each failure —
                // the reasons are logged per document by the reconcile itself. Silent when
                // there was nothing to do, which is every start after the first.
                Ok((0, 0)) => {}
                Ok((converted, failed)) => tracing::info!(
                    agent_id,
                    converted,
                    failed,
                    elapsed_ms = started.elapsed().as_millis() as u64,
                    "memory passage conversion finished"
                ),
                Err(e) => tracing::warn!(
                    agent_id,
                    "memory passage conversion failed; memories stay readable and are \
                     retried on the next start: {e}"
                ),
            }
        });
    }

    /// The memory-op channel and handler, for an agent with an indexer.
    async fn start_memory_ops(
        &self,
        indexer: Option<&VizierIndexer>,
    ) -> Option<tokio::task::JoinHandle<()>> {
        let idx = indexer?.clone();
        let agent_id = self.agent_id.clone();

        let rx = match self.deps.transport.register_memory_op(agent_id.clone()).await {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!(agent_id = %agent_id, "memory operations are unavailable: {e}");
                return None;
            }
        };
        let storage = (*self.deps.storage).clone();
        let settings = memory_ops::MemoryOpSettings {
            chunking: self.config.chunking.clone(),
            limits: self.config.limits.clone(),
            per_document: self.config.auto_context.per_document,
        };
        Some(tokio::spawn(async move {
            if let Err(e) =
                memory_ops::handle_memory_ops(rx, idx, agent_id, storage, settings).await
            {
                tracing::error!("memory_ops handler exited with error: {}", e);
            }
        }))
    }

    /// Wait out the backoff, answering each request that arrives with `error` rather than
    /// leaving it queued behind an agent that may stay down. `false` when the supervisor
    /// should stop instead of retrying.
    async fn wait_to_retry(&mut self, wait: Duration, error: &str) -> bool {
        let deadline = tokio::time::sleep(wait);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _ = &mut deadline => return true,
                _ = wait_for_shutdown(&mut self.shutdown_rx) => return false,
                envelope = self.recv.recv_request() => match envelope {
                    Ok(envelope) => reject(envelope, error).await,
                    Err(_) => return false,
                },
            }
        }
    }

    fn is_shut_down(&self) -> bool {
        *self.shutdown_rx.borrow() || self.shutdown_rx.has_changed().is_err()
    }
}

/// A task that is aborted when its handle is dropped, instead of carrying on detached.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Resolves once a stop is requested, or the sender is gone (nobody can request one).
async fn wait_for_shutdown(shutdown_rx: &mut watch::Receiver<bool>) {
    let _ = shutdown_rx.wait_for(|stop| *stop).await;
}

async fn reject(envelope: VizierRequestEnvelope, error: &str) {
    tracing::debug!(agent_id = %envelope.session.0, "rejecting request while the agent is down");
    if let Some(tx) = envelope.response_tx {
        let _ = tx
            .send_async(VizierResponse {
                timestamp: crate::time::now(),
                content: VizierResponseContent::Error {
                    kind: ErrorKind::AgentUnavailable,
                    message: format!(
                        "{}. It is restarted automatically; try again later.",
                        error.trim_end_matches('.')
                    ),
                },
                ..Default::default()
            })
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lightest `VizierDependencies` this crate's tests build: a real workspace in a temp
    /// dir. `set_status` publishes the health view through it, so the tests need one.
    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        (VizierDependencies::new(config).await.unwrap(), dir)
    }

    #[test]
    fn a_ready_notification_needs_a_download_or_a_recovery() {
        assert!(
            !records_ready(false, 0),
            "a download-less quick restart is silent"
        );
        assert!(
            records_ready(true, 0),
            "a build that downloaded something is news"
        );
        assert!(
            records_ready(false, 2),
            "recovering from a failure closes the loop"
        );
    }

    /// T054: an agent whose connection's session ended stays available and says why, and the
    /// next successful sign-in clears it with no restart.
    #[tokio::test]
    async fn health_reports_an_ended_session_until_a_sign_in_clears_it() {
        use crate::config::provider::ProviderId;
        use crate::llm::sso::{SessionFailures, SsoError};

        let (deps, _dir) = deps().await;
        let board: ChannelBoard = Default::default();
        let failures = SessionFailures::default();
        let status: SharedStatus = Default::default();
        let agent: AgentId = "agent-1".into();
        set_status(&deps, &agent, &status, |s| {
            s.state = AgentRunState::Running;
            s.model = Some(crate::schema::AgentModelInfo {
                provider: ProviderId::AMAZON_BEDROCK_SSO,
                model: "amazon.nova-lite-v1:0".into(),
                context_window: None,
                max_output: None,
                context_source: crate::llm::ContextSource::Catalogue,
                effort: None,
            });
        });

        // Nothing wrong yet: a running agent with no failure to report.
        let healthy = AgentStatus::health(&status, &board, &failures, &agent);
        assert!(healthy.alive && healthy.session_failure.is_none());

        // The session ended: the agent is still available, and health names the cause.
        failures.record(&ProviderId::AMAZON_BEDROCK_SSO, &SsoError::SessionExpired.to_string());
        let broken = AgentStatus::health(&status, &board, &failures, &agent);
        assert!(broken.alive, "an ended session never takes the agent down");
        assert_eq!(broken.state, AgentRunState::Running);
        let message = broken.session_failure.expect("the session cause is reported");
        assert!(message.contains("the AWS SSO session has ended"), "{message}");
        assert!(message.contains("sign in again"), "{message}");

        // A successful sign-in clears it: the next health read is clean, no restart involved.
        failures.clear(&ProviderId::AMAZON_BEDROCK_SSO);
        assert!(
            AgentStatus::health(&status, &board, &failures, &agent)
                .session_failure
                .is_none()
        );
    }

    /// A failure on the other Bedrock provider is not this agent's problem.
    #[tokio::test]
    async fn a_failure_on_another_provider_is_not_reported_on_this_agent() {
        use crate::config::provider::ProviderId;
        use crate::llm::sso::{SessionFailures, SsoError};

        let (deps, _dir) = deps().await;
        let board: ChannelBoard = Default::default();
        let failures = SessionFailures::default();
        let status: SharedStatus = Default::default();
        let agent: AgentId = "agent-1".into();
        set_status(&deps, &agent, &status, |s| {
            s.state = AgentRunState::Running;
            s.model = Some(crate::schema::AgentModelInfo {
                provider: ProviderId::AMAZON_BEDROCK,
                model: "amazon.nova-lite-v1:0".into(),
                context_window: None,
                max_output: None,
                context_source: crate::llm::ContextSource::Catalogue,
                effort: None,
            });
        });
        failures.record(
            &ProviderId::AMAZON_BEDROCK_SSO,
            &SsoError::SessionExpired.to_string(),
        );

        assert!(
            AgentStatus::health(&status, &board, &failures, &agent)
                .session_failure
                .is_none()
        );
    }

    #[test]
    fn one_failure_episode_per_streak_and_never_for_a_requested_stop() {
        assert!(opens_failure_episode(false, false, false));
        assert!(
            !opens_failure_episode(true, false, false),
            "a retry reuses the episode"
        );
        assert!(
            !opens_failure_episode(false, true, false),
            "delete is not news"
        );
        assert!(
            !opens_failure_episode(false, false, true),
            "shutdown is not news"
        );
    }
}
