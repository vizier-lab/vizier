//! What the whole install allows, for people whose role includes it: which kinds are on, the
//! global MCP servers, and the record of changes. Writes go through
//! [`crate::integrations::install`].

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{
    ServiceError, Services,
    integrations::{actor, agents_by_id, refusal, storage, usernames},
};
use crate::{
    access::{Caller, can_view_agent, perm},
    auth::Principal,
    integrations::{
        install::{self, NewServer, ServerPatch},
        policy,
    },
    schema::{
        AgentConfig, AgentId, GlobalServer, InstallAction, InstallSubject, Integration, IntegrationFamily, MCP_KIND,
        policy::{Availability, ChosenRule, ConnectionPolicy, PolicyRule, PolicySubject, PolicySubjectKind},
    },
    storage::{
        connection_policy::ConnectionPolicyStorage,
        global_secret::GlobalSecretStorage, install_integration::InstallIntegrationStorage, integration::IntegrationStorage,
    },
    time::Timestamp,
};

/// An agent that uses something. Whoever sets up integrations for everyone sees all of them by
/// name, also those they cannot open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub id: String,
    pub family: IntegrationFamily,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub on: bool,
    /// What agents have it without setting it up themselves.
    pub availability: Availability,
    /// How many agents that is.
    pub agents_covered: usize,
    /// The agents that have it, by name, set up themselves or given by an administrator: who
    /// turning it off affects.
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
    /// Which agents have it without being connected by anyone.
    pub availability: Availability,
    /// How many agents that is.
    pub agents_covered: usize,
    #[cfg_attr(feature = "utoipa", schema(value_type = Object))]
    pub settings: serde_json::Value,
    /// The agents that have it, by name, connected by their owner or given by an administrator.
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

/// What an administrator decided about one addon or global server.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PolicyView {
    pub subject_kind: PolicySubjectKind,
    /// The addon's kind id, or the server's id.
    pub subject: String,
    /// For all agents, there now or later.
    pub all: PolicyRule,
    /// For agents picked by hand. It wins over `all`, setting by setting.
    pub chosen: ChosenRule,
    /// How many agents have a setup of their own under it, which is kept.
    pub own_setups: usize,
}

/// What saving a policy would do.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PolicyCheck {
    /// How many agents have it through the policy.
    pub agents_covered: usize,
    /// How many of them don't have it now.
    pub agents_gained: usize,
    /// How many of them have a server of their own by the same name.
    pub names_in_the_way: usize,
    /// Settings agents can't change, with those locked because a secret is shared.
    pub locked: Vec<String>,
    /// Required settings that need a value first.
    pub needs_settings: Vec<String>,
    /// Why it can't be saved as it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Which agents have something because of `policy`.
fn covered(policy: &ConnectionPolicy, agents: &HashMap<AgentId, AgentConfig>) -> Vec<AgentId> {
    agents.keys().filter(|id| policy.for_agent(id).availability != Availability::Available).cloned().collect()
}

fn strongest(policy: &ConnectionPolicy) -> Availability {
    policy.all.availability.max(policy.chosen.rule.availability)
}

async fn policies(s: &Services) -> Result<HashMap<PolicySubject, ConnectionPolicy>, ServiceError> {
    let policies = s.deps().storage.list_policies().await.map_err(storage)?;
    Ok(policies.into_iter().map(|policy| (policy.subject.clone(), policy)).collect())
}

/// What it takes to say which agents have something.
struct Having {
    agents: HashMap<AgentId, AgentConfig>,
    policies: HashMap<PolicySubject, ConnectionPolicy>,
    opted_out: BTreeSet<(PolicySubject, AgentId)>,
    integrations: Vec<Integration>,
}

impl Having {
    async fn read(s: &Services) -> Result<Self, ServiceError> {
        let store = &s.deps().storage;
        Ok(Self {
            agents: agents_by_id(s).await,
            policies: policies(s).await?,
            opted_out: store.list_opt_outs().await.map_err(storage)?,
            integrations: store.list_integrations().await.map_err(storage)?,
        })
    }

    /// The agents that have `subject`: those in `on`, which set it up themselves, and those a
    /// policy gives it to. One on by default is not given to the ones in `own_way`.
    fn with(&self, subject: &PolicySubject, on: HashSet<AgentId>, own_way: &HashSet<AgentId>) -> HashSet<AgentId> {
        let mut have = on;
        if let Some(policy) = self.policies.get(subject) {
            have.extend(covered(policy, &self.agents).into_iter().filter(|id| {
                let refused = || own_way.contains(id) || self.opted_out.contains(&(subject.clone(), id.clone()));
                policy.for_agent(id).availability == Availability::Required || !refused()
            }));
        }
        have
    }

    fn addon(&self, kind: &str) -> HashSet<AgentId> {
        let rows = || self.integrations.iter().filter(|i| i.kind == kind);
        let on = rows().filter(|i| i.enabled).flat_map(|i| i.agents.clone()).collect();
        self.with(&PolicySubject::addon(kind), on, &rows().flat_map(|i| i.agents.clone()).collect())
    }

    fn server(&self, server: &GlobalServer) -> HashSet<AgentId> {
        let same_name = self.integrations.iter().filter(|i| i.family == IntegrationFamily::Mcp && i.name == server.name);
        let own_way = same_name.flat_map(|i| i.agents.clone()).collect();
        self.with(&PolicySubject::server(&server.id), server.agents.iter().cloned().collect(), &own_way)
    }
}

/// The agents that have each of these addons, by name.
pub(super) async fn agents_with(s: &Services, who: &Principal, kinds: &[&str]) -> Result<HashMap<String, Vec<UsingAgent>>, ServiceError> {
    let having = Having::read(s).await?;
    Ok(kinds.iter().map(|kind| (kind.to_string(), using(who, &having.agents, &having.addon(kind)))).collect())
}

/// Refuse a subject that doesn't exist.
async fn known(s: &Services, subject: &PolicySubject) -> Result<(), ServiceError> {
    match subject.kind {
        PolicySubjectKind::Addon => install::addon_kind(s.deps(), &subject.id).map(|_| ()).map_err(refusal),
        PolicySubjectKind::Server => match s.deps().storage.get_global_server(&subject.id).await.map_err(storage)? {
            Some(_) => Ok(()),
            None => Err(ServiceError::NotFound("global server not found".into())),
        },
    }
}

async fn own_setups(s: &Services, subject: &PolicySubject) -> Result<HashSet<AgentId>, ServiceError> {
    Ok(match subject.kind {
        PolicySubjectKind::Addon => {
            let all = s.deps().storage.list_integrations().await.map_err(storage)?;
            all.into_iter().filter(|i| i.kind == subject.id).flat_map(|i| i.agents).collect()
        }
        PolicySubjectKind::Server => {
            let server = s.deps().storage.get_global_server(&subject.id).await.map_err(storage)?;
            server.into_iter().flat_map(|server| server.agents).collect()
        }
    })
}

pub async fn get_policy(s: &Services, who: &Principal, subject: PolicySubject) -> Result<PolicyView, ServiceError> {
    require(who)?;
    known(s, &subject).await?;
    let own_setups = own_setups(s, &subject).await?.len();
    let policy = policies(s).await?.remove(&subject).unwrap_or_else(|| ConnectionPolicy::new(subject));
    Ok(PolicyView {
        subject_kind: policy.subject.kind,
        subject: policy.subject.id,
        all: policy.all,
        chosen: policy.chosen,
        own_setups,
    })
}

/// Replace a policy whole. Agents have it from their next turn.
pub async fn set_policy(s: &Services, who: &Principal, policy: ConnectionPolicy) -> Result<PolicyView, ServiceError> {
    require(who)?;
    let subject = policy.subject.clone();
    install::set_policy(s.deps(), &actor(who), policy).await.map_err(refusal)?;
    get_policy(s, who, subject).await
}

/// What [`set_policy`] would do, without doing it.
pub async fn check_policy(s: &Services, who: &Principal, policy: ConnectionPolicy) -> Result<PolicyCheck, ServiceError> {
    require(who)?;
    known(s, &policy.subject).await?;
    let agents = agents_by_id(s).await;
    let covered = covered(&policy, &agents);
    let now = policies(s).await?.remove(&policy.subject);
    let own = own_setups(s, &policy.subject).await?;
    let has = |id: &AgentId| {
        own.contains(id) || now.as_ref().is_some_and(|now| now.for_agent(id).availability != Availability::Available)
    };
    let mut out = PolicyCheck {
        agents_covered: covered.len(),
        agents_gained: covered.iter().filter(|id| !has(id)).count(),
        names_in_the_way: 0,
        locked: vec![],
        needs_settings: vec![],
        problem: None,
    };
    match policy.subject.kind {
        PolicySubjectKind::Addon => {
            let kind = install::addon_kind(s.deps(), &policy.subject.id).map_err(refusal)?;
            let mut locked = policy::locked_fields(kind.as_ref(), &policy.all);
            locked.extend(policy::locked_fields(kind.as_ref(), &policy.chosen.rule));
            out.locked = locked.into_iter().collect();
            if let Err(problem) = policy::check(kind.as_ref(), &policy) {
                if let policy::Problem::NeedsSettings(fields) = &problem {
                    out.needs_settings = fields.clone();
                }
                out.problem = Some(install::refused(kind.as_ref(), problem).to_string());
            }
        }
        PolicySubjectKind::Server => {
            let name = s.deps().storage.get_global_server(&policy.subject.id).await.map_err(storage)?.map(|s| s.name);
            let covered = covered.into_iter().collect();
            let taken = s.deps().storage.count_own_servers_named(name.as_deref().unwrap_or_default(), Some(&covered));
            out.names_in_the_way = taken.await.map_err(storage)?;
        }
    }
    Ok(out)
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
    let having = Having::read(s).await?;
    let (agents, policies) = (&having.agents, &having.policies);
    let users = usernames(s).await;
    let mut out: Vec<InstallKind> = s
        .deps()
        .integration_kinds
        .by_family(None)
        .iter()
        .map(|kind| {
            let listing = kind.listing();
            let off = off.iter().find(|off| off.kind == kind.id());
            let policy = policies.get(&PolicySubject::addon(kind.id()));
            InstallKind {
                id: kind.id().to_string(),
                family: kind.family(),
                name: listing.name.into_owned(),
                description: listing.description.into_owned(),
                icon: listing.icon.into_owned(),
                on: off.is_none(),
                availability: policy.map(strongest).unwrap_or_default(),
                agents_covered: policy.map_or(0, |policy| covered(policy, agents).len()),
                agents: using(who, agents, &having.addon(kind.id())),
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
    having: &Having,
    secrets: &HashSet<String>,
    server: GlobalServer,
) -> GlobalServerView {
    let policy = having.policies.get(&PolicySubject::server(&server.id));
    let kind = s.deps().integration_kinds.get(MCP_KIND);
    let mut missing_secrets = install::secrets_of(s.deps(), &server);
    missing_secrets.retain(|name| !secrets.contains(name));
    GlobalServerView {
        missing_secrets,
        availability: policy.map(strongest).unwrap_or_default(),
        agents_covered: policy.map_or(0, |policy| covered(policy, &having.agents).len()),
        agents: using(who, &having.agents, &having.server(&server)),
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
    let having = Having::read(s).await?;
    Ok(servers.into_iter().map(|server| view(s, who, &having, &secrets, server)).collect())
}

pub async fn create_server(s: &Services, who: &Principal, new: NewServer) -> Result<GlobalServerView, ServiceError> {
    require(who)?;
    let server = install::create_server(s.deps(), &actor(who), new).await.map_err(server_refusal)?;
    Ok(view(s, who, &Having::read(s).await?, &stored_secrets(s).await?, server))
}

pub async fn update_server(
    s: &Services,
    who: &Principal,
    id: &str,
    patch: ServerPatch,
) -> Result<GlobalServerView, ServiceError> {
    require(who)?;
    let server = install::update_server(s.deps(), &actor(who), id, patch).await.map_err(server_refusal)?;
    Ok(view(s, who, &Having::read(s).await?, &stored_secrets(s).await?, server))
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
    let count = Having::read(s).await?.server(&server).len();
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
