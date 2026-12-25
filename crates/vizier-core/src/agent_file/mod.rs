//! An agent saved to a file and brought into another install: the readable **Vizierfile** (its
//! definition and what it needs) and the **`.vz`** archive (a Vizierfile, a checksummed manifest
//! and the parts chosen at export). Keys, tokens and secret values never go into either; what
//! the receiving install must provide travels as named requirements.
//!
//! This module knows the format and how to move an agent in and out of storage. Who may do so is
//! decided in `service::agent_file`.

pub mod archive;
pub mod export;
pub mod history;
pub mod import;
pub mod inspect;
pub mod manifest;
pub mod strip;
pub mod vizierfile;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::service::agents::CreateAgentRequest;

/// The structure version of the files this build writes. It changes only when the layout does,
/// never with Vizier's own version.
pub const FORMAT: u32 = 1;

/// The Vizier version written into every file.
pub const VIZIER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The agent IDs imports are creating right now, shared by every clone of the dependencies.
pub type Imports = std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>;

/// One optional body of an agent's state that can travel in a `.vz`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// Every memory document, the identity one included.
    Memories,
    /// The learning journal.
    Journal,
    /// Artifacts, at their latest version.
    Artifacts,
    /// Conversations, with each message's author as a name.
    History,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Memories, Part::Journal, Part::Artifacts, Part::History];

    pub fn as_str(self) -> &'static str {
        match self {
            Part::Memories => "memories",
            Part::Journal => "journal",
            Part::Artifacts => "artifacts",
            Part::History => "history",
        }
    }

    /// The folder its files sit under in the archive.
    pub fn dir(self) -> &'static str {
        match self {
            Part::Memories => "memory/",
            Part::Journal => "journal/",
            Part::Artifacts => "artifacts/",
            Part::History => "history/",
        }
    }

    pub fn parse(text: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|part| part.as_str() == text.trim())
    }
}

/// How many of a part there are, and how many bytes they take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PartSize {
    pub count: u64,
    pub bytes: u64,
}

/// What an export puts in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ExportChoice {
    /// The parts to include. None means a Vizierfile alone.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Include schedules, each with its on or off.
    #[serde(default)]
    pub schedules: bool,
    /// Include triggers, each with its on or off.
    #[serde(default)]
    pub triggers: bool,
}

impl ExportChoice {
    pub fn has(&self, part: Part) -> bool {
        self.parts.contains(&part)
    }

    /// The name the file is saved under: `<id>.vz` with parts, `<Name>.Vizierfile` without.
    pub fn file_name(&self, agent_id: &str, name: &str) -> String {
        if self.parts.is_empty() {
            let clean: String = name
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                .collect();
            let clean = clean.trim_matches('-');
            format!("{}.Vizierfile", if clean.is_empty() { agent_id } else { clean })
        } else {
            format!("{agent_id}.vz")
        }
    }
}

/// What the Export dialog shows before anything is packed.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ExportSummary {
    /// Each part's count and size.
    pub parts: BTreeMap<Part, PartSize>,
    /// How many schedules the agent has.
    pub schedules: u64,
    /// How many triggers the agent has.
    pub triggers: u64,
    /// How many integrations and secrets the file names as requirements.
    pub integrations: u64,
    pub secrets: u64,
    /// Whether the caller may include chat history.
    pub history_allowed: bool,
    /// Why not, when they may not: `role_share_conversations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_reason: Option<String>,
    /// How many people other than the caller wrote in the agent's chats.
    pub other_authors: u64,
}

/// What a file holds, shown at the top of the import page.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct FileFacts {
    /// `archive` for a `.vz`, `vizierfile` for a Vizierfile alone, `folder` for an unpacked one.
    pub form: FileForm,
    pub bytes: u64,
    /// The Vizier version that wrote it.
    pub vizier_version: String,
    /// When it was written, for a `.vz`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum FileForm {
    Archive,
    Vizierfile,
    Folder,
}

/// Whether a requirement is met on this install, and if not, what it is missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum RequirementState {
    Met,
    /// An integration whose keys must be given, named by their paths in its settings. Sent as
    /// `missing`, apart from the requirement's own `needs` beside it.
    NeedsKey {
        #[serde(rename = "missing")]
        needs: Vec<String>,
    },
    /// A secret with no value yet.
    NeedsValue,
    /// The model's provider is not connected here.
    ProviderNotConnected,
}

impl RequirementState {
    pub fn state_is_unconnected(&self) -> bool {
        matches!(self, Self::ProviderNotConnected)
    }
}

/// An integration the file names, as the import page shows it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PlannedIntegration {
    #[serde(flatten)]
    pub requirement: vizierfile::IntegrationRequirement,
    #[serde(flatten)]
    pub state: RequirementState,
}

/// A secret the file names, as the import page shows it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PlannedSecret {
    #[serde(flatten)]
    pub requirement: vizierfile::SecretRequirement,
    #[serde(flatten)]
    pub state: RequirementState,
}

/// Something in the file the import leaves out, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LeftOut {
    /// `shell`, `function`, `secret`, `integration`, `trigger` or `schedule`.
    pub what: String,
    /// Its name in the file.
    pub name: String,
    /// `role_shell`, `role_functions`, `role_secrets`, `role_integrations`,
    /// `role_public_webhooks`, `kind_unavailable` or `kind_turned_off`.
    pub reason: String,
}

/// A note about the file as a whole.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PlanNote {
    /// Written by a newer Vizier in a format this one reads; these settings are left out.
    NewerVizier { version: String, unknown_keys: Vec<String> },
    /// `activity` (`learning`, `scheduled` or `triggers`) has a model of its own from a provider
    /// that isn't connected here. The agent imports, but that work fails until it is.
    ActivityNotConnected { activity: String, provider: crate::config::provider::ProviderId, model: String },
}

/// What an import would do with a file: the answer to inspecting it, and the dry run.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ImportPlan {
    pub file: FileFacts,
    /// The new agent's settings, filled in from the file, with a free ID.
    pub agent: CreateAgentRequest,
    /// The parts the file holds.
    pub parts: BTreeMap<Part, PartSize>,
    /// The model the file asks for, and whether its provider is connected.
    pub model: RequirementState,
    pub integrations: Vec<PlannedIntegration>,
    pub secrets: Vec<PlannedSecret>,
    pub schedules: Vec<vizierfile::ScheduleDefinition>,
    pub triggers: Vec<vizierfile::TriggerDefinition>,
    /// What is left out, and why.
    pub left_out: Vec<LeftOut>,
    pub notes: Vec<PlanNote>,
}

/// What the person decided for one integration.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "action")]
pub enum IntegrationChoice {
    /// Create it with the file's settings, these settings changed, and these keys.
    Keep {
        #[serde(default)]
        keys: BTreeMap<String, String>,
        /// Settings to change from the file's, as a partial object.
        #[serde(default)]
        #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
        settings: Option<serde_json::Value>,
    },
    /// Leave it out of the new agent.
    Removed,
}

/// What the person decided for one secret.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "action")]
pub enum SecretChoice {
    Set { value: String },
    Removed,
}

/// Everything the import page sends with Create.
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ImportChoices {
    /// The page's settings, as Custom sends them.
    pub agent: CreateAgentRequest,
    /// The parts to bring in.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Each schedule to bring in, with whether it is on. One left out is not imported.
    #[serde(default)]
    pub schedules: BTreeMap<String, bool>,
    /// Each trigger to bring in, with whether it is on.
    #[serde(default)]
    pub triggers: BTreeMap<String, bool>,
    /// By requirement name. An integration with no entry is kept with no keys.
    #[serde(default)]
    pub integrations: BTreeMap<String, IntegrationChoice>,
    /// By secret name.
    #[serde(default)]
    pub secrets: BTreeMap<String, SecretChoice>,
}

// Choices carry keys and secret values, so their `Debug` names only what was decided.
impl std::fmt::Debug for IntegrationChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Keep { keys, .. } => f.debug_struct("Keep").field("keys", &keys.keys().collect::<Vec<_>>()).finish_non_exhaustive(),
            Self::Removed => f.write_str("Removed"),
        }
    }
}

impl std::fmt::Debug for SecretChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Set { .. } => f.write_str("Set"),
            Self::Removed => f.write_str("Removed"),
        }
    }
}

impl std::fmt::Debug for ImportChoices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportChoices")
            .field("agent_id", &self.agent.agent_id)
            .field("parts", &self.parts)
            .field("integrations", &self.integrations)
            .field("secrets", &self.secrets)
            .finish_non_exhaustive()
    }
}

/// What `vizier agent import` asks for, before the file is read: the daemon fills in the rest
/// from the file, as the import page starts from it.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ImportOptions {
    /// The new agent's ID; the file's, or the next free one, when left out.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// `provider/model`, in place of the file's.
    #[serde(default)]
    pub model: Option<String>,
    /// Keys by integration name, then by path in its settings.
    #[serde(default)]
    pub keys: BTreeMap<String, BTreeMap<String, String>>,
    /// Secret values by name.
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    /// Integrations and secrets to leave out, by name.
    #[serde(default)]
    pub drop: Vec<String>,
    #[serde(default)]
    pub skip_parts: Vec<Part>,
    #[serde(default = "yes")]
    pub schedules: bool,
    #[serde(default = "yes")]
    pub triggers: bool,
    /// Schedules and triggers to bring in switched off, by slug.
    #[serde(default)]
    pub off: Vec<String>,
}

fn yes() -> bool {
    true
}

// Options carry keys and secret values, so their `Debug` names only what they touch.
impl std::fmt::Debug for ImportOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportOptions")
            .field("id", &self.id)
            .field("keys", &self.keys.keys().collect::<Vec<_>>())
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .field("drop", &self.drop)
            .finish_non_exhaustive()
    }
}

/// A dry run's answer: the plan, and what is still missing with the options given.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub plan: serde_json::Value,
    pub missing: Vec<String>,
}
