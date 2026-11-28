//! What a turn in an app's conversation knows about the app (`specs/071-agent-apps` research D7):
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
}

/// Whether an agent can drive all of an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Report {
    pub ready: bool,
    pub gaps: Vec<Gap>,
}

impl Report {
    pub fn of(gaps: Vec<Gap>) -> Self {
        Self {
            ready: gaps.is_empty(),
            gaps,
        }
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
    /// Whether a browser tab has the app open on this conversation.
    pub tab_open: bool,
    /// Whether this context may change the app's definition: a conversation turn of the
    /// driver, not a page-initiated function call or a schedule's function run.
    pub can_edit: bool,
    /// The app service the app tools work through.
    #[cfg(feature = "subapp")]
    pub service: Option<super::Apps>,
}
