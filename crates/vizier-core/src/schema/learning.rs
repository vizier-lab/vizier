//! What an agent learned from its chats: the journal entries, what each reflection changed, and
//! how far each chat was reflected on.

use serde::{Deserialize, Serialize};

use crate::schema::{AgentId, VizierSession};
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "utoipa", schema(as = LearningChangeKind))]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Memory,
    Function,
    Skill,
    Task,
}

impl ChangeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Function => "function",
            Self::Skill => "skill",
            Self::Task => "task",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "memory" => Some(Self::Memory),
            "function" => Some(Self::Function),
            "skill" => Some(Self::Skill),
            "task" => Some(Self::Task),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "utoipa", schema(as = LearningChangeAction))]
#[serde(rename_all = "snake_case")]
pub enum ChangeAction {
    Created,
    Updated,
    Deleted,
}

impl ChangeAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "created" => Some(Self::Created),
            "updated" => Some(Self::Updated),
            "deleted" => Some(Self::Deleted),
            _ => None,
        }
    }
}

/// One thing a reflection changed, recorded where the change was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct LearningChange {
    pub kind: ChangeKind,
    pub action: ChangeAction,
    /// The bundle of a memory; empty otherwise.
    pub bundle: String,
    /// A memory's path, or a function's, skill's or task's name.
    pub name: String,
    /// The version of a memory or function; 0 otherwise.
    pub seq: i64,
}

/// One reflection that learned or noticed something. Never edited.
#[derive(Debug, Clone, PartialEq)]
pub struct LearningEntry {
    /// The reflection's id.
    pub id: String,
    pub agent_id: AgentId,
    /// The chat it learned from. Kept when the chat is deleted.
    pub session: VizierSession,
    pub learned: Vec<String>,
    pub noticed: Vec<String>,
    pub created_at: Timestamp,
    /// The dream cycle that reviewed it.
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<Timestamp>,
}

/// How far one chat was reflected on, and when it is next due.
#[derive(Debug, Clone, PartialEq)]
pub struct LearningProgress {
    pub session: VizierSession,
    /// The last history row that was reflected on.
    pub reflected_seq: Option<i64>,
    pub due_at: Option<Timestamp>,
    pub running: bool,
    /// The stretch being worked on, kept across retries.
    pub reflection_id: Option<String>,
    /// Failures in a row.
    pub attempts: u32,
}
