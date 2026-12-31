pub mod agent;
pub mod agent_change;
pub mod artifact;
pub mod cleanup;
mod commands;
pub mod detached;
pub mod collection;
pub mod dream_journal;
mod file;
mod global_config;
mod history;
pub mod prune;
pub mod integration;
pub mod plugin;
pub mod policy;
pub mod learning;
pub mod metrics;
pub mod notification;
pub mod provider;
mod request;
mod response;
pub mod revision;
pub mod secret;
pub mod share;
mod session;
pub mod session_file;
/// Subagents as temporary workers.
pub mod subagent;
/// The Bedrock SSO session: the non-secret view and the encrypted payload.
pub mod sso;
mod storage;
mod task;
/// Triggers.
pub mod trigger;
pub mod usage;

pub use share::{Preset, Share, ShareGrant};
pub use agent::{
    Activities, ActivitiesPatch, ActivityPatch, ActivitySetting, AgentActivity, AgentConfig, AgentProfile, AgentToolsConfig, ProfileColor, ProfileStyle, EmbeddingConfig, EmbeddingProvider, ImageGenProvider,
    ImageGenToolSettings, IndexerConfig, IndexerKind, LiveVoiceSettings, ReadImageToolSettings, RunChoice,
    SttToolSettings, ToolConfig, TtsToolSettings,
};
pub use artifact::{
    Artifact, ArtifactCursor, ArtifactDeleteResult, ArtifactEvent, ArtifactEventAction,
    ArtifactFilters, ArtifactId, ArtifactKind, ArtifactOrigin, ArtifactPage, ArtifactReference,
    ArtifactStats, validate_artifact_name,
};
pub use detached::{
    Canceller, DetachedScript, DetachedScriptDetail, DetachedScriptId, DetachedScriptSnapshot,
    DetachedScriptState, new_detached_id,
};
pub use commands::{
    AgentExportAnswer, AgentExportCommand, AgentImportAnswer, AgentImportCommand, PluginAnswer, PluginCommand,
    AgentCommand, AgentCommandResult, AgentHealthStatus, AgentModelInfo, AgentRunState,
    AgentSummary, ChannelHealth, ChannelPlatform, ChannelState, CommandRequest, CommandResponse,
    MemoryOpRequest, MemoryOpResponse, SpeechFailure, SpokenAudio,
};
pub use subagent::{
    ConsultationFrame, ConsultationReplyKind, MissingFile, OutcomeFile, OutcomeFiles, Subagent, SubagentBrief, SubagentId, SubagentReplyText, SubagentSnapshot, SubagentState, SubagentStopReason,
    SubagentSummary,
};
pub use collection::{
    Collection, CollectionKind, CollectionModel, Invalid, RealModel, Rule, RuleWhen, StoppedWork,
    new_collection_id, new_model_id,
};
pub use dream_journal::{DreamJournalEntry, DreamJournalEntryFrontMatter};
pub use file::FileRecord;
pub use global_config::{GlobalConfigEntry, GlobalConfigValue};
pub use history::{TextAuthor, 
    ClientCallOutcome, RecallOrigin, RecalledPassage, SessionHistory, SessionHistoryContent,
    ModelRef, history_entries_for_model, history_entries_to_messages, message_for_model, messages_for_model,
    messages_to_history_entries, open_tool_calls, seal_tool_calls, split_at_request,
};
pub use prune::{PruneStats, prune_for_model};
pub use integration::{
    EventAction, EventDraft, GlobalServer, InstallAction, InstallEvent, InstallEventDraft,
    InstallSubject, Integration, IntegrationChanged, IntegrationEvent, IntegrationFamily,
    IntegrationGrant, IntegrationStatus, KindOff, MCP_KIND,
};
pub use notification::{
    ChatUnread, InsertedNotification, NotificationCategory, NotificationCounts, NotificationDraft,
    NotificationFilter, NotificationItem, NotificationKind, NotificationPage, NotificationTone,
};
pub use provider::{
    CustomModel, CustomProtocol, CustomProvider, LimitsEdited, ProfileEntry, ProviderCredentials,
    ProviderEntry,
};
pub use request::{
    AppOrigin,
    AppScheduledAsk,
    AttachmentResolver, Borrower, ClientEvent, ModelImage, ModelOverride, NoopAttachmentResolver, PlatformMessageId,
    ReactionAction, ReactionEntry, RequestSender, SEND_NOW, SideChat, SideChatTurn, VizierAttachment,
    VizierAttachmentContent, VizierRequest, VizierRequestContent, attachments_note,
};
pub use response::{AlsoUsed, ErrorKind, MODEL_NOT_ALLOWED, NOT_LET_THROUGH, RouteInfo, RouteReason, VizierResponse, VizierResponseContent, VizierResponseStats};
pub use revision::{
    CoreRevision, CoreRevisionSummary, DiffHunk, DiffLine, MemoryRevision, MemoryRevisionSummary,
    PaginatedCoreRevisions, PaginatedMemoryRevisions, RevisionActor, RevisionDiff, RevisionOrigin,
    RevisionTrigger, RollbackResponse,
};
pub use secret::{AgentSecretEvent, SecretAction};
pub use sso::{SsoSession, SsoSessionSecret, SsoSessionState};
pub use session::{
    APP_CHANNEL_PREFIX, APP_ID_PREFIX, WEBUI_CHANNEL_ID, WEBUI_SIDE_PREFIX, is_webui_channel, AgentId, DreamStage, DreamStatus, NEW_SESSION_TITLE,
    Retention, TOPIC_ID_LEN, TopicId, VizierChannelId, VizierSession, VizierSessionDetail, app_channel_app_id,
};
pub use session_file::SessionFileRecord;
pub use storage::{
    BundleSummary, CORE_BUNDLE, DEFAULT_BUNDLE, DocumentIndex, ImportReport, Memory,
    MemoryFrontMatter, MemoryGraph, MemoryGraphEdge,
    MemoryGraphNode, MemoryPassageResult, MemoryQueryParams, PaginatedMemory, SOUL_PATH, Skill,
    SkillFrontMatter, SkillVersion, default_bundle, is_core_bundle, is_identity_address,
};
pub use task::{Requester, Task, TaskFrontMatter, TaskRun, TaskRunState, TaskSchedule};
pub use trigger::{
    AdmitOutcome, Admission, EventStatus, OverlapPolicy, TriageConfig, Trigger, TriggerEvent,
    TriggerRun, TriggerRunState, WhenFull,
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
struct User {
    pub username: String,
    pub password_hash: String,
}
