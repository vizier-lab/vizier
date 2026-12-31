//! What the install knows about its plugins. What a plugin is, is in its
//! [`crate::plugins::manifest::Manifest`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    plugins::{
        fetch::PluginSource,
        manifest::{Hook, Manifest, Point},
        review::Review,
    },
    time::Timestamp,
};

/// What a plugin may spend on models each day, across all agents.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginLimits {
    /// US dollars.
    #[serde(default)]
    pub daily_cost: Option<f64>,
    #[serde(default)]
    pub daily_calls: Option<u32>,
}

/// One set of files of a plugin that a person approved.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginVersion {
    pub fingerprint: String,
    pub commit: Option<String>,
    pub manifest: Manifest,
    /// A user id.
    pub approved_by: String,
    pub approved_at: Timestamp,
}

/// An installed plugin.
#[derive(Debug, Clone, PartialEq)]
pub struct Plugin {
    pub id: String,
    pub source: PluginSource,
    pub current: PluginVersion,
    /// The version before, which going back returns to.
    pub previous: Option<PluginVersion>,
    pub enabled: bool,
    pub limits: PluginLimits,
    /// Its settings for the whole install. A secret one holds a reference to a global secret.
    pub settings: BTreeMap<String, Value>,
    pub installed_by: String,
    pub installed_at: Timestamp,
    /// When a person last asked for its programs to be started again.
    pub restarted_at: Option<Timestamp>,
}

/// How far an install or update got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum InstallState {
    /// The files are being brought here. Nothing in them is run.
    Fetching,
    /// Waiting for a person to approve what was found.
    Review,
    Building,
    /// Started once, to see that it answers.
    Checking,
    /// Done: the plugin is installed and on.
    Ready,
    Failed,
    Cancelled,
}

impl InstallState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fetching => "fetching",
            Self::Review => "review",
            Self::Building => "building",
            Self::Checking => "checking",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Fetching, Self::Review, Self::Building, Self::Checking, Self::Ready, Self::Failed, Self::Cancelled]
            .into_iter()
            .find(|state| state.as_str() == s)
    }

    /// Whether a node is at work on it, which a restart ends.
    pub fn is_running(self) -> bool {
        matches!(self, Self::Fetching | Self::Building | Self::Checking)
    }

    pub fn is_over(self) -> bool {
        matches!(self, Self::Ready | Self::Failed | Self::Cancelled)
    }
}

/// Why an install stopped, for a person and for a client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct InstallProblem {
    /// `manifest`, `unsafe_package`, `credentials_in_url`, `fetch_failed`, `build_failed`, …
    pub code: String,
    pub message: String,
    /// For a manifest: which field is wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

/// One attempt to install a plugin or bring another version of it.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginInstall {
    pub id: String,
    /// The plugin it updates, or the id read from the package.
    pub plugin_id: Option<String>,
    pub is_update: bool,
    pub source: PluginSource,
    pub fingerprint: Option<String>,
    pub commit: Option<String>,
    pub state: InstallState,
    pub problem: Option<InstallProblem>,
    pub review: Option<Review>,
    /// What was chosen with the approval.
    pub settings: BTreeMap<String, Value>,
    pub limits: PluginLimits,
    /// The install that needed this one.
    pub for_install: Option<String>,
    pub started_by: String,
    pub approved_by: Option<String>,
    /// The node at work on it.
    pub node: Option<String>,
    pub updated_at: Timestamp,
}

/// What a plugin is doing on one node.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum PluginHealth {
    Off,
    /// Its files are brought and built on this node.
    Preparing,
    #[default]
    Starting,
    Ready,
    /// It stopped by itself and is started again after a pause.
    Restarting { failures: u32, detail: String },
    /// It can't be used until somebody does something.
    Failed { detail: String },
    /// Programs it needs aren't there.
    Unmet { programs: Vec<String> },
    /// A plugin it needs isn't ready.
    Waiting { plugin: String },
}

impl PluginHealth {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// What a hook did. That it let something pass isn't worth writing down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum HookOutcome {
    Changed,
    Denied,
    /// It gave no answer that could be used.
    Failed,
    /// It runs afterwards, and too many like it were waiting.
    Dropped,
}

impl HookOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Denied => "denied",
            Self::Failed => "failed",
            Self::Dropped => "dropped",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Changed, Self::Denied, Self::Failed, Self::Dropped].into_iter().find(|outcome| outcome.as_str() == s)
    }
}

/// Something a hook did, without what it was about.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginEvent {
    /// Grows with each one. Given by storage.
    pub seq: i64,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub at: Timestamp,
    pub plugin: String,
    pub hook: String,
    pub agent: String,
    pub point: Point,
    pub tool: Option<String>,
    pub outcome: HookOutcome,
    pub reason: Option<String>,
    pub bytes_before: Option<u64>,
    pub bytes_after: Option<u64>,
    pub duration_ms: u64,
}

/// Where an administrator put a hook among those that change things, or among the guards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookPlace {
    pub point: Point,
    pub guard: bool,
    pub position: u32,
    pub plugin: String,
    pub hook: String,
}

impl HookPlace {
    /// Whether it still is the place of `hook`: a new version may have made a guard of it.
    pub fn is_of(&self, plugin: &str, hook: &Hook) -> bool {
        self.plugin == plugin && self.hook == hook.id && self.point == hook.at && self.guard == hook.guard
    }
}

/// [`PluginHealth`] as a node last reported it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginNode {
    pub node: String,
    pub fingerprint: String,
    pub health: PluginHealth,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub at: Timestamp,
}
