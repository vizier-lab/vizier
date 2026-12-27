//! Integrations: channel
//! connections, addon configurations and MCP servers. Each belongs to exactly one agent.

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::schema::{AgentId, Requester};

/// The kind of every MCP server. Turned off for the install, it stops the servers agents have of
/// their own; global ones have a switch each.
pub const MCP_KIND: &str = "mcp";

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
    /// Who made it: a person or the agent itself. Informational; grants nothing.
    pub creator: Option<Requester>,
    /// The agents it is linked to, from `integration_attachment`: exactly one for anything
    /// created since 017; more than one, or none, only for rows left over from 016.
    #[serde(default)]
    pub agents: Vec<AgentId>,
    pub created_at: DateTime<Local>,
    pub updated_at: DateTime<Local>,
    /// A global server as a connected agent uses it, never a stored integration. Its settings
    /// are the administrator's, so nothing about them may reach the agent or its people.
    #[serde(skip)]
    pub global: bool,
    /// The secrets filled into `settings` for use, so they can be kept out of what is reported.
    /// Empty on anything read for showing or saving.
    #[serde(skip)]
    pub secret_values: SecretValues,
}

/// Secrets in memory, never printed.
#[derive(Clone, Default)]
pub struct SecretValues(Vec<String>);

impl From<Vec<String>> for SecretValues {
    fn from(values: Vec<String>) -> Self {
        Self(values)
    }
}

impl std::ops::Deref for SecretValues {
    type Target = [String];

    fn deref(&self) -> &[String] {
        &self.0
    }
}

impl std::fmt::Debug for SecretValues {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} hidden", self.0.len())
    }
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
    /// Turned off for the whole install, whatever the agent's own switch says.
    TurnedOff,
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
    /// The agent was connected to a global MCP server, or disconnected from it.
    Connected,
    Disconnected,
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
            Self::Connected => "connected",
            Self::Disconnected => "disconnected",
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
            "connected" => Self::Connected,
            "disconnected" => Self::Disconnected,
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

/// An MCP server set up once for the install. Agents are connected to it; none of them owns it.
#[derive(Debug, Clone)]
pub struct GlobalServer {
    pub id: String,
    /// Unique among global servers, and the server key in tool names.
    pub name: String,
    pub description: String,
    /// The settings of kind [`MCP_KIND`]. Only people who set up global servers may see them.
    pub settings: serde_json::Value,
    pub enabled: bool,
    /// The agents connected to it.
    pub agents: Vec<AgentId>,
    pub created_by: String,
    pub created_at: DateTime<Local>,
    pub updated_at: DateTime<Local>,
}

impl GlobalServer {
    /// What a connected agent's tools are built from: it goes through the same kind as a server
    /// of the agent's own, under the global server's id.
    pub fn as_integration(&self, agent_id: &str) -> Integration {
        Integration {
            id: self.id.clone(),
            kind: MCP_KIND.into(),
            family: IntegrationFamily::Mcp,
            name: self.name.clone(),
            settings: self.settings.clone(),
            enabled: self.enabled,
            creator: None,
            agents: vec![agent_id.to_string()],
            created_at: self.created_at,
            updated_at: self.updated_at,
            global: true,
            secret_values: Default::default(),
        }
    }
}

/// An integration kind no agent on this install may use.
#[derive(Debug, Clone, PartialEq)]
pub struct KindOff {
    pub kind: String,
    /// A user id.
    pub turned_off_by: String,
    pub turned_off_at: DateTime<Local>,
}

/// What an install-wide change was made to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum InstallSubject {
    /// An integration kind.
    Kind,
    /// A global MCP server.
    Server,
    /// A global secret. Listed on its own, not with the others.
    Secret,
    Plugin,
}

impl InstallSubject {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kind => "kind",
            Self::Server => "server",
            Self::Secret => "secret",
            Self::Plugin => "plugin",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "kind" => Self::Kind,
            "server" => Self::Server,
            "secret" => Self::Secret,
            "plugin" => Self::Plugin,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum InstallAction {
    TurnedOn,
    TurnedOff,
    Created,
    Edited,
    Deleted,
    /// Agents add it themselves, as without a policy.
    MadeAvailable,
    OnByDefault,
    Required,
    /// For a plugin, as are the next three.
    Installed,
    Updated,
    WentBack,
    Removed,
}

impl InstallAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TurnedOn => "turned_on",
            Self::TurnedOff => "turned_off",
            Self::Created => "created",
            Self::Edited => "edited",
            Self::Deleted => "deleted",
            Self::MadeAvailable => "made_available",
            Self::OnByDefault => "on_by_default",
            Self::Required => "required",
            Self::Installed => "installed",
            Self::Updated => "updated",
            Self::WentBack => "went_back",
            Self::Removed => "removed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "turned_on" => Self::TurnedOn,
            "turned_off" => Self::TurnedOff,
            "created" => Self::Created,
            "edited" => Self::Edited,
            "deleted" => Self::Deleted,
            "made_available" => Self::MadeAvailable,
            "on_by_default" => Self::OnByDefault,
            "required" => Self::Required,
            "installed" => Self::Installed,
            "updated" => Self::Updated,
            "went_back" => Self::WentBack,
            "removed" => Self::Removed,
            _ => return None,
        })
    }
}

/// One recorded change to what the install allows.
#[derive(Debug, Clone, PartialEq)]
pub struct InstallEvent {
    /// Grows with every change. The newest one is the install's revision.
    pub seq: i64,
    pub subject: InstallSubject,
    /// The kind id or the server id.
    pub subject_id: String,
    /// Its name at the time.
    pub subject_name: String,
    /// A user id.
    pub actor: String,
    pub action: InstallAction,
    /// Names of the settings that changed, never their values.
    pub fields: Vec<String>,
    pub at: DateTime<Local>,
}

/// What an install-wide write records about itself; storage fills in the rest of the
/// [`InstallEvent`].
#[derive(Debug, Clone)]
pub struct InstallEventDraft {
    pub actor: String,
    pub action: InstallAction,
    pub fields: Vec<String>,
}

impl InstallEventDraft {
    pub fn new(actor: &str, action: InstallAction) -> Self {
        Self { actor: actor.to_string(), action, fields: vec![] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stored words must read back, or a record silently disappears from its list.
    #[test]
    fn install_integrations_words_round_trip() {
        for action in [EventAction::Connected, EventAction::Disconnected] {
            assert_eq!(EventAction::parse(action.as_str()), Some(action));
        }
        for action in [
            InstallAction::TurnedOn,
            InstallAction::TurnedOff,
            InstallAction::Created,
            InstallAction::Edited,
            InstallAction::Deleted,
            InstallAction::MadeAvailable,
            InstallAction::OnByDefault,
            InstallAction::Required,
            InstallAction::Installed,
            InstallAction::Updated,
            InstallAction::WentBack,
            InstallAction::Removed,
        ] {
            assert_eq!(InstallAction::parse(action.as_str()), Some(action));
        }
        for subject in [InstallSubject::Kind, InstallSubject::Server, InstallSubject::Secret, InstallSubject::Plugin] {
            assert_eq!(InstallSubject::parse(subject.as_str()), Some(subject));
        }
        let status = serde_json::to_value(IntegrationStatus::TurnedOff).unwrap();
        assert_eq!(status, serde_json::json!({ "state": "turned_off" }));
    }
}
