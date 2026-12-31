//! What a person may do to an agent: the one place every agent access check is decided.
//!
//! Three things answer it. The role says what someone may do in this install, including feature
//! limits that cap everyone (owners too). Owning the agent allows everything else. A share allows
//! the grants the owner gave that person.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::auth::Principal;
use crate::schema::{AgentConfig, Preset, ShareGrant};
use crate::service::error::ServiceError;

/// Role permissions that bear on agents.
pub mod perm {
    pub const VIEW_ALL: &str = "agents:view_all";
    pub const MANAGE_ALL: &str = "agents:manage_all";
    pub const CREATE: &str = "agents:create";
    pub const SECRETS: &str = "agents:secrets";
    pub const INTEGRATIONS: &str = "agents:integrations";
    pub const FUNCTIONS: &str = "agents:functions";
    pub const PUBLIC_WEBHOOKS: &str = "agents:public_webhooks";
    pub const SHELL: &str = "agents:shell";
    pub const MODEL_OVERRIDE: &str = "agents:model_override";
    pub const SHARE_CONVERSATIONS: &str = "agents:share_conversations";
    /// Decide what every agent on the install may use, and set up global MCP servers.
    pub const SETTINGS_INTEGRATIONS: &str = "settings:integrations";
    /// Manage the secrets global MCP servers use.
    pub const SETTINGS_SECRETS: &str = "settings:secrets";
    /// Install plugins, which run programs on the server, and decide about them.
    pub const SETTINGS_PLUGINS: &str = "settings:plugins";
    /// Set the cleanup of old conversations and files, and run it now. It deletes everyone's.
    pub const SETTINGS_CLEANUP: &str = "settings:cleanup";
    /// Add the Metavizier addon, and have an agent that has it manage agents for you.
    pub const METAVIZIER: &str = "metavizier";
}

/// Everything a person can do to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgentAction {
    /// See the agent, talk to it, read one's own conversations, consult it.
    Chat,
    /// Memory documents, CORE and skills.
    ReadMemory,
    WriteMemory,
    ReadArtifacts,
    ManageArtifacts,
    /// Scheduled tasks and triggers, with their events and runs.
    ReadTasks,
    ManageTasks,
    OpenPublicWebhook,
    ReadPlatformChats,
    ShareConversation,
    OverrideModel,
    /// The configuration without secrets.
    ViewConfig,
    EditConfig,
    Delete,
    ManageSharing,
    Secrets,
    Integrations,
    Functions,
    Shell,
}

impl AgentAction {
    pub const ALL: [AgentAction; 19] = [
        AgentAction::Chat,
        AgentAction::ReadMemory,
        AgentAction::WriteMemory,
        AgentAction::ReadArtifacts,
        AgentAction::ManageArtifacts,
        AgentAction::ReadTasks,
        AgentAction::ManageTasks,
        AgentAction::OpenPublicWebhook,
        AgentAction::ReadPlatformChats,
        AgentAction::ShareConversation,
        AgentAction::OverrideModel,
        AgentAction::ViewConfig,
        AgentAction::EditConfig,
        AgentAction::Delete,
        AgentAction::ManageSharing,
        AgentAction::Secrets,
        AgentAction::Integrations,
        AgentAction::Functions,
        AgentAction::Shell,
    ];

    /// The grant a sharee needs; `None` is never shareable.
    pub fn grant(self) -> Option<ShareGrant> {
        use AgentAction::*;
        Some(match self {
            Chat => ShareGrant::Chat,
            ReadMemory => ShareGrant::MemoryRead,
            WriteMemory => ShareGrant::MemoryWrite,
            ReadArtifacts => ShareGrant::ArtifactsRead,
            ManageArtifacts => ShareGrant::ArtifactsManage,
            ReadTasks => ShareGrant::TasksRead,
            ManageTasks | OpenPublicWebhook => ShareGrant::TasksManage,
            ReadPlatformChats => ShareGrant::PlatformChats,
            ShareConversation => ShareGrant::ShareConversations,
            OverrideModel => ShareGrant::ModelOverride,
            ViewConfig | EditConfig | Delete | ManageSharing | Secrets | Integrations | Functions | Shell => {
                return None;
            }
        })
    }

    /// The role permission everyone needs for this action, owners included.
    pub fn feature_limit(self) -> Option<&'static str> {
        use AgentAction::*;
        match self {
            OpenPublicWebhook => Some(perm::PUBLIC_WEBHOOKS),
            ShareConversation => Some(perm::SHARE_CONVERSATIONS),
            OverrideModel => Some(perm::MODEL_OVERRIDE),
            Secrets => Some(perm::SECRETS),
            Integrations => Some(perm::INTEGRATIONS),
            Functions => Some(perm::FUNCTIONS),
            Shell => Some(perm::SHELL),
            _ => None,
        }
    }

    /// Allowed on every agent by `agents:view_all`.
    pub fn is_view_all_read(self) -> bool {
        use AgentAction::*;
        matches!(self, Chat | ReadMemory | ReadArtifacts | ReadTasks | ViewConfig)
    }
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied {
    /// The person cannot reach the agent at all.
    NotVisible,
    /// The role lacks a feature limit.
    RoleLacks(&'static str),
    /// The share lacks a grant.
    ShareLacks(ShareGrant),
    /// Only the owner (or an `agents:manage_all` holder) may do this.
    OwnerOnly,
}

impl From<Denied> for ServiceError {
    fn from(denied: Denied) -> Self {
        ServiceError::Forbidden(match denied {
            Denied::NotVisible => "Access denied".into(),
            Denied::RoleLacks(p) => format!("Your role doesn't include {p}"),
            Denied::ShareLacks(g) => format!("Your share doesn't include {g}"),
            Denied::OwnerOnly => "Only the agent's owner can do that".into(),
        })
    }
}

/// The signed-in user, as far as agent access is concerned.
#[derive(Debug, Clone, Copy)]
pub struct Caller<'a> {
    pub user_id: &'a str,
    pub is_system: bool,
    pub permissions: &'a [String],
}

impl<'a> From<&'a Principal> for Caller<'a> {
    fn from(user: &'a Principal) -> Self {
        Self { user_id: &user.user_id, is_system: user.role.is_system, permissions: &user.permissions }
    }
}

impl Caller<'_> {
    pub fn has(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }

    /// Whether this person owns the agent.
    pub fn owns(&self, agent: &AgentConfig) -> bool {
        agent.owner_id.as_deref() == Some(self.user_id)
    }

    /// Whether this person may manage every agent.
    pub fn manages_all(&self) -> bool {
        self.is_system || self.has(perm::MANAGE_ALL)
    }

    /// Whether agents neither owned by nor shared with this person are visible to them.
    pub fn sees_all(&self) -> bool {
        self.manages_all() || self.has(perm::VIEW_ALL)
    }

    /// Owner-level reach on `agent`, before feature limits.
    fn acts_as_owner(&self, agent: &AgentConfig) -> bool {
        self.manages_all() || self.owns(agent)
    }

    /// The grants this person holds on `agent` as a sharee.
    pub fn grants_on<'g>(&self, agent: &'g AgentConfig) -> Option<&'g BTreeSet<ShareGrant>> {
        agent.shared_to.iter().find(|s| s.user_id == self.user_id).map(|s| &s.grants)
    }

    /// May this person do `action` on `agent`.
    pub fn may(&self, agent: &AgentConfig, action: AgentAction) -> Result<(), Denied> {
        if self.is_system {
            return Ok(());
        }
        if let Some(limit) = action.feature_limit()
            && !self.has(limit)
        {
            return Err(Denied::RoleLacks(limit));
        }
        if self.acts_as_owner(agent) {
            return Ok(());
        }
        let views_all = self.has(perm::VIEW_ALL);
        if views_all && action.is_view_all_read() {
            return Ok(());
        }
        match (self.grants_on(agent), action.grant()) {
            (Some(grants), Some(grant)) if grants.contains(&grant) => Ok(()),
            (Some(_), Some(grant)) => Err(Denied::ShareLacks(grant)),
            (Some(_), None) => Err(Denied::OwnerOnly),
            (None, _) if views_all => Err(Denied::OwnerOnly),
            (None, _) => Err(Denied::NotVisible),
        }
    }

    pub fn allows(&self, agent: &AgentConfig, action: AgentAction) -> bool {
        self.may(agent, action).is_ok()
    }
}

/// May `user` do `action` on `agent`, as a service error when not.
pub fn may(user: &Principal, agent: &AgentConfig, action: AgentAction) -> Result<(), ServiceError> {
    Caller::from(user).may(agent, action).map_err(Into::into)
}

/// Whether `user` may do `action` on `agent`.
pub fn allows(user: &Principal, agent: &AgentConfig, action: AgentAction) -> bool {
    Caller::from(user).allows(agent, action)
}

/// May `user` see (and chat with) this agent.
pub fn can_view_agent(user: &Principal, config: &AgentConfig) -> bool {
    allows(user, config, AgentAction::Chat)
}

/// How a person stands with an agent, for clients to decide what to offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentAccess {
    /// `owner`, `admin`, `chat`, `collaborator`, `full`, `custom` or `viewer`.
    pub level: &'static str,
    /// Everything the person may do on the agent now.
    pub actions: Vec<AgentAction>,
}

/// `None` when the person cannot reach the agent.
pub fn access_of(caller: Caller<'_>, agent: &AgentConfig) -> Option<AgentAccess> {
    let actions: Vec<AgentAction> = AgentAction::ALL.into_iter().filter(|a| caller.allows(agent, *a)).collect();
    if !actions.contains(&AgentAction::Chat) {
        return None;
    }
    let level = if caller.owns(agent) {
        "owner"
    } else if caller.manages_all() {
        "admin"
    } else if let Some(grants) = caller.grants_on(agent) {
        match Preset::of(grants) {
            Some(Preset::Chat) => "chat",
            Some(Preset::Collaborator) => "collaborator",
            Some(Preset::Full) => "full",
            None => "custom",
        }
    } else {
        "viewer"
    };
    Some(AgentAccess { level, actions })
}

/// The chat platform a conversation slug belongs to, if any.
pub fn platform_of_slug(channel: &str) -> Option<&'static str> {
    if channel.starts_with("discord__") {
        Some("discord")
    } else if channel.starts_with("telegram__") {
        Some("telegram")
    } else if channel.starts_with("whatsapp__") {
        Some("whatsapp")
    } else {
        None
    }
}

/// System bypasses; otherwise the principal needs `permission`.
pub fn require(user: &Principal, permission: &str) -> Result<(), ServiceError> {
    if user.role.is_system || user.permissions.iter().any(|p| p == permission) {
        Ok(())
    } else {
        Err(ServiceError::Forbidden("Forbidden: insufficient permissions".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Requester, Share};
    use AgentAction::*;

    fn agent(owner: &str) -> AgentConfig {
        let mut a: AgentConfig = serde_json::from_value(serde_json::json!({
            "name": "a", "owner_id": owner, "system_prompt": null, "description": null,
            "provider": "dummyplug", "model": "m", "thinking_depth": 1,
            "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
            "prompt_timeout": "1m", "heartbeat_interval": "1m"
        }))
        .unwrap();
        a.shared_to = vec![
            Share::new("chat", Preset::Chat),
            Share::new("collab", Preset::Collaborator),
            Share::new("full", Preset::Full),
            Share::new("viewer_full", Preset::Full),
        ];
        a
    }

    const LIMITS: [&str; 7] = [
        perm::SECRETS,
        perm::INTEGRATIONS,
        perm::FUNCTIONS,
        perm::PUBLIC_WEBHOOKS,
        perm::SHELL,
        perm::MODEL_OVERRIDE,
        perm::SHARE_CONVERSATIONS,
    ];

    /// Who, with which role permissions besides the feature limits.
    fn people() -> Vec<(&'static str, &'static str, bool, Vec<&'static str>)> {
        vec![
            ("system", "root", true, vec![]),
            ("owner", "alice", false, vec![]),
            ("manage_all", "admin", false, vec![perm::MANAGE_ALL]),
            ("view_all", "erin", false, vec![perm::VIEW_ALL]),
            ("chat", "chat", false, vec![]),
            ("collab", "collab", false, vec![]),
            ("full", "full", false, vec![]),
            ("view_all+full", "viewer_full", false, vec![perm::VIEW_ALL]),
            ("stranger", "zed", false, vec![]),
        ]
    }

    /// The expected answer, written out as the spec's tables say.
    fn expected(who: &str, action: AgentAction, limits_held: bool) -> bool {
        if who == "system" {
            return true;
        }
        if action.feature_limit().is_some() && !limits_held {
            return false;
        }
        let collaborator = [Chat, ReadMemory, ReadArtifacts, ReadTasks];
        let full_only = [WriteMemory, ManageArtifacts, ManageTasks, OpenPublicWebhook, ReadPlatformChats, ShareConversation, OverrideModel];
        match who {
            "owner" | "manage_all" => true,
            "view_all" => collaborator.contains(&action) || action == ViewConfig,
            "chat" => action == Chat,
            "collab" => collaborator.contains(&action),
            "full" => collaborator.contains(&action) || full_only.contains(&action),
            "view_all+full" => collaborator.contains(&action) || full_only.contains(&action) || action == ViewConfig,
            "stranger" => false,
            _ => unreachable!(),
        }
    }

    #[test]
    fn every_action_for_every_person_matches_the_tables() {
        let a = agent("alice");
        let mut mismatches = Vec::new();
        for (who, id, system, base) in people() {
            for limits_held in [true, false] {
                let mut perms: Vec<String> = base.iter().map(|p| p.to_string()).collect();
                if limits_held {
                    perms.extend(LIMITS.iter().map(|p| p.to_string()));
                }
                let caller = Caller { user_id: id, is_system: system, permissions: &perms };
                for action in AgentAction::ALL {
                    if caller.allows(&a, action) != expected(who, action, limits_held) {
                        mismatches.push(format!("{who} limits={limits_held} {action:?}"));
                    }
                }
            }
        }
        assert!(mismatches.is_empty(), "{mismatches:#?}");
    }

    #[test]
    fn only_a_system_role_has_metavizier_without_being_given_it() {
        let person = |is_system, permissions: &[&str]| Principal {
            user_id: "u".into(),
            username: "u".into(),
            role: crate::auth::Role {
                role_id: "r".into(),
                name: "r".into(),
                permissions: vec![],
                is_system,
                created_at: crate::time::now(),
                models: None,
            },
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            method: crate::auth::AuthMethod::Jwt,
        };
        let every_other = [LIMITS.as_slice(), &[perm::MANAGE_ALL, perm::VIEW_ALL, perm::CREATE]].concat();
        assert!(require(&person(false, &every_other), perm::METAVIZIER).is_err());
        assert!(require(&person(false, &[perm::METAVIZIER]), perm::METAVIZIER).is_ok());
        assert!(require(&person(true, &[]), perm::METAVIZIER).is_ok());
    }

    #[test]
    fn refusals_say_what_is_missing() {
        let a = agent("alice");
        let none: Vec<String> = vec![];
        let chat = Caller { user_id: "chat", is_system: false, permissions: &none };
        assert_eq!(chat.may(&a, WriteMemory), Err(Denied::ShareLacks(ShareGrant::MemoryWrite)));
        assert_eq!(chat.may(&a, Delete), Err(Denied::OwnerOnly));
        let owner = Caller { user_id: "alice", is_system: false, permissions: &none };
        assert_eq!(owner.may(&a, Secrets), Err(Denied::RoleLacks(perm::SECRETS)));
        let stranger = Caller { user_id: "zed", is_system: false, permissions: &none };
        assert_eq!(stranger.may(&a, Chat), Err(Denied::NotVisible));
        let msg = |d: Denied| match ServiceError::from(d) {
            ServiceError::Forbidden(m) => m,
            other => panic!("{other:?}"),
        };
        assert_eq!(msg(Denied::RoleLacks(perm::SECRETS)), "Your role doesn't include agents:secrets");
        assert_eq!(msg(Denied::ShareLacks(ShareGrant::MemoryWrite)), "Your share doesn't include memory:write");
    }

    #[test]
    fn an_agent_without_an_owner_is_reached_only_through_manage_all() {
        let mut a = agent("alice");
        a.owner_id = None;
        let none: Vec<String> = vec![];
        assert!(!Caller { user_id: "alice", is_system: false, permissions: &none }.allows(&a, EditConfig));
        let admin = vec![perm::MANAGE_ALL.to_string()];
        assert!(Caller { user_id: "admin", is_system: false, permissions: &admin }.allows(&a, ManageSharing));
    }

    #[test]
    fn access_reports_the_level_and_actions() {
        let a = agent("alice");
        let none: Vec<String> = vec![];
        let level = |id: &'static str, perms: &[String]| {
            access_of(Caller { user_id: id, is_system: false, permissions: perms }, &a).map(|x| x.level)
        };
        assert_eq!(level("alice", &none), Some("owner"));
        assert_eq!(level("chat", &none), Some("chat"));
        assert_eq!(level("collab", &none), Some("collaborator"));
        assert_eq!(level("full", &none), Some("full"));
        assert_eq!(level("zed", &none), None);
        assert_eq!(level("erin", &[perm::VIEW_ALL.to_string()]), Some("viewer"));
        assert_eq!(level("admin", &[perm::MANAGE_ALL.to_string()]), Some("admin"));
        let chat = access_of(Caller { user_id: "chat", is_system: false, permissions: &none }, &a).unwrap();
        assert_eq!(chat.actions, vec![Chat]);
    }

    #[test]
    fn require_and_platform_slugs() {
        let p = |perms: &[&str]| Principal {
            user_id: "b".into(),
            username: "b".into(),
            role: crate::auth::Role {
                role_id: "r".into(),
                name: "r".into(),
                permissions: perms.iter().map(|p| p.to_string()).collect(),
                is_system: false,
                created_at: crate::time::now(),
                models: None,
            },
            permissions: perms.iter().map(|p| p.to_string()).collect(),
            method: crate::auth::AuthMethod::Jwt,
        };
        assert!(require(&p(&["x"]), "x").is_ok());
        assert!(require(&p(&[]), "x").is_err());
        assert_eq!(platform_of_slug("discord__1"), Some("discord"));
        assert_eq!(platform_of_slug("http__a__b"), None);
    }

    #[test]
    fn requester_still_round_trips_through_serde() {
        let actor = Requester::Agent("dp-a".into());
        let json = serde_json::to_string(&actor).unwrap();
        assert_eq!(serde_json::from_str::<Requester>(&json).unwrap(), actor);
    }
}
