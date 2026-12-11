//! What agents did to other agents, for people who asked them to.

use serde::{Deserialize, Serialize};

use crate::schema::AgentId;
use crate::time::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgentChangeAction {
    Created,
    Edited,
    Deleted,
    IntegrationAdded,
    IntegrationEdited,
    IntegrationRemoved,
}

impl AgentChangeAction {
    pub const ALL: [Self; 6] = [
        Self::Created,
        Self::Edited,
        Self::Deleted,
        Self::IntegrationAdded,
        Self::IntegrationEdited,
        Self::IntegrationRemoved,
    ];

    /// The stored and served form.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Edited => "edited",
            Self::Deleted => "deleted",
            Self::IntegrationAdded => "integration_added",
            Self::IntegrationEdited => "integration_edited",
            Self::IntegrationRemoved => "integration_removed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.as_str() == text)
    }
}

/// One change to an agent, with the names as they were then: the agent, its owner and the agent
/// that did it may all be gone when this is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentChange {
    pub id: String,
    pub agent_id: AgentId,
    pub agent_name: String,
    pub owner_id: Option<String>,
    /// User id of the person who asked.
    pub asked_by: String,
    pub asked_by_name: String,
    /// The agent that did it.
    pub via_agent_id: AgentId,
    pub via_agent_name: String,
    /// The conversation it was asked in.
    pub session: String,
    pub action: AgentChangeAction,
    /// The integration's name, for the integration actions.
    pub target: Option<String>,
    /// Names of the settings changed, never their values.
    pub fields: Vec<String>,
    pub at: Timestamp,
}
