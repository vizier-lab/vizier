use serde::{Deserialize, Serialize};

use crate::schema::{
    AgentId, BundleSummary, ImportReport, Memory, MemoryGraph, MemoryQueryParams, MemoryRevision,
    PaginatedMemoryRevisions, RevisionDiff, RevisionOrigin, RollbackResponse, VizierAttachment,
    agent::AgentConfig, file::FileRecord,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentHealthStatus {
    pub agent_id: AgentId,
    /// `state == Running`, kept for clients that only read this.
    pub alive: bool,
    /// A turn is running now. Filled by the HTTP handler from the session state, not the supervisor.
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub state: AgentRunState,
    /// Why the agent last failed to start or stopped running, while it is `Failed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Failed starts since it last ran for a while.
    #[serde(default)]
    pub failures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_retry_at: Option<chrono::DateTime<chrono::Local>>,
    /// The agent's chat platform readers, while it is running (#50).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<ChannelHealth>,
    /// What the agent's model resolved to, once it has been built.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<AgentModelInfo>,
    /// Configuration that works but probably isn't what was meant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Why the agent's provider is refusing while the agent itself is available: the AWS SSO
    /// session ended, and signing in again clears it. Never a token, never a
    /// key or a model — only the session's own wording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_failure: Option<String>,
}

/// The model an agent runs on, with its effective limits and where they came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentModelInfo {
    pub provider: crate::config::provider::ProviderId,
    pub model: String,
    pub context_window: Option<u64>,
    pub max_output: Option<u64>,
    pub context_source: crate::llm::ContextSource,
    /// The thinking effort chosen for chats. Absent when the model is left at its own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<crate::llm::Effort>,
}

/// One of an agent's platform readers, as its health reports it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ChannelHealth {
    pub platform: ChannelPlatform,
    pub state: ChannelState,
    /// Why it last stopped, while it is reconnecting or failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Stops since it last ran for a while.
    #[serde(default)]
    pub failures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_retry_at: Option<chrono::DateTime<chrono::Local>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChannelPlatform {
    Discord,
    Telegram,
    #[serde(rename = "whatsapp")]
    WhatsApp,
}

impl std::fmt::Display for ChannelPlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Discord => "discord",
            Self::Telegram => "telegram",
            Self::WhatsApp => "whatsapp",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChannelState {
    Running,
    /// Stopped, and started again at `next_retry_at`.
    Reconnecting,
    /// Stopped by an error retrying won't fix, such as a revoked token. Started again when
    /// the agent is updated.
    Failed,
}

/// Where an agent's supervisor is (#42).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgentRunState {
    /// Being built: requests queue until it runs.
    #[default]
    Starting,
    Running,
    /// Failed to build, or stopped with an error. Restarted at `next_retry_at`; until then
    /// requests are answered with an error rather than queued.
    Failed,
    Stopped,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum CommandRequest {
    Exit,
    Status,
    HealthCheck,
    /// The roles the running process takes (Fleet, #161). An older daemon answers
    /// "unsupported command", so a newer CLI prints the roles only when it gets them.
    Roles,
    /// The cluster this node is part of, as JSON: nodes, leader, readers and where each agent
    /// runs. A single node, or an older daemon, answers with an error, and the CLI prints as
    /// before.
    Cluster,
    /// Clean up old conversations and files now, with the configured periods, or with
    /// `dry_run` only count what would go. Answered with a [`crate::schema::cleanup::CleanupAnswer`]
    /// as JSON. An older daemon answers "unsupported command".
    Cleanup { dry_run: bool },
    /// Save an agent to `output`, a path on the daemon's machine. Answered with an
    /// [`AgentExportAnswer`] as JSON.
    AgentExport(AgentExportCommand),
    /// Create an agent from a file, or with `dry_run` only say what it would take. Answered with
    /// an [`crate::agent_file::ImportPlan`] for a dry run and an [`AgentImportAnswer`] otherwise.
    AgentImport(AgentImportCommand),
    /// Look after the installed plugins. Answered with a [`PluginAnswer`] as JSON.
    Plugin(PluginCommand),
}

/// One request of `vizier plugin`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginCommand {
    List,
    Start(crate::service::plugins::StartInstall),
    /// Like `Start`, with an archive on the daemon's machine, by its absolute path.
    StartArchive { path: std::path::PathBuf, update: Option<String> },
    Install { id: String },
    Approve { id: String, body: crate::service::plugins::ApproveInstall },
    Cancel { id: String },
    BuildOutput { id: String, after: u64 },
    Set { id: String, enabled: bool, confirm: Option<String> },
    Back { id: String },
    Remove { id: String, confirm: Option<String> },
    Logs { id: String, after: u64 },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginAnswer {
    Done(serde_json::Value),
    Refused { message: String, code: Option<String>, data: Option<serde_json::Value> },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AgentExportCommand {
    pub agent_id: String,
    pub choice: crate::agent_file::ExportChoice,
    /// An absolute path: the daemon's working folder is not the caller's.
    pub output: std::path::PathBuf,
    /// Write the archive's tree into `output` as a folder.
    pub unpacked: bool,
    /// Checked as this username instead of the install's administrator.
    pub as_user: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AgentExportAnswer {
    pub output: std::path::PathBuf,
    pub bytes: u64,
    pub parts: std::collections::BTreeMap<crate::agent_file::Part, crate::agent_file::PartSize>,
}

/// Carries key and secret values, so its `Debug` names only the file.
#[derive(Clone, Deserialize, Serialize)]
pub struct AgentImportCommand {
    /// An absolute path to a `.vz`, a Vizierfile or an unpacked folder.
    pub path: std::path::PathBuf,
    pub options: crate::agent_file::ImportOptions,
    pub dry_run: bool,
    /// The new agent's owner and whose role is checked, instead of the administrator.
    pub as_user: Option<String>,
}

impl std::fmt::Debug for AgentImportCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentImportCommand").field("path", &self.path).field("dry_run", &self.dry_run).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AgentImportAnswer {
    pub agent_id: String,
    pub name: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandResponse {
    Ok(String),
    Error(String),
}

impl std::fmt::Display for CommandResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommandResponse::Ok(s) => write!(f, "{s}"),
            CommandResponse::Error(s) => write!(f, "{s}"),
        }
    }
}

pub enum AgentCommand {
    Create {
        agent_id: String,
        config: AgentConfig,
        resp: tokio::sync::oneshot::Sender<AgentCommandResult>,
    },
    Update {
        agent_id: String,
        config: AgentConfig,
        resp: tokio::sync::oneshot::Sender<AgentCommandResult>,
    },
    Delete {
        agent_id: String,
        delete_workspace: bool,
        resp: tokio::sync::oneshot::Sender<AgentCommandResult>,
    },
    HealthCheck {
        resp: tokio::sync::oneshot::Sender<Vec<AgentHealthStatus>>,
    },
    /// One agent's health, answered on `agent.{id}.cmd`. The fleet-wide `HealthCheck` is the
    /// list of every agent the manager holds; this is the one agent the caller named.
    AgentHealth {
        agent_id: String,
        resp: tokio::sync::oneshot::Sender<AgentHealthStatus>,
    },
    /// Rebuild the running agent's integration tools from storage, without a restart. A
    /// no-op for an agent that isn't running: its next build reads storage.
    RefreshIntegrations { agent_id: String },
    /// This agent's view of its attached integrations, by integration id. Empty while the
    /// agent isn't running.
    IntegrationStatus {
        agent_id: String,
        resp: tokio::sync::oneshot::Sender<
            std::collections::HashMap<String, crate::schema::IntegrationStatus>,
        >,
    },
    /// Stop the agent and start it again from its stored config, e.g. after the credentials or
    /// custom provider it was built with changed. A build that fails leaves it `Failed`.
    Restart {
        agent_id: String,
        resp: tokio::sync::oneshot::Sender<AgentCommandResult>,
    },
    /// Run one monitor check in the agent's instance, with no model call (`specs/071-triggers`
    /// research R1). An agent that is not running answers with a failed check.
    RunCheck {
        agent_id: String,
        check: crate::schema::trigger::MonitorCheck,
        resp: tokio::sync::oneshot::Sender<crate::schema::trigger::CheckOutcome>,
    },
    /// Recognise a stored recording with the agent's own Speech-to-Text. Never waits for a turn.
    Transcribe {
        agent_id: String,
        session: crate::schema::VizierSession,
        recording: VizierAttachment,
        resp: tokio::sync::oneshot::Sender<Result<String, SpeechFailure>>,
    },
    /// Say a text in the agent's own voice. Never waits for a turn.
    Speak {
        agent_id: String,
        session: crate::schema::VizierSession,
        text: String,
        resp: tokio::sync::oneshot::Sender<Result<SpokenAudio, SpeechFailure>>,
    },
}

/// Why an agent could not hear or speak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeechFailure {
    /// The agent has no Speech-to-Text.
    NoRecognizer,
    /// The agent has no Text-to-Speech.
    NoVoice,
    Failed(String),
}

/// PCM16 mono at 16 kHz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpokenAudio {
    Pcm(Vec<u8>),
    /// Too long for one bus message: a blob the reader deletes once it has it.
    Stored { key: String },
}

impl AgentCommand {
    /// The agent the command is about, when it is about one. The fleet-wide health check is
    /// about every agent, and has none.
    pub fn agent_id(&self) -> &str {
        match self {
            Self::Create { agent_id, .. }
            | Self::Update { agent_id, .. }
            | Self::Delete { agent_id, .. }
            | Self::RefreshIntegrations { agent_id }
            | Self::IntegrationStatus { agent_id, .. }
            | Self::Restart { agent_id, .. }
            | Self::RunCheck { agent_id, .. }
            | Self::Transcribe { agent_id, .. }
            | Self::Speak { agent_id, .. }
            | Self::AgentHealth { agent_id, .. } => agent_id,
            Self::HealthCheck { .. } => "",
        }
    }
}




#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AgentCommandResult {
    Ok(AgentSummary),
    Error(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentSummary {
    pub agent_id: String,
    pub name: String,
    pub description: Option<String>,
    pub avatar_url: Option<String>,
    /// The generated face; absent for an agent that never set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<super::agent::AgentProfile>,
    pub owner_username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_to: Vec<String>,
    /// Work that cannot run because of a role limit or a missing collection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stopped_work: Vec<super::collection::StoppedWork>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MemoryOpRequest {
    Write {
        bundle: Option<String>,
        path: Option<String>,
        create_only: bool,
        title: String,
        content: String,
        tags: Vec<String>,
        origin: RevisionOrigin,
    },
    Query {
        bundle: Option<String>,
        query: String,
        limit: usize,
        threshold: f64,
    },
    GetById {
        bundle: Option<String>,
        path: String,
    },
    List {
        params: MemoryQueryParams,
    },
    GetRelated {
        bundle: Option<String>,
        path: String,
    },
    GetGraph {
        bundle: Option<String>,
        search: Option<String>,
    },
    Delete {
        bundle: Option<String>,
        path: String,
        origin: RevisionOrigin,
    },
    ListBundles,
    DeleteBundle {
        bundle: String,
        force: bool,
        origin: RevisionOrigin,
    },
    ExportBundle {
        bundle: String,
    },
    ImportBundle {
        bundle: String,
        zip_bytes: Vec<u8>,
        origin: RevisionOrigin,
    },
    // Version history. Reads go through the channel too,
    // so `memory.rs` keeps one access pattern.
    ListRevisions {
        bundle: Option<String>,
        path: String,
        offset: usize,
        limit: usize,
    },
    GetRevision {
        bundle: Option<String>,
        path: String,
        seq: i64,
    },
    DiffRevisions {
        bundle: Option<String>,
        path: String,
        from: Option<i64>,
        to: i64,
    },
    Rollback {
        bundle: Option<String>,
        path: String,
        seq: i64,
        origin: RevisionOrigin,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum MemoryOpResponse {
    /// A memory that was read or attached, with no write outcome to report.
    Memory(Memory),
    /// The outcome of a write: the stored document plus a **separate** warning when its content
    /// went over the soft limit. The warning is
    /// never folded into the success message, so the caller cannot read the write as a failure.
    Written {
        memory: Memory,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        warning: Option<crate::storage::memory_bundle::WriteWarning>,
    },
    MemoryList(Vec<Memory>),
    /// What a search returns: addressed passages, not whole document bodies. Separate
    /// from `MemoryList` because link traversal and listing still answer in documents.
    PassageList(Vec<crate::schema::MemoryPassageResult>),
    MemoryOption(Option<Memory>),
    Paginated(crate::schema::PaginatedMemory),
    Graph(MemoryGraph),
    Bundles(Vec<BundleSummary>),
    Export(Vec<u8>),
    Import(ImportReport),
    Revisions(PaginatedMemoryRevisions),
    Revision(Option<MemoryRevision>),
    Diff(RevisionDiff),
    Rollback(RollbackResponse),
    Unit,
}

impl MemoryOpResponse {
    /// No write outcome: a read or an attachment change.
    pub fn from_memory(memory: Memory) -> Self {
        Self::Memory(memory)
    }

    /// A write's outcome, keeping its warning beside the document rather than in a message.
    pub fn from_written(written: crate::storage::memory_bundle::WrittenMemory) -> Self {
        Self::Written {
            memory: written.memory,
            warning: written.warning,
        }
    }
}

