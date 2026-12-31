//! An agent saved to a file and brought into another install: the readable **Vizierfile** (its
//! definition and what it needs) and the **`.vz`** archive (a Vizierfile, a checksummed manifest
//! and the parts chosen at export). Keys, tokens and secret values never go into either; what
//! the receiving install must provide travels as named requirements.
//!
//! This module knows the format and how to move an agent in and out of storage. Who may do so is
//! decided in `service::agent_file`.

pub mod archive;
pub mod collections;
pub mod export;
pub mod history;
pub mod import;
pub mod inspect;
pub mod manifest;
pub mod picture;
pub mod strip;
pub mod vizierfile;

use std::collections::{BTreeMap, BTreeSet};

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

/// Which of a group's items an export takes: all, none, or the ones named. `true`, `false` or a
/// list when written down.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PickRepr", into = "PickRepr")]
pub enum Pick {
    All,
    #[default]
    None,
    Only(BTreeSet<String>),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PickRepr {
    Flag(bool),
    Only(BTreeSet<String>),
}

impl From<PickRepr> for Pick {
    fn from(repr: PickRepr) -> Self {
        match repr {
            PickRepr::Flag(true) => Pick::All,
            PickRepr::Flag(false) => Pick::None,
            PickRepr::Only(ids) => Pick::only(ids),
        }
    }
}

impl From<Pick> for PickRepr {
    fn from(pick: Pick) -> Self {
        match pick {
            Pick::All => PickRepr::Flag(true),
            Pick::None => PickRepr::Flag(false),
            Pick::Only(ids) => PickRepr::Only(ids),
        }
    }
}

impl From<bool> for Pick {
    fn from(all: bool) -> Self {
        if all { Pick::All } else { Pick::None }
    }
}

impl Pick {
    pub fn only(ids: impl IntoIterator<Item = impl Into<String>>) -> Pick {
        let ids: BTreeSet<String> = ids.into_iter().map(Into::into).collect();
        if ids.is_empty() { Pick::None } else { Pick::Only(ids) }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Pick::None)
    }

    pub fn takes(&self, id: &str) -> bool {
        match self {
            Pick::All => true,
            Pick::None => false,
            Pick::Only(ids) => ids.contains(id),
        }
    }

    /// The named ids that aren't among `present`.
    pub fn gone<'a>(&self, present: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let Pick::Only(ids) = self else { return vec![] };
        let present: BTreeSet<&str> = present.into_iter().collect();
        ids.iter().filter(|id| !present.contains(id.as_str())).cloned().collect()
    }
}

/// What an export puts in the file, besides the agent's own definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportChoice {
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Whether integrations go with their ordinary settings. Left out, they do in a file with
    /// parts and don't in a Vizierfile.
    #[serde(default)]
    pub settings: Option<bool>,
    /// By integration id.
    #[serde(default = "all")]
    pub integrations: Pick,
    /// By slug. Each keeps its on or off.
    #[serde(default)]
    pub schedules: Pick,
    /// By slug. Each keeps its on or off.
    #[serde(default)]
    pub triggers: Pick,
}

fn all() -> Pick {
    Pick::All
}

impl Default for ExportChoice {
    fn default() -> Self {
        Self { parts: vec![], settings: None, integrations: Pick::All, schedules: Pick::None, triggers: Pick::None }
    }
}

impl ExportChoice {
    pub fn has(&self, part: Part) -> bool {
        self.parts.contains(&part)
    }

    pub fn with_settings(&self) -> bool {
        self.settings.unwrap_or(!self.parts.is_empty())
    }

    /// Whether the file is a `.vz`: it holds a part, or settings of the `integrations` in it.
    /// Nobody is asked for a type; anything else is a Vizierfile.
    pub fn is_archive(&self, integrations: usize) -> bool {
        !self.parts.is_empty() || (self.with_settings() && integrations > 0)
    }
}

/// The name an export is saved under: `<id>.vz`, or `<Name>.Vizierfile`.
pub fn file_name(agent_id: &str, name: &str, archive: bool) -> String {
    if archive {
        return format!("{agent_id}.vz");
    }
    let clean: String =
        name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let clean = clean.trim_matches('-');
    format!("{}.Vizierfile", if clean.is_empty() { agent_id } else { clean })
}

/// What to export, item by item. Whatever isn't listed stays out.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(default)]
pub struct ExportSelection {
    /// `memories`, `journal`, `artifacts`, `history`.
    pub parts: Vec<String>,
    /// Whether integrations go with their ordinary settings. Keys never do.
    pub settings: bool,
    /// The integrations to include, by id.
    pub integrations: Vec<String>,
    /// The schedules to include, by slug, each with its on or off.
    pub schedules: Vec<String>,
    /// The triggers to include, by slug, each with its on or off.
    pub triggers: Vec<String>,
}

/// An item picked for an export that the agent no longer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GoneItem {
    /// `integration`, `schedule` or `trigger`.
    pub what: &'static str,
    pub id: String,
}

/// An export that names items the agent no longer has. No file is made.
#[derive(Debug)]
pub struct ItemsGone(pub Vec<GoneItem>);

impl std::fmt::Display for ItemsGone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<String> = self.0.iter().map(|g| format!("{} '{}'", g.what, g.id)).collect();
        write!(f, "the agent no longer has the {}", names.join(", the "))
    }
}

impl std::error::Error for ItemsGone {}

/// One integration, schedule or trigger an export can include. Never its settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ExportItem {
    /// An integration's id, or a slug.
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// An integration's or a trigger's kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Integrations only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<crate::schema::IntegrationFamily>,
    /// Schedules only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<vizierfile::ScheduleSpec>,
}

/// What the Export page shows before anything is packed.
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
    /// The names of the collections that go along with the agent.
    #[serde(default)]
    pub collections: Vec<String>,
    /// Whether the caller may include chat history.
    pub history_allowed: bool,
    /// Why not, when they may not: `role_share_conversations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_reason: Option<String>,
    /// How many people other than the caller wrote in the agent's chats.
    pub other_authors: u64,
    /// The size of the Vizierfile with every item in it: at most what the definition takes.
    pub definition_bytes: u64,
    /// By family, then name.
    pub integration_items: Vec<ExportItem>,
    /// By title.
    pub schedule_items: Vec<ExportItem>,
    /// By title.
    pub trigger_items: Vec<ExportItem>,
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
    /// An integration whose keys or required settings must be given, named by their paths. Sent as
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

/// Whether a collection the file names is here already or will be made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum PlannedCollectionState {
    /// One of that name has the models the file uses; its id is this.
    Here { id: crate::config::provider::ProviderId },
    /// None has that name, and the person may make and use it.
    WillCreate,
    /// It cannot be made or used here; `reason` says why.
    Unavailable { reason: String },
}

/// A collection the file names, as the import page shows it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PlannedCollection {
    #[serde(flatten)]
    pub requirement: vizierfile::CollectionRequirement,
    #[serde(flatten)]
    pub state: PlannedCollectionState,
    /// Real models in the collection that no connected provider offers here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<crate::schema::RealModel>,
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
    /// `role_public_webhooks`, `kind_unavailable`, `kind_turned_off` or `set_by_administrator`.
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
    /// Collections the file carries, before anything is made.
    pub collections: Vec<PlannedCollection>,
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
    /// Keys and other settings by integration name, then by path in its settings.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_is_a_flag_or_a_list() {
        let read = |json: &str| serde_json::from_str::<Pick>(json).unwrap();
        assert_eq!(read("true"), Pick::All);
        assert_eq!(read("false"), Pick::None);
        assert_eq!(read("[]"), Pick::None);
        assert_eq!(read(r#"["b","a","b"]"#), Pick::only(["a", "b"]));
        for pick in [Pick::All, Pick::None, Pick::only(["a"])] {
            assert_eq!(read(&serde_json::to_string(&pick).unwrap()), pick);
        }
        assert_eq!(Pick::only(["a", "b"]).gone(["b", "c"]), vec!["a".to_string()]);
        assert!(Pick::All.gone(["b"]).is_empty());
    }

    #[test]
    fn a_choice_from_an_older_command_line_still_reads() {
        let choice: ExportChoice = serde_json::from_str(r#"{"parts":["memories"],"schedules":true,"triggers":false}"#).unwrap();
        assert_eq!(choice, ExportChoice { parts: vec![Part::Memories], schedules: Pick::All, ..Default::default() });
        assert_eq!(choice.integrations, Pick::All);
    }

    #[test]
    fn the_file_type_follows_from_what_is_in_it() {
        #[derive(Deserialize)]
        struct Row {
            parts: Vec<Part>,
            settings: Option<bool>,
            connections: usize,
            archive: bool,
        }
        let rows: Vec<Row> = serde_json::from_str(include_str!("../../tests/fixtures/agent_file/file-type.json")).unwrap();
        assert!(!rows.is_empty());
        for row in rows {
            let choice = ExportChoice { parts: row.parts, settings: row.settings, ..Default::default() };
            assert_eq!(choice.is_archive(row.connections), row.archive, "{choice:?} with {}", row.connections);
        }
        assert_eq!(file_name("aria", "Aria B!", true), "aria.vz");
        assert_eq!(file_name("aria", "Aria B!", false), "Aria-B.Vizierfile");
        assert_eq!(file_name("aria", "!", false), "aria.Vizierfile");
    }
}
