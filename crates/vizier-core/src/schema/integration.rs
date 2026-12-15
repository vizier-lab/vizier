//! Integrations: channel
//! connections, addon configurations and MCP servers. Each belongs to exactly one agent.

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::schema::{AgentId, Requester};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum IntegrationFamily {
    Channel,
    Addon,
    Mcp,
}

impl IntegrationFamily {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Channel => "channel",
            Self::Addon => "addon",
            Self::Mcp => "mcp",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "channel" => Self::Channel,
            "addon" => Self::Addon,
            "mcp" => Self::Mcp,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Integration {
    pub id: String,
    /// An `IntegrationKind::id()`.
    pub kind: String,
    /// The kind's family, stored so per-agent rules can be enforced inside the storage
    /// transaction without the kinds registry.
    pub family: IntegrationFamily,
    /// Display name; for `mcp` also the server key in tool names.
    pub name: String,
    /// Shape set by the kind. Secrets are stored in clear, like `provider_config`.
    pub settings: serde_json::Value,
    pub enabled: bool,
    /// Why a person must act, or `None`. Written through `integrations::attention`.
    #[serde(default)]
    pub attention: Option<String>,
    /// Who made it: a person or the agent itself. Informational; grants nothing.
    pub creator: Option<Requester>,
    /// The agents it is linked to, from `integration_attachment`: exactly one for anything
    /// created since 017; more than one, or none, only for rows left over from 016.
    #[serde(default)]
    pub agents: Vec<AgentId>,
    pub created_at: DateTime<Local>,
    pub updated_at: DateTime<Local>,
}

impl Integration {
    /// The agent it belongs to, unless it is a legacy row linked to several agents or none.
    pub fn owner_agent(&self) -> Option<&AgentId> {
        match self.agents.as_slice() {
            [agent] => Some(agent),
            _ => None,
        }
    }

    /// Left over from 016's many-to-many attachments: only all-agents managers may
    /// change it, and agents never see it in their self-management tools.
    pub fn is_legacy(&self) -> bool {
        self.agents.len() != 1
    }
}

/// One agent's view of one integration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum IntegrationStatus {
    Disabled,
    /// A required setting is missing.
    Incomplete { missing: Vec<String> },
    Connecting,
    /// A channel waiting to be linked to an account: `code` is entered on the phone. Without a
    /// code, one is being asked for. Only those who may edit the connection are sent it.
    Pairing {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expires_at: Option<DateTime<Local>>,
    },
    /// Reader up, MCP connected, or addon ready.
    Running {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tools: Option<usize>,
    },
    Reconnecting {
        last_error: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_retry_at: Option<DateTime<Local>>,
    },
    /// A fatal channel error, or an addon's auth error.
    Failed { last_error: String },
    /// The connection needs a person's action; `reason` is one of the four fixed codes.
    NeedsAttention { reason: String },
    /// This agent's connection to an MCP server is down.
    Unreachable { last_error: String },
    /// The agent isn't running, so nothing can be said.
    Unknown,
}

impl IntegrationStatus {
    /// The status for someone who may not link the account: waiting to pair, without the code.
    pub fn without_pairing_code(self) -> Self {
        match self {
            Self::Pairing { expires_at, .. } => Self::Pairing { code: None, expires_at },
            other => other,
        }
    }
}

/// The fixed reasons an integration can need a person's attention. The text shown to people
/// comes from a fixed table, never from a provider's response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AttentionReason {
    /// The grant was refused: sign in again.
    InvalidGrant,
    /// A service was switched on whose scopes were not granted.
    ConsentRequired,
    /// The token's account address differs from the connected one.
    AccountMismatch,
    /// The client id or secret was refused.
    ClientRejected,
}

impl AttentionReason {
    pub const ALL: [Self; 4] = [
        Self::InvalidGrant,
        Self::ConsentRequired,
        Self::AccountMismatch,
        Self::ClientRejected,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidGrant => "invalid_grant",
            Self::ConsentRequired => "consent_required",
            Self::AccountMismatch => "account_mismatch",
            Self::ClientRejected => "client_rejected",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.as_str() == value)
    }

    /// The fixed sentence a person reads.
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidGrant => "Sign in to Google again to reconnect this account.",
            Self::ConsentRequired => {
                "Google consent is needed for the services switched on; connect the account again."
            }
            Self::AccountMismatch => {
                "The Google account no longer matches the connected account; connect it again."
            }
            Self::ClientRejected => {
                "Google refused the OAuth client id or secret; check them and connect again."
            }
        }
    }
}

/// Published after an integration write commits. Carries no settings:
/// subscribers re-read storage. A self-management grant change publishes one with an empty
/// `integration_id`, so the agent recomposes its tools like for any other change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationChanged {
    pub integration_id: String,
    pub family: IntegrationFamily,
    /// Linked before ∪ linked after the change.
    pub agents: Vec<AgentId>,
}

/// One integration family an agent may manage itself. A row means the switch is on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct IntegrationGrant {
    pub agent_id: AgentId,
    pub family: IntegrationFamily,
    pub granted_by: String,
    pub granted_at: DateTime<Local>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EventAction {
    Created,
    Edited,
    Enabled,
    Disabled,
    Deleted,
    Unlinked,
    GrantOn,
    GrantOff,
}

impl EventAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Edited => "edited",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Deleted => "deleted",
            Self::Unlinked => "unlinked",
            Self::GrantOn => "grant_on",
            Self::GrantOff => "grant_off",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "created" => Self::Created,
            "edited" => Self::Edited,
            "enabled" => Self::Enabled,
            "disabled" => Self::Disabled,
            "deleted" => Self::Deleted,
            "unlinked" => Self::Unlinked,
            "grant_on" => Self::GrantOn,
            "grant_off" => Self::GrantOff,
            _ => return None,
        })
    }
}

/// One recorded change to an agent's integrations or grants. `fields` names the
/// settings that changed, never their values.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct IntegrationEvent {
    pub id: String,
    pub agent_id: AgentId,
    pub integration_id: Option<String>,
    /// The integration's name at the time, or the family for a grant event.
    pub integration_name: String,
    pub family: IntegrationFamily,
    pub actor: Requester,
    pub action: EventAction,
    pub fields: Vec<String>,
    /// The session an agent acted from.
    pub session: Option<String>,
    pub at: DateTime<Local>,
}

/// What a write records about itself; storage fills in the rest of the [`IntegrationEvent`].
#[derive(Debug, Clone)]
pub struct EventDraft {
    pub actor: Requester,
    pub action: EventAction,
    pub fields: Vec<String>,
    pub session: Option<String>,
}

impl EventDraft {
    pub fn new(actor: Requester, action: EventAction) -> Self {
        Self { actor, action, fields: vec![], session: None }
    }
}
