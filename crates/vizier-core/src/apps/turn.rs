//! What a turn in an app's conversation knows about the app:
//! built once per turn and shared by the app tools and the `## App state` context section.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::manifest::Manifest;
use crate::storage::app::AppRecord;

/// A table of the app database and how many rows it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct TableInfo {
    pub name: String,
    pub rows: u64,
}

/// Where a missing requirement is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    Integrations,
    Secrets,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Fix {
    pub kind: FixKind,
    pub agent_id: String,
}

/// Something the app needs that its driver lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Gap {
    /// `secret:CAL_TOKEN`, `tool:google_calendar_list_events`, `model:vision`, …
    pub requirement: String,
    pub reason: String,
    pub fix: Fix,
    /// The app's functions that are off until it is met.
    #[serde(default)]
    pub functions: Vec<String>,
}

/// Whether an agent can drive all of an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Report {
    pub ready: bool,
    pub gaps: Vec<Gap>,
    /// The requirements the agent does meet, by the same keys as the gaps'.
    #[serde(default)]
    pub met: Vec<String>,
}

impl Report {
    pub fn of(gaps: Vec<Gap>) -> Self {
        Self {
            ready: gaps.is_empty(),
            gaps,
            met: vec![],
        }
    }

    /// Why `function` is off under this driver, or `None` when it can run.
    pub fn unavailable(&self, function: &str) -> Option<String> {
        let reasons: Vec<&str> = self
            .gaps
            .iter()
            .filter(|gap| gap.functions.iter().any(|f| f == function))
            .map(|gap| gap.reason.as_str())
            .collect();
        (!reasons.is_empty()).then(|| reasons.join("; "))
    }

    /// The functions this driver cannot run, sorted.
    pub fn functions_off(&self) -> Vec<String> {
        let mut off: Vec<String> = self
            .gaps
            .iter()
            .flat_map(|gap| gap.functions.iter().cloned())
            .collect();
        off.sort();
        off.dedup();
        off
    }
}

impl Default for Report {
    fn default() -> Self {
        Self::of(vec![])
    }
}

/// The app as one turn sees it.
#[derive(Clone)]
pub struct AppTurnContext {
    /// The app when the turn started. The lock read here decides what the turn is offered.
    pub app: AppRecord,
    /// The running version's manifest; a draft's is empty.
    pub manifest: Manifest,
    pub tables: Vec<TableInfo>,
    /// What the driver lacks for this app.
    pub report: Report,
    /// One line per schedule with an open failure episode.
    pub failing: Vec<String>,
    /// Whether a browser tab has the app open on this conversation.
    pub tab_open: bool,
    /// Whether this context may change the app's definition: a conversation turn of the
    /// driver, not a page-initiated function call or a schedule's function run.
    pub can_edit: bool,
    /// What is staged and not yet saved, as one line of `## App state`.
    pub staged: Option<String>,
    /// The app service the app tools work through.
    #[cfg(feature = "subapp")]
    pub service: Option<super::Apps>,
}
