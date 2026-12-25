//! What the whole install allows, for people whose role includes it: which kinds are on, the
//! global MCP servers, and the record of changes. Writes go through
//! [`crate::integrations::install`].

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::{
    ServiceError, Services,
    integrations::{actor, agents_by_id, refusal, storage, usernames},
};
use crate::{
    access::{Caller, can_view_agent, perm},
    auth::Principal,
    integrations::install::{self, NewServer, ServerPatch},
    schema::{
        AgentConfig, AgentId, GlobalServer, InstallAction, InstallSubject, IntegrationFamily, MCP_KIND,
    },
    storage::{
        global_secret::GlobalSecretStorage, install_integration::InstallIntegrationStorage, integration::IntegrationStorage,
    },
    time::Timestamp,
};

/// An agent that uses something. Whoever sets up integrations for everyone sees all of them by
/// name, also those they cannot open.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UsingAgent {
    pub agent_id: AgentId,
    pub name: String,
    /// Whether the person asking can open this agent.
    pub can_open: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct InstallKind {
    /// `mcp` is the switch for agents' own MCP servers.
    pub id: &'static str,
    pub family: IntegrationFamily,
    pub name: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
    pub on: bool,
    /// The agents that have it and have it on themselves, by name: who turning it off affects.
    pub agents: Vec<UsingAgent>,
    /// The username of whoever turned it off.
    pub turned_off_by: Option<String>,
    #[cfg_attr(feature = "utoipa", schema(value_type = Option<String>, format = DateTime))]
    pub turned_off_at: Option<Timestamp>,
}

/// A global server as the people who set them up see it, its secrets masked.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct GlobalServerView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: serde_json::Value,
    /// The agents connected to it, by name.
    pub agents: Vec<UsingAgent>,
    /// The global secrets it refers to that don't exist. It doesn't work until they do.
    pub missing_secrets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct GlobalServerDeleted {
    /// How many agents were connected to it.
    pub affected_agents: usize,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct InstallEventItem {
    pub seq: i64,
    pub subject: InstallSubject,
    /// Its name at the time.
    pub subject_name: String,
    pub action: InstallAction,
    /// Names of the settings changed, never their values.
    pub fields: Vec<String>,
    pub actor_name: String,
    #[cfg_attr(feature = "utoipa", schema(value_type = String, format = DateTime))]
    pub at: Timestamp,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct InstallEventPage {
    pub items: Vec<InstallEventItem>,
    /// Pass as `before` for the next page; absent on the last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<i64>,
}

fn require(who: &Principal) -> Result<(), ServiceError> {
    let caller = Caller::from(who);
    if caller.is_system || caller.has(perm::SETTINGS_INTEGRATIONS) {
        return Ok(());
    }
    Err(ServiceError::MissingPermission {
        permission: perm::SETTINGS_INTEGRATIONS.into(),
        message: format!("Your role doesn't include {}", perm::SETTINGS_INTEGRATIONS),
    })
}

/// `ids` as agents, by name. One that no longer exists is left out.
fn using<'a>(
    who: &Principal,
    agents: &HashMap<AgentId, AgentConfig>,
    ids: impl IntoIterator<Item = &'a AgentId>,
) -> Vec<UsingAgent> {
    let mut out: Vec<UsingAgent> = ids
        .into_iter()
        .filter_map(|id| {
            let config = agents.get(id)?;
            Some(UsingAgent { agent_id: id.clone(), name: config.name.clone(), can_open: can_view_agent(who, config) })
        })
        .collect();
    out.sort_by_cached_key(|agent| (agent.name.to_lowercase(), agent.agent_id.clone()));
    out.dedup();
    out
}

/// Every kind this build offers, by name.
pub async fn list_kinds(s: &Services, who: &Principal) -> Result<Vec<InstallKind>, ServiceError> {
    require(who)?;
    let store = &s.deps().storage;
    let off = store.list_kinds_off().await.map_err(storage)?;
    let integrations = store.list_integrations().await.map_err(storage)?;
    let agents = agents_by_id(s).await;
    let users = usernames(s).await;
    let mut out: Vec<InstallKind> = s
        .deps()
        .integration_kinds
        .by_family(None)
        .iter()
        .map(|kind| {
            let listing = kind.listing();
            let off = off.iter().find(|off| off.kind == kind.id());
            let have_it_on = integrations.iter().filter(|i| i.kind == kind.id() && i.enabled).flat_map(|i| &i.agents);
            InstallKind {
                id: kind.id(),
                family: kind.family(),
                name: listing.name,
                description: listing.description,
                icon: listing.icon,
                on: off.is_none(),
                agents: using(who, &agents, have_it_on),
                turned_off_by: off.map(|off| users.get(&off.turned_off_by).unwrap_or(&off.turned_off_by).clone()),
                turned_off_at: off.map(|off| off.turned_off_at),
            }
        })
        .collect();
    out.sort_by_key(|kind| kind.name.to_lowercase());
    Ok(out)
}

/// Turn a kind on or off for every agent.
pub async fn set_kind(s: &Services, who: &Principal, kind: &str, on: bool) -> Result<InstallKind, ServiceError> {
    require(who)?;
    let unknown = || ServiceError::NotFound(format!("there is no integration kind '{kind}'"));
    if s.deps().integration_kinds.get(kind).is_none() {
        return Err(unknown());
    }
    install::set_kind_on(s.deps(), &actor(who), kind, on).await.map_err(refusal)?;
    list_kinds(s, who).await?.into_iter().find(|entry| entry.id == kind).ok_or_else(unknown)
}

/// The names of the global secrets that exist.
async fn stored_secrets(s: &Services) -> Result<HashSet<String>, ServiceError> {
    Ok(s.deps().storage.list_global_secrets().await.map_err(storage)?.into_iter().map(|secret| secret.name).collect())
}

fn view(
    s: &Services,
    who: &Principal,
    agents: &HashMap<AgentId, AgentConfig>,
    secrets: &HashSet<String>,
    server: GlobalServer,
) -> GlobalServerView {
    let kind = s.deps().integration_kinds.get(MCP_KIND);
    let mut missing_secrets = install::secrets_of(s.deps(), &server);
    missing_secrets.retain(|name| !secrets.contains(name));
    GlobalServerView {
        missing_secrets,
        agents: using(who, agents, &server.agents),
        settings: kind.map_or_else(|| serde_json::json!({}), |kind| kind.redact(&server.settings)),
        id: server.id,
        name: server.name,
        description: server.description,
        enabled: server.enabled,
    }
}

pub async fn list_servers(s: &Services, who: &Principal) -> Result<Vec<GlobalServerView>, ServiceError> {
    require(who)?;
    let servers = s.deps().storage.list_global_servers().await.map_err(storage)?;
    let secrets = stored_secrets(s).await?;
    let agents = agents_by_id(s).await;
    Ok(servers.into_iter().map(|server| view(s, who, &agents, &secrets, server)).collect())
}

pub async fn create_server(s: &Services, who: &Principal, new: NewServer) -> Result<GlobalServerView, ServiceError> {
    require(who)?;
    let server = install::create_server(s.deps(), &actor(who), new).await.map_err(server_refusal)?;
    Ok(view(s, who, &agents_by_id(s).await, &stored_secrets(s).await?, server))
}

pub async fn update_server(
    s: &Services,
    who: &Principal,
    id: &str,
    patch: ServerPatch,
) -> Result<GlobalServerView, ServiceError> {
    require(who)?;
    let server = install::update_server(s.deps(), &actor(who), id, patch).await.map_err(server_refusal)?;
    Ok(view(s, who, &agents_by_id(s).await, &stored_secrets(s).await?, server))
}

/// Delete it for every agent. With agents connected it needs `confirm`.
pub async fn delete_server(
    s: &Services,
    who: &Principal,
    id: &str,
    confirm: bool,
) -> Result<GlobalServerDeleted, ServiceError> {
    require(who)?;
    let server = s
        .deps()
        .storage
        .get_global_server(id)
        .await
        .map_err(storage)?
        .ok_or_else(|| ServiceError::NotFound("global server not found".into()))?;
    let count = server.agents.len();
    if count > 0 && !confirm {
        return Err(ServiceError::Conflict {
            message: format!("in use by {count} agent(s); resend with ?confirm=true to delete anyway"),
            code: Some("attached".into()),
            data: Some(serde_json::json!({ "error": "attached", "count": count })),
        });
    }
    let affected = install::delete_server(s.deps(), &actor(who), id).await.map_err(server_refusal)?;
    Ok(GlobalServerDeleted { affected_agents: affected.len() })
}

fn server_refusal(e: crate::integrations::service::ServiceError) -> ServiceError {
    match refusal(e) {
        ServiceError::NotFound(_) => ServiceError::NotFound("global server not found".into()),
        other => other,
    }
}

/// Who changed what for the whole install, newest first.
pub async fn list_events(
    s: &Services,
    who: &Principal,
    before: Option<i64>,
    limit: Option<usize>,
) -> Result<InstallEventPage, ServiceError> {
    require(who)?;
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let events = s.deps().storage.list_install_events(before, limit).await.map_err(storage)?;
    let users = usernames(s).await;
    let next = (events.len() == limit).then(|| events.last().map(|event| event.seq)).flatten();
    let items = events
        .into_iter()
        .map(|event| InstallEventItem {
            seq: event.seq,
            subject: event.subject,
            subject_name: event.subject_name,
            action: event.action,
            fields: event.fields,
            actor_name: users.get(&event.actor).cloned().unwrap_or(event.actor),
            at: event.at,
        })
        .collect();
    Ok(InstallEventPage { items, next })
}
