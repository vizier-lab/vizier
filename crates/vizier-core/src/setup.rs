//! Live "setup state" for an agent's build, shown in the WebUI.
//!
//! `BuiltAgent::build` marks an agent as building and every model download it triggers
//! (an Ollama pull, a fastembed model, a Whisper or Kokoro archive) reports into this
//! board as it runs. The WebUI polls `GET /api/v1/utils/setup-state` and renders one
//! spinner plus the current message — there is no progress in the console.
//!
//! Entries are self-cleaning, so nothing has to remember to remove them: a `ready` or
//! `failed` setup lingers for [`TERMINAL_TTL`] and is dropped on the next read, and an
//! entry with no live build and no active download is dropped immediately.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{Result, VizierError};

/// How long a finished (`ready`/`failed`) setup lingers for the UI to notice it.
const TERMINAL_TTL: Duration = Duration::from_secs(5);

/// Where an agent's setup currently is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SetupPhase {
    /// Building, nothing to report in detail yet.
    #[default]
    Starting,
    /// At least one model download is running.
    Downloading,
    /// The build finished; the agent is up.
    Ready,
    /// The build failed.
    Failed,
}

/// What kind of artifact a download is fetching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DownloadKind {
    /// The agent's chat model (an Ollama pull).
    Model,
    /// A fastembed local embedding model.
    Embedding,
    /// A Whisper speech-to-text model.
    Stt,
    /// A Kokoro text-to-speech model.
    Tts,
}

/// One in-flight download.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct DownloadStatus {
    pub kind: DownloadKind,
    pub label: String,
    /// Bytes done. `total == 0` means the size is unknown (indeterminate).
    pub completed: u64,
    pub total: u64,
    /// Human status from the source, e.g. `pulling manifest`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One agent's setup, as the WebUI sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SetupState {
    pub agent_id: String,
    /// The agent's display name from the build's config; a create build is not in the agent
    /// store yet, so the panel cannot always resolve it.
    #[serde(default)]
    pub name: String,
    pub phase: SetupPhase,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub downloads: Vec<DownloadStatus>,
    /// The owner of the config being built, never sent: it decides who sees the setup of
    /// an agent that is still being created, so not in storage yet.
    #[serde(skip)]
    #[cfg_attr(feature = "utoipa", schema(ignore))]
    pub owner_id: Option<String>,
}

/// The answer of `GET /api/v1/utils/setup-state`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SetupStates {
    pub setups: Vec<SetupState>,
}

#[derive(Clone)]
struct Entry {
    name: String,
    phase: SetupPhase,
    message: String,
    error: Option<String>,
    downloads: Vec<DownloadStatus>,
    owner_id: Option<String>,
    /// How many downloads this agent has started since the process began. Monotonic, so a
    /// build compares it before and after itself to learn whether *it* downloaded anything; an
    /// overlapping build keeps advancing it, which is right — the agent did download.
    download_epoch: u64,
    /// How many builds are running for this agent (a create build and a supervisor
    /// retry can overlap). The setup only goes terminal when this reaches zero.
    active_builds: u32,
    /// When the entry went `ready`/`failed`, or a lone download failed. Drives the TTL.
    terminal_at: Option<Instant>,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            name: String::new(),
            phase: SetupPhase::Starting,
            message: String::new(),
            error: None,
            downloads: Vec::new(),
            owner_id: None,
            download_epoch: 0,
            active_builds: 0,
            terminal_at: None,
        }
    }
}

/// At most one progress event per agent in this window: `download_file` reports per MiB, which
/// is many a second on a fast link, and a person needs a few a second.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// What the board has told the inbox stream, so progress can be throttled and a setup that
/// went away is announced as cleared exactly once.
#[derive(Default)]
struct Feed {
    last_progress: HashMap<String, Instant>,
    live: std::collections::HashSet<String>,
}

impl Feed {
    /// Whether a progress event for `agent_id` may go out at `now`; records it when it may.
    fn allow_progress(&mut self, agent_id: &str, now: Instant) -> bool {
        match self.last_progress.get(agent_id) {
            Some(last) if now.duration_since(*last) < PROGRESS_INTERVAL => false,
            _ => {
                self.last_progress.insert(agent_id.to_string(), now);
                true
            }
        }
    }
}

/// Shared, in-memory setup state. Cloned onto `VizierDependencies` and read by the API.
///
/// The board is also the **publisher** of the setup view: it owns the state, so it is the
/// one place that writes a copy for the gateways that are not in this process
/// (`specs/048-agent-service-seam` contracts/shared-state-views.md, "The setup board is
/// the publisher"), and of the live events the inbox stream pushes.
#[derive(Clone, Default)]
pub struct SetupBoard {
    entries: Arc<RwLock<HashMap<String, Entry>>>,
    /// Where the setup views are published, once the transport exists.
    publisher: Arc<RwLock<Option<crate::agents::views::Publisher>>>,
    /// Where live setup changes are announced, once the transport exists.
    inbox: Arc<RwLock<Option<crate::transport::VizierTransport>>>,
    feed: Arc<std::sync::Mutex<Feed>>,
    /// One lock per model on disk, see [`SetupBoard::lock_model`].
    model_locks: Arc<std::sync::Mutex<HashMap<PathBuf, ModelLock>>>,
}

#[derive(Clone, Default)]
struct ModelLock {
    lock: Arc<tokio::sync::Mutex<()>>,
    /// The agent that took the lock last, whose download the others are waiting for.
    holder: Arc<std::sync::Mutex<String>>,
}

/// Another agent's download shown on this one while it waits, taken down when the wait ends or
/// is given up.
struct FollowedDownload<'a> {
    board: &'a SetupBoard,
    agent_id: &'a str,
    kind: DownloadKind,
    shown: bool,
}

impl Drop for FollowedDownload<'_> {
    fn drop(&mut self) {
        if self.shown {
            self.board.download_finished(self.agent_id, self.kind);
        }
    }
}

fn upsert(downloads: &mut Vec<DownloadStatus>, kind: DownloadKind) -> &mut DownloadStatus {
    let index = match downloads.iter().position(|d| d.kind == kind) {
        Some(index) => index,
        None => {
            downloads.push(DownloadStatus {
                kind,
                label: String::new(),
                completed: 0,
                total: 0,
                status: String::new(),
                error: None,
            });
            downloads.len() - 1
        }
    };
    &mut downloads[index]
}

/// One running build on the board, from [`SetupBoard::build_started`]. Finish it with
/// [`Self::finished`] or [`Self::failed`]; dropping it unfinished (the build future was
/// cancelled, or it panicked) reports a failure, so the entry can never stay "building".
#[must_use = "dropping the guard reports the build as failed"]
pub struct BuildGuard {
    board: SetupBoard,
    agent_id: String,
    /// The download epoch when this build started.
    start_epoch: u64,
    done: bool,
}

impl BuildGuard {
    /// Whether this build started at least one download.
    pub fn downloaded(&self) -> bool {
        self.board.download_epoch(&self.agent_id) > self.start_epoch
    }

    pub fn finished(mut self) {
        self.done = true;
        self.board.build_finished(&self.agent_id);
    }

    pub fn failed(mut self, error: impl Into<String>) {
        self.done = true;
        self.board.build_failed(&self.agent_id, error);
    }
}

impl Drop for BuildGuard {
    fn drop(&mut self) {
        if !self.done {
            self.board
                .build_failed(&self.agent_id, "the build was stopped before it finished");
        }
    }
}

impl SetupBoard {
    fn with<R>(&self, f: impl FnOnce(&mut HashMap<String, Entry>) -> R) -> R {
        let mut guard = self.entries.write().unwrap_or_else(|p| p.into_inner());
        f(&mut guard)
    }

    /// Publish the setup views from now on. Called once, when the transport exists.
    pub fn install_publisher(&self, publisher: crate::agents::views::Publisher) {
        if let Ok(mut slot) = self.publisher.write() {
            *slot = Some(publisher);
        }
    }

    /// Announce live setup changes on the inbox stream from now on. Called once, when the
    /// transport exists.
    pub fn install_inbox(&self, transport: crate::transport::VizierTransport) {
        if let Ok(mut slot) = self.inbox.write() {
            *slot = Some(transport);
        }
    }

    /// Publish this agent's setup view, so a gateway in another process can read it, and tell
    /// the inbox stream. Every transition goes out at once.
    fn publish(&self, agent_id: &str) {
        self.publish_view(agent_id);
        self.announce(agent_id, false);
    }

    /// Like [`Self::publish`] for a byte count moving: the inbox event is throttled, because
    /// a final state can never be swallowed by it (a finish or a failure goes through `publish`).
    fn publish_progress(&self, agent_id: &str) {
        self.publish_view(agent_id);
        self.announce(agent_id, true);
    }

    fn publish_view(&self, agent_id: &str) {
        let Ok(slot) = self.publisher.read() else {
            return;
        };
        let Some(publisher) = slot.clone() else {
            return;
        };
        let Some(state) = self.snapshot().into_iter().find(|s| s.agent_id == agent_id) else {
            return;
        };
        publisher.publish_setup(agent_id, &state);
    }

    fn announce(&self, agent_id: &str, throttled: bool) {
        use crate::transport::InboxEvent;
        let Some(transport) = self.inbox.read().ok().and_then(|slot| slot.clone()) else {
            return;
        };
        if throttled
            && !self
                .feed
                .lock()
                .map(|mut feed| feed.allow_progress(agent_id, Instant::now()))
                .unwrap_or(true)
        {
            return;
        }
        let state = self.snapshot().into_iter().find(|s| s.agent_id == agent_id);
        let Ok(mut feed) = self.feed.lock() else {
            return;
        };
        match state {
            Some(state) => {
                feed.live.insert(agent_id.to_string());
                let owner_id = state.owner_id.clone();
                transport.publish_inbox_event(InboxEvent::Setup { state, owner_id });
            }
            // The entry went away (a lone download finished): tell the clients once.
            None => {
                feed.last_progress.remove(agent_id);
                if feed.live.remove(agent_id) {
                    transport.publish_inbox_event(InboxEvent::SetupCleared {
                        agent_id: agent_id.to_string(),
                    });
                }
            }
        }
    }

    /// A build for `agent_id` has started. The first one resets its entry; one that overlaps
    /// a build already running only joins it, so it cannot wipe that build's downloads.
    /// `name` is the agent's display name from the config being built. `owner_id` is the
    /// config's owner (see [`SetupState::owner_id`]).
    pub fn build_started(
        &self,
        agent_id: &str,
        name: impl Into<String>,
        owner_id: Option<String>,
        message: impl Into<String>,
    ) -> BuildGuard {
        let name = name.into();
        let start_epoch = self.with(|map| {
            let entry = map.entry(agent_id.to_string()).or_default();
            if !name.is_empty() {
                entry.name = name;
            }
            if owner_id.is_some() {
                entry.owner_id = owner_id;
            }
            if entry.active_builds == 0 {
                entry.phase = SetupPhase::Starting;
                entry.message = message.into();
                entry.error = None;
                entry.downloads.clear();
                entry.terminal_at = None;
            }
            entry.active_builds += 1;
            entry.download_epoch
        });
        self.publish(agent_id);
        BuildGuard {
            board: self.clone(),
            agent_id: agent_id.to_string(),
            start_epoch,
            done: false,
        }
    }

    /// How many downloads this agent has started; a build compares this before and after.
    pub fn download_epoch(&self, agent_id: &str) -> u64 {
        self.with(|map| {
            map.get(agent_id)
                .map(|entry| entry.download_epoch)
                .unwrap_or(0)
        })
    }

    /// A build finished and the agent is up.
    fn build_finished(&self, agent_id: &str) {
        self.with(|map| {
            if let Some(entry) = map.get_mut(agent_id) {
                entry.active_builds = entry.active_builds.saturating_sub(1);
                if entry.active_builds == 0 {
                    entry.phase = SetupPhase::Ready;
                    entry.message = "Agent ready".to_string();
                    entry.terminal_at = Some(Instant::now());
                }
            }
        });
        self.publish(agent_id);
    }

    /// A build failed to start.
    fn build_failed(&self, agent_id: &str, error: impl Into<String>) {
        self.with(|map| {
            if let Some(entry) = map.get_mut(agent_id) {
                entry.active_builds = entry.active_builds.saturating_sub(1);
                if entry.active_builds == 0 {
                    entry.phase = SetupPhase::Failed;
                    entry.message = "Couldn't start agent".to_string();
                    entry.error = Some(error.into());
                    entry.terminal_at = Some(Instant::now());
                }
            }
        });
        self.publish(agent_id);
    }

    /// A download has begun. `label` is what the UI shows, e.g. the model name.
    pub fn download_started(&self, agent_id: &str, kind: DownloadKind, label: impl Into<String>) {
        let label = label.into();
        self.with(|map| {
            let entry = map.entry(agent_id.to_string()).or_default();
            entry.download_epoch += 1;
            entry.phase = SetupPhase::Downloading;
            entry.message = label.clone();
            entry.error = None;
            entry.terminal_at = None;
            let download = upsert(&mut entry.downloads, kind);
            download.label = label;
            download.completed = 0;
            download.total = 0;
            download.status = "starting".to_string();
            download.error = None;
        });
        self.publish(agent_id);
    }

    /// Bytes moved. `total == 0` keeps the download indeterminate.
    pub fn download_progress(
        &self,
        agent_id: &str,
        kind: DownloadKind,
        completed: u64,
        total: u64,
        status: impl Into<String>,
    ) {
        let status = status.into();
        self.with(|map| {
            let Some(entry) = map.get_mut(agent_id) else {
                return;
            };
            let label = entry
                .downloads
                .iter()
                .find(|d| d.kind == kind)
                .map(|d| d.label.clone())
                .unwrap_or_default();
            if !label.is_empty() {
                entry.message = label;
            }
            entry.phase = SetupPhase::Downloading;
            let download = upsert(&mut entry.downloads, kind);
            download.completed = completed;
            if total > 0 {
                download.total = total;
            }
            download.status = status;
        });
        self.publish_progress(agent_id);
    }

    /// A download finished successfully.
    pub fn download_finished(&self, agent_id: &str, kind: DownloadKind) {
        self.with(|map| {
            if let Some(entry) = map.get_mut(agent_id) {
                entry.downloads.retain(|d| d.kind != kind);
            }
        });
        self.publish(agent_id);
    }

    /// A download failed. The failure sticks until the TTL, so the UI can show it.
    pub fn download_failed(&self, agent_id: &str, kind: DownloadKind, error: impl Into<String>) {
        let error = error.into();
        self.with(|map| {
            if let Some(entry) = map.get_mut(agent_id) {
                let download = upsert(&mut entry.downloads, kind);
                download.error = Some(error);
                download.status = "failed".to_string();
                entry.terminal_at = Some(Instant::now());
            }
        });
        self.publish(agent_id);
    }

    /// The lock to hold while `path` is checked for and downloaded. Agents build at the same
    /// time and share their local models, so without it two of them would write one `.part`
    /// file; the one that waits finds the model already there, and shows the running download as
    /// its own until then. It does not count as a download of the waiting agent.
    pub(crate) async fn lock_model(
        &self,
        path: &Path,
        agent_id: &str,
        kind: DownloadKind,
    ) -> tokio::sync::OwnedMutexGuard<()> {
        let ModelLock { lock, holder } = {
            let mut locks = self.model_locks.lock().unwrap_or_else(|p| p.into_inner());
            locks.entry(path.to_path_buf()).or_default().clone()
        };
        let mut followed = FollowedDownload {
            board: self,
            agent_id,
            kind,
            shown: false,
        };
        let acquire = lock.lock_owned();
        tokio::pin!(acquire);
        loop {
            tokio::select! {
                biased;
                guard = &mut acquire => {
                    *holder.lock().unwrap_or_else(|p| p.into_inner()) = agent_id.to_string();
                    return guard;
                }
                _ = tokio::time::sleep(PROGRESS_INTERVAL) => {
                    let from = holder.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    // An agent waiting for itself (a call during its build) already shows it.
                    if from != agent_id && self.follow_download(&from, agent_id, kind) {
                        followed.shown = true;
                    }
                }
            }
        }
    }

    /// Copy the download of `kind` that `from` is running onto `agent_id`. `false` when there
    /// is none.
    fn follow_download(&self, from: &str, agent_id: &str, kind: DownloadKind) -> bool {
        let found = self.with(|map| {
            let download = map
                .get(from)?
                .downloads
                .iter()
                .find(|d| d.kind == kind && d.error.is_none())?
                .clone();
            let entry = map.entry(agent_id.to_string()).or_default();
            entry.phase = SetupPhase::Downloading;
            entry.message = download.label.clone();
            entry.terminal_at = None;
            *upsert(&mut entry.downloads, kind) = download;
            Some(())
        });
        if found.is_some() {
            self.publish_progress(agent_id);
        }
        found.is_some()
    }

    /// Stream `url` into `dest`, reporting progress on this board. The file is written to a
    /// `.part` sibling first, so a cut-off attempt is never mistaken for a complete artifact.
    /// `optional` turns a 404 into `Ok(false)` (a repository that publishes one of two
    /// weight formats). Retries transient failures; the caller owns `download_started`,
    /// `download_finished` and `download_failed`.
    #[allow(clippy::too_many_arguments)]
    pub async fn download_file(
        &self,
        client: &reqwest::Client,
        url: &str,
        dest: &Path,
        agent_id: &str,
        kind: DownloadKind,
        status: &str,
        optional: bool,
    ) -> Result<bool> {
        /// How many bytes a download moves between two progress reports.
        const PROGRESS_STEP: u64 = 1024 * 1024;

        let part = dest.with_extension("part");
        let max_retries = 100u32;
        let mut last_err: Option<VizierError> = None;

        for attempt in 1..=max_retries {
            let _ = std::fs::remove_file(&part);

            let response = match client.get(url).send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = Some(VizierError(format!("download {status}: {e}")));
                    tracing::warn!("Download attempt {attempt}/{max_retries} failed: {e}");
                    if attempt < max_retries {
                        tokio::time::sleep(std::time::Duration::from_secs(2 * attempt as u64))
                            .await;
                    }
                    continue;
                }
            };

            if response.status() == reqwest::StatusCode::NOT_FOUND && optional {
                return Ok(false);
            }
            if !response.status().is_success() {
                let code = response.status();
                last_err = Some(VizierError(format!("download {status}: HTTP {code}")));
                tracing::warn!("Download attempt {attempt}/{max_retries} failed: HTTP {code}");
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(2 * attempt as u64)).await;
                }
                continue;
            }

            let total_size = response.content_length().unwrap_or(0);
            let mut completed = 0u64;
            let mut reported = 0u64;
            let mut file = match std::fs::File::create(&part) {
                Ok(f) => f,
                Err(e) => return Err(VizierError(format!("create {status}: {e}"))),
            };

            let mut stream = response.bytes_stream();
            use futures::StreamExt;
            let mut download_failed = false;
            while let Some(chunk) = stream.next().await {
                match chunk {
                    Ok(c) => {
                        if let Err(e) = file.write_all(&c) {
                            return Err(VizierError(format!("write {status}: {e}")));
                        }
                        completed += c.len() as u64;
                        // Every chunk would take the board's lock thousands of times.
                        if completed - reported >= PROGRESS_STEP || completed == total_size {
                            reported = completed;
                            self.download_progress(agent_id, kind, completed, total_size, status);
                        }
                    }
                    Err(e) => {
                        tracing::warn!(
                            "Download attempt {attempt}/{max_retries} failed at chunk: {e}"
                        );
                        last_err = Some(VizierError(format!("download chunk: {e}")));
                        download_failed = true;
                        break;
                    }
                }
            }
            drop(file);

            if download_failed {
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(2 * attempt as u64)).await;
                }
                continue;
            }

            if total_size > 0 && completed != total_size {
                tracing::warn!(
                    "Download attempt {attempt}/{max_retries} ended early: {completed}/{total_size} bytes"
                );
                last_err = Some(VizierError(format!(
                    "download ended early: {completed} of {total_size} bytes"
                )));
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(2 * attempt as u64)).await;
                }
                continue;
            }

            std::fs::rename(&part, dest)
                .map_err(|e| VizierError(format!("finish {status}: {e}")))?;
            return Ok(true);
        }

        let err = last_err.unwrap_or_else(|| VizierError("download failed".into()));
        let _ = std::fs::remove_file(&part);
        Err(err)
    }

    /// Every setup worth showing right now, dropping the expired ones.
    pub fn snapshot(&self) -> Vec<SetupState> {
        let now = Instant::now();
        self.with(|map| {
            map.retain(|_, entry| {
                let expired = entry
                    .terminal_at
                    .is_some_and(|at| now.duration_since(at) > TERMINAL_TTL);
                // Nothing to show: no build, no download, and not a terminal state still
                // lingering. A `ready`/`failed` entry has `terminal_at` set, so it survives
                // until the TTL instead of being dropped here.
                let idle = entry.downloads.is_empty()
                    && entry.active_builds == 0
                    && entry.terminal_at.is_none();
                !(expired || idle)
            });
            let mut out: Vec<SetupState> = map
                .iter()
                .map(|(agent_id, entry)| SetupState {
                    agent_id: agent_id.clone(),
                    name: entry.name.clone(),
                    phase: entry.phase,
                    message: entry.message.clone(),
                    error: entry.error.clone(),
                    downloads: entry.downloads.clone(),
                    owner_id: entry.owner_id.clone(),
                })
                .collect();
            out.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
            out
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::transport::{InboxEvent, VizierTransport};

    #[test]
    fn progress_is_allowed_once_per_interval_per_agent() {
        let mut feed = Feed::default();
        let t0 = Instant::now();
        assert!(feed.allow_progress("a", t0), "the first one goes out");
        assert!(!feed.allow_progress("a", t0 + Duration::from_millis(100)));
        assert!(!feed.allow_progress("a", t0 + Duration::from_millis(249)));
        assert!(feed.allow_progress("a", t0 + Duration::from_millis(250)));
        assert!(
            feed.allow_progress("b", t0 + Duration::from_millis(100)),
            "another agent has its own window"
        );
    }

    fn board_with_inbox() -> (SetupBoard, tokio::sync::broadcast::Receiver<InboxEvent>) {
        let transport = VizierTransport::new();
        let rx = transport.subscribe_inbox_events();
        let board = SetupBoard::default();
        board.install_inbox(transport);
        (board, rx)
    }

    async fn next(rx: &mut tokio::sync::broadcast::Receiver<InboxEvent>) -> InboxEvent {
        tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("an event in time")
            .expect("an open channel")
    }

    async fn drain(rx: &mut tokio::sync::broadcast::Receiver<InboxEvent>) -> Vec<InboxEvent> {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let mut out = vec![];
        while let Ok(ev) = rx.try_recv() {
            out.push(ev);
        }
        out
    }

    #[tokio::test]
    async fn every_transition_but_progress_is_published_at_once_with_the_owner() {
        let (board, mut rx) = board_with_inbox();
        let guard = board.build_started("a", "Atlas", Some("u1".into()), "Building");
        let InboxEvent::Setup { state, owner_id } = next(&mut rx).await else { panic!("setup") };
        assert_eq!(state.phase, SetupPhase::Starting);
        assert_eq!(owner_id.as_deref(), Some("u1"), "carried beside the state, which skips it");

        board.download_started("a", DownloadKind::Model, "llama");
        let InboxEvent::Setup { state, .. } = next(&mut rx).await else { panic!("setup") };
        assert_eq!(state.phase, SetupPhase::Downloading);

        board.download_failed("a", DownloadKind::Model, "no network");
        let InboxEvent::Setup { state, .. } = next(&mut rx).await else { panic!("setup") };
        assert_eq!(state.downloads[0].error.as_deref(), Some("no network"));

        guard.finished();
        let InboxEvent::Setup { state, .. } = next(&mut rx).await else { panic!("setup") };
        assert_eq!(state.phase, SetupPhase::Ready, "a final state is never swallowed");
    }

    #[tokio::test]
    async fn a_burst_of_progress_publishes_at_most_one_event() {
        let (board, mut rx) = board_with_inbox();
        let _guard = board.build_started("a", "Atlas", None, "Building");
        board.download_started("a", DownloadKind::Model, "llama");
        drain(&mut rx).await;

        for step in 1..=50u64 {
            board.download_progress("a", DownloadKind::Model, step * 1024, 100 * 1024, "pulling");
        }
        let events = drain(&mut rx).await;
        assert!(events.len() <= 1, "{} progress events in a burst", events.len());

        // The end of the download is not throttled, so the client always sees it.
        board.download_finished("a", DownloadKind::Model);
        let InboxEvent::Setup { state, .. } = next(&mut rx).await else { panic!("setup") };
        assert!(state.downloads.is_empty());
    }

    #[tokio::test]
    async fn an_entry_that_is_pruned_is_announced_as_cleared_once() {
        let (board, mut rx) = board_with_inbox();
        // A lone download with no build: finishing it leaves nothing worth showing.
        board.download_started("a", DownloadKind::Embedding, "bge");
        assert!(matches!(next(&mut rx).await, InboxEvent::Setup { .. }));
        board.download_finished("a", DownloadKind::Embedding);
        assert!(matches!(next(&mut rx).await, InboxEvent::SetupCleared { agent_id } if agent_id == "a"));
        board.download_finished("a", DownloadKind::Embedding);
        assert!(drain(&mut rx).await.is_empty(), "cleared announced twice");
    }

    #[tokio::test]
    async fn waiting_for_another_agents_download_shows_it() {
        let board = SetupBoard::default();
        let path = Path::new("model");
        let kind = DownloadKind::Embedding;
        let downloading = board.lock_model(path, "a", kind).await;
        board.download_started("a", kind, "bge");
        board.download_progress("a", kind, 5, 10, "downloading");

        let _build = board.build_started("b", "Bee", None, "Building");
        let mut waiting = Box::pin(board.lock_model(path, "b", kind));
        assert!(tokio::time::timeout(PROGRESS_INTERVAL * 2, &mut waiting).await.is_err());
        let of = |id: &str| board.snapshot().into_iter().find(|s| s.agent_id == id).unwrap();
        assert_eq!(of("b").phase, SetupPhase::Downloading);
        assert_eq!(of("b").downloads, of("a").downloads);

        drop(downloading);
        waiting.await;
        assert!(of("b").downloads.is_empty());
        assert_eq!(of("a").downloads.len(), 1, "the download itself is untouched");
        assert_eq!(board.download_epoch("b"), 0, "it downloaded nothing itself");
    }

    #[tokio::test]
    async fn giving_up_the_wait_takes_the_shown_download_down() {
        let board = SetupBoard::default();
        let path = Path::new("model");
        let _downloading = board.lock_model(path, "a", DownloadKind::Stt).await;
        board.download_started("a", DownloadKind::Stt, "small");
        for waiting in ["b", "a"] {
            let wait = board.lock_model(path, waiting, DownloadKind::Stt);
            assert!(tokio::time::timeout(PROGRESS_INTERVAL * 2, wait).await.is_err());
        }
        let setups = board.snapshot();
        assert_eq!(setups.len(), 1, "nothing left on the agent that waited");
        assert_eq!(setups[0].downloads.len(), 1, "an agent waiting for itself keeps its own");
    }

    #[test]
    fn a_dropped_build_reports_failure() {
        let board = SetupBoard::default();
        let guard = board.build_started("a", "Atlas", None, "Building");
        drop(guard);
        let setups = board.snapshot();
        assert_eq!(setups.len(), 1);
        assert_eq!(setups[0].phase, SetupPhase::Failed);
        assert_eq!(setups[0].name, "Atlas");
    }

    #[test]
    fn an_overlapping_build_keeps_the_running_downloads() {
        let board = SetupBoard::default();
        let first = board.build_started("a", "Atlas", None, "Building");
        board.download_started("a", DownloadKind::Model, "llama");
        let second = board.build_started("a", "Atlas", None, "Building again");
        assert_eq!(board.snapshot()[0].downloads.len(), 1);

        second.failed("boom");
        assert_ne!(board.snapshot()[0].phase, SetupPhase::Failed);
        board.download_finished("a", DownloadKind::Model);
        first.finished();
        assert_eq!(board.snapshot()[0].phase, SetupPhase::Ready);
    }

    #[test]
    fn the_download_epoch_says_whether_this_build_downloaded_anything() {
        let board = SetupBoard::default();
        let empty = board.build_started("a", "Atlas", None, "Building");
        assert!(!empty.downloaded());
        empty.finished();

        let downloading = board.build_started("a", "Atlas", None, "Building");
        board.download_started("a", DownloadKind::Model, "llama");
        assert!(downloading.downloaded());
        downloading.finished();

        // A later, download-less restart is not counted as a download.
        let quick = board.build_started("a", "Atlas", None, "Building");
        assert!(!quick.downloaded());
        quick.finished();
    }
}
