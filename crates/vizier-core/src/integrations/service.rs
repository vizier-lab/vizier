//! The one write path for integrations and grants (specs/017-agent-self-integrations research
//! R2), used by the HTTP handlers and the agents' self-management tools alike, so a person and
//! an agent are held to the same rules. Each write validates through the kind, saves with its
//! change record in one transaction, and publishes `IntegrationChanged` after the commit.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::{
    dependencies::VizierDependencies,
    integrations::{
        access::{self, Caller},
        effective,
        kind::IntegrationKind,
        policy::{self, AgentPolicies, PolicyNote},
        references::{self, Target},
    },
    schema::{
        AgentConfig, AgentId, EventAction, EventDraft, GlobalServer, Integration,
        IntegrationChanged, IntegrationFamily, IntegrationStatus, Requester,
        policy::{Availability, PolicyRule, PolicySubject},
    },
    storage::{
        agent::AgentStorage,
        connection_policy::ConnectionPolicyStorage,
        install_integration::InstallIntegrationStorage,
        integration::{IntegrationConflict, IntegrationStorage},
    },
    transport::VizierTransport,
};

/// Who is changing an integration.
#[derive(Debug, Clone)]
pub enum Actor<'a> {
    Person(Caller<'a>),
    /// An agent doing what this person asked of it, with their access. It is held to the rules
    /// for agents as well as to the person's.
    OnBehalf(Caller<'a>),
    /// An agent changing its own integrations, from `session`, with the families it was
    /// granted read at the time of the call.
    Agent {
        agent_id: &'a str,
        session: Option<String>,
        granted: Vec<IntegrationFamily>,
    },
}

impl Actor<'_> {
    pub fn requester(&self) -> Requester {
        match self {
            Self::Person(caller) | Self::OnBehalf(caller) => Requester::User(caller.user_id.to_string()),
            Self::Agent { agent_id, .. } => Requester::Agent(agent_id.to_string()),
        }
    }

    /// Whether the agent's readers are notified here. A change made on a person's behalf tells
    /// the owner through the agent changes record instead.
    fn notifies(&self) -> bool {
        !matches!(self, Self::OnBehalf(_))
    }

    fn draft(&self, action: EventAction) -> EventDraft {
        let mut draft = EventDraft::new(self.requester(), action);
        if let Self::Agent { session, .. } = self {
            draft.session = session.clone();
        }
        draft
    }
}

#[derive(Debug)]
pub enum ServiceError {
    /// Missing, or not visible to the actor.
    NotFound,
    Forbidden(String),
    /// The person's role lacks this permission, which the kind asks for.
    MissingPermission(&'static str),
    /// Refused by the kind's validation, or malformed.
    Invalid(String),
    Conflict(IntegrationConflict),
    Storage(anyhow::Error),
    /// This build lacks the engine flag the kind needs.
    CapabilityUnavailable(&'static str),
    /// An administrator turned it off for the whole install.
    TurnedOff { name: String },
    /// An administrator requires it on this agent.
    Required { name: String },
    /// An administrator set these settings.
    Locked { name: String, fields: Vec<String> },
    /// It can't be required while these settings have no value.
    NeedsSettings { name: String, fields: Vec<String> },
}

impl ServiceError {
    pub fn from_storage(e: anyhow::Error) -> Self {
        match e.downcast::<IntegrationConflict>() {
            Ok(conflict) => Self::Conflict(conflict),
            Err(e) => Self::Storage(e),
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Forbidden(_) | Self::MissingPermission(_) => "forbidden",
            Self::Invalid(_) => "invalid",
            Self::Conflict(conflict) => conflict.code(),
            Self::Storage(_) => "error",
            Self::CapabilityUnavailable(_) => "capability_unavailable",
            Self::TurnedOff { .. } => "turned_off",
            Self::Required { .. } | Self::Locked { .. } => "set_by_administrator",
            Self::NeedsSettings { .. } => "needs_setting",
        }
    }
}

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "integration not found"),
            Self::Forbidden(message) | Self::Invalid(message) => write!(f, "{message}"),
            Self::MissingPermission(permission) => write!(f, "Your role doesn't include {permission}"),
            Self::Conflict(conflict) => write!(f, "{conflict}"),
            Self::Storage(e) => write!(f, "{e}"),
            Self::CapabilityUnavailable(flag) => {
                let name = crate::build::engine_flag(flag).map_or(*flag, |f| f.name);
                write!(f, "this build has no {name}; rebuild with the {flag} feature")
            }
            Self::TurnedOff { name } => write!(f, "{name} is turned off for this install"),
            Self::Required { name } => write!(f, "{name} is required here by your administrator"),
            Self::Locked { name, fields } => {
                write!(f, "your administrator set {} of {name}, so it can't be changed here", fields.join(", "))
            }
            Self::NeedsSettings { name, fields } => {
                write!(f, "give {name} a value for {} first", fields.join(", "))
            }
        }
    }
}

pub type ServiceResult<T> = Result<T, ServiceError>;

/// The kind a write needs. One this build left out, or whose flag it lacks, is refused as a
/// missing capability so every caller (a person, an agent) hears which flag to rebuild with.
fn usable_kind(deps: &VizierDependencies, id: &str) -> ServiceResult<Arc<dyn IntegrationKind>> {
    if let Some(flag) = deps.integration_kinds.missing_flag(id) {
        return Err(ServiceError::CapabilityUnavailable(flag));
    }
    deps.integration_kinds
        .get(id)
        .ok_or_else(|| ServiceError::Invalid(format!("unknown kind '{id}'")))
}

/// The agent's own view of its integrations, or nothing if it cannot be reached. Channel
/// connections are answered by `channels::connections::status_of` instead.
pub async fn agent_statuses(deps: &VizierDependencies, agent_id: &str) -> HashMap<String, IntegrationStatus> {
    // The agent's own view of its integrations, through the seam. An agent that cannot be
    // reached has no integrations to report, which is what this returned before.
    let mut statuses = deps.agents
        .integration_status(agent_id)
        .await
        .unwrap_or_default();
    match effective::in_use(&deps.storage, &deps.integration_kinds, agent_id).await {
        Ok(in_use) => {
            statuses.extend(in_use.turned_off.into_iter().map(|id| (id, IntegrationStatus::TurnedOff)));
            let unusable = in_use.unusable.into_iter();
            statuses.extend(unusable.map(|(id, last_error)| (id, IntegrationStatus::Failed { last_error })));
        }
        Err(e) => tracing::warn!(agent_id, "cannot tell which of its integrations are turned off: {e}"),
    }
    statuses
}

/// What people and agents are shown for one integration, given [`agent_statuses`]. Turned off
/// for the install wins over the agent's own switch, which would not bring it back.
pub fn shown_status(
    deps: &VizierDependencies,
    integration: &Integration,
    statuses: &HashMap<String, IntegrationStatus>,
) -> IntegrationStatus {
    let reported = statuses.get(&integration.id);
    if reported == Some(&IntegrationStatus::TurnedOff) {
        return IntegrationStatus::TurnedOff;
    }
    if !integration.enabled {
        return IntegrationStatus::Disabled;
    }
    // Before what its reader says: one whose secret is gone may take a moment to stop.
    if let Some(failed @ IntegrationStatus::Failed { .. }) = reported {
        return failed.clone();
    }
    crate::channels::connections::status_of(&deps.channel_board, &deps.channel_pairing, &integration.id)
        .or_else(|| reported.cloned())
        .unwrap_or(IntegrationStatus::Unknown)
}

/// Tell agents and readers, after the write committed.
pub fn publish(transport: &VizierTransport, integration: &Integration, agents: Vec<AgentId>) {
    transport.publish_integration_change(IntegrationChanged {
        integration_id: integration.id.clone(),
        family: integration.family,
        agents,
    });
}

fn not_enabled(family: IntegrationFamily) -> ServiceError {
    ServiceError::Forbidden(format!(
        "managing {} is not enabled for this agent; ask someone who manages its integrations to turn it on",
        family.as_str()
    ))
}

/// Whether `caller` may manage `agent`'s integrations, or what is missing.
fn may_manage(caller: Caller<'_>, agent: &AgentConfig) -> Result<(), String> {
    caller
        .may(agent, crate::access::AgentAction::Integrations)
        .map_err(|denied| crate::service::ServiceError::from(denied).message().to_string())
}

/// Whether `actor` may do `change` to an integration of this kind. The kind's own rules, on top
/// of who may manage the agent's integrations: the one place every path to them goes through.
fn check_kind(actor: &Actor<'_>, kind: &dyn IntegrationKind, change: KindChange) -> ServiceResult<()> {
    // Less of a capability is never refused to a person, nor to an agent giving up its own.
    if change == KindChange::Reduce && !matches!(actor, Actor::OnBehalf(_)) {
        return Ok(());
    }
    if !kind.agents_may_install() && !matches!(actor, Actor::Person(_)) {
        return Err(ServiceError::Forbidden(format!(
            "only a person can add or change {}, from the agent's Addons page",
            kind.listing().name
        )));
    }
    if change == KindChange::Reduce {
        return Ok(());
    }
    match (actor, kind.required_permission()) {
        (Actor::Person(caller) | Actor::OnBehalf(caller), Some(permission))
            if !caller.is_system && !caller.has(permission) =>
        {
            Err(ServiceError::MissingPermission(permission))
        }
        _ => Ok(()),
    }
}

/// [`check_kind`], then whether the install has the kind on. While it is off only less of it is
/// allowed. An unanswered question refuses too.
async fn check_change(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    kind: &dyn IntegrationKind,
    change: KindChange,
) -> ServiceResult<()> {
    check_kind(actor, kind, change)?;
    if change == KindChange::Reduce
        || !effective::kinds_off(&deps.storage).await.map_err(ServiceError::Storage)?.contains(kind.id())
    {
        return Ok(());
    }
    Err(ServiceError::TurnedOff {
        name: match kind.family() {
            // Global servers still work, so this must not read as no MCP at all.
            IntegrationFamily::Mcp => "Having MCP servers of its own".into(),
            _ => kind.listing().name.into(),
        },
    })
}

async fn read_policies(deps: &VizierDependencies, agent_id: &str) -> ServiceResult<AgentPolicies> {
    AgentPolicies::read(&deps.storage, agent_id).await.map_err(ServiceError::Storage)
}

/// Refuse a write that touches a setting `rule` locks.
fn refuse_locked(kind: &dyn IntegrationKind, rule: &PolicyRule, touches: impl Fn(&str) -> bool) -> ServiceResult<()> {
    let fields: Vec<String> = policy::locked_fields(kind, rule).into_iter().filter(|field| touches(field)).collect();
    match fields.is_empty() {
        true => Ok(()),
        false => Err(ServiceError::Locked { name: kind.listing().name.into_owned(), fields }),
    }
}

/// Refuse to turn off or remove what a policy requires on the agent `integration` belongs to.
async fn refuse_required(deps: &VizierDependencies, integration: &Integration) -> ServiceResult<()> {
    if integration.family != IntegrationFamily::Addon {
        return Ok(());
    }
    for agent_id in &integration.agents {
        let rule = read_policies(deps, agent_id).await?;
        if rule.availability(&PolicySubject::addon(&integration.kind)) == Availability::Required {
            let kind = deps.integration_kinds.get(&integration.kind);
            let name = kind.map_or_else(|| integration.name.clone(), |kind| kind.listing().name.into_owned());
            return Err(ServiceError::Required { name });
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KindChange {
    /// Adding it, turning it on, or changing it in any way.
    Extend,
    /// Only turning it off, or removing it.
    Reduce,
}

/// The integration, if `actor` may change it. What the actor may not even see is `NotFound`.
async fn editable(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    id: &str,
    can_view: &(dyn Fn(&AgentConfig) -> bool + Sync),
) -> ServiceResult<Integration> {
    let integration = deps
        .storage
        .get_integration(id)
        .await
        .map_err(ServiceError::Storage)?
        .ok_or(ServiceError::NotFound)?;
    match actor {
        Actor::Person(caller) | Actor::OnBehalf(caller) => {
            let agents = deps.storage.list_agents().await.unwrap_or_default().into_iter().collect();
            let access = access::integration_access(*caller, &integration, &agents, can_view);
            if !access.see {
                return Err(ServiceError::NotFound);
            }
            if !access.edit {
                return Err(ServiceError::Forbidden(if integration.is_legacy() {
                    "it is linked to several agents; only someone who manages every agent's integrations may change it".into()
                } else {
                    integration
                        .owner_agent()
                        .and_then(|owner| agents.get(owner))
                        .and_then(|agent| may_manage(*caller, agent).err())
                        .unwrap_or_else(|| "you may not change this agent's integrations".into())
                }));
            }
        }
        Actor::Agent { agent_id, granted, .. } => {
            if integration.owner_agent().is_none_or(|owner| owner != agent_id) {
                return Err(ServiceError::NotFound);
            }
            if !access::agent_may(agent_id, &integration, granted) {
                return Err(not_enabled(integration.family));
            }
        }
    }
    Ok(integration)
}

pub struct NewIntegration {
    pub kind: String,
    pub name: String,
    pub settings: Value,
    pub enabled: bool,
}

/// Create an integration on `agent_id`, the only agent it will ever belong to.
pub async fn create(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    agent_id: &str,
    agent: &AgentConfig,
    new: NewIntegration,
) -> ServiceResult<Integration> {
    let kind = usable_kind(deps, &new.kind)?;
    match actor {
        Actor::Person(caller) | Actor::OnBehalf(caller) => {
            may_manage(*caller, agent).map_err(ServiceError::Forbidden)?;
        }
        Actor::Agent { agent_id: actor_agent, granted, .. } => {
            if *actor_agent != agent_id {
                return Err(ServiceError::Forbidden("an agent may only add integrations to itself".into()));
            }
            if !granted.contains(&kind.family()) {
                return Err(not_enabled(kind.family()));
            }
        }
    }
    check_change(deps, actor, kind.as_ref(), KindChange::Extend).await?;
    references::check(actor, Target::Agent(agent), kind.as_ref(), None, &new.settings)?;
    let policies = read_policies(deps, agent_id).await?;
    if let Some(rule) = policies.addon(kind.id()) {
        let given = changed_keys(&Value::Null, &new.settings);
        refuse_locked(kind.as_ref(), rule, |field| given.iter().any(|key| key == field))?;
    }
    let draft = actor.draft(EventAction::Created);
    persist_new(deps, &actor.requester(), draft, actor.notifies(), agent_id, kind.as_ref(), new).await
}

/// Validate, save with its change record, notify and publish: what every new integration
/// goes through, whoever asked for it. Access is decided by the caller.
async fn persist_new(
    deps: &VizierDependencies,
    requester: &Requester,
    draft: EventDraft,
    notify: bool,
    agent_id: &str,
    kind: &dyn IntegrationKind,
    new: NewIntegration,
) -> ServiceResult<Integration> {
    let name = new.name.trim().to_string();
    if name.is_empty() {
        return Err(ServiceError::Invalid("a name is required".into()));
    }
    kind.validate(&name, &new.settings).map_err(ServiceError::Invalid)?;

    let now = crate::time::now();
    let mut integration = Integration {
        id: uuid::Uuid::new_v4().to_string(),
        kind: kind.id().to_string(),
        family: kind.family(),
        name,
        settings: new.settings,
        enabled: new.enabled,
        creator: Some(requester.clone()),
        agents: vec![],
        created_at: now,
        updated_at: now,
        global: false,
        secret_values: Default::default(),
    };
    let affected = deps
        .storage
        .save_integration(&integration, Some(agent_id), &[draft])
        .await
        .map_err(ServiceError::from_storage)?;
    if notify {
        deps.notifications
            .integration_event(
                &integration.id,
                &integration.name,
                integration.family,
                requester,
                EventAction::Created,
                0,
                &affected,
                crate::time::now(),
            )
            .await;
    }
    publish(&deps.transport, &integration, affected);
    integration.agents = vec![agent_id.to_string()];
    Ok(integration)
}

/// Install an addon on `agent_id` as a system action, for a one-time upgrade migration (the
/// HTTP addon in `seed_tool_addons`): no permission check, the same validation, record,
/// notification and event as `create`. The
/// actor is the agent's owner, or `system` when it has none. An agent that already has the
/// addon is `Ok(None)`, not an error, so a seed can be repeated.
pub async fn seed_default(
    deps: &VizierDependencies,
    agent_id: &str,
    owner: Option<&str>,
    kind_id: &str,
    name: &str,
) -> ServiceResult<Option<Integration>> {
    seed_with_settings(deps, agent_id, owner, kind_id, name, serde_json::json!({})).await
}

/// Like [`seed_default`], with the settings the addon needs (the shell addon's directory, for
/// an agent migrating from the old per-agent switch). An existing addon of the kind is left
/// exactly as it is, settings included.
pub async fn seed_with_settings(
    deps: &VizierDependencies,
    agent_id: &str,
    owner: Option<&str>,
    kind_id: &str,
    name: &str,
    settings: Value,
) -> ServiceResult<Option<Integration>> {
    let kind = deps
        .integration_kinds
        .get(kind_id)
        .ok_or_else(|| ServiceError::Invalid(format!("unknown kind '{kind_id}'")))?;
    let requester = Requester::User(owner.unwrap_or("system").to_string());
    let draft = EventDraft::new(requester.clone(), EventAction::Created);
    let new = NewIntegration {
        kind: kind_id.to_string(),
        name: name.to_string(),
        settings,
        enabled: true,
    };
    match persist_new(deps, &requester, draft, true, agent_id, kind.as_ref(), new).await {
        Ok(integration) => Ok(Some(integration)),
        Err(ServiceError::Conflict(IntegrationConflict::AddonInstalled { .. })) => Ok(None),
        Err(e) => Err(e),
    }
}

#[derive(Default)]
pub struct IntegrationPatch {
    pub name: Option<String>,
    pub settings: Option<Value>,
    pub enabled: Option<bool>,
}

/// Top-level setting keys whose value changed: names only, never values.
pub(crate) fn changed_keys(old: &Value, new: &Value) -> Vec<String> {
    let empty = serde_json::Map::new();
    let old = old.as_object().unwrap_or(&empty);
    let new = new.as_object().unwrap_or(&empty);
    let mut keys: Vec<String> = old
        .keys()
        .chain(new.keys())
        .filter(|key| old.get(*key) != new.get(*key))
        .cloned()
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// `settings` over what is stored, as [`IntegrationKind::merge_secrets`]. A setting an administrator
/// locked keeps the stored value, which is in force again once the policy is lifted: a form that
/// doesn't show it leaves it out, and one that changes it is refused.
async fn keep_locked(
    deps: &VizierDependencies,
    kind: &dyn IntegrationKind,
    before: &Integration,
    settings: Value,
) -> ServiceResult<Value> {
    let mut merged = kind.merge_secrets(&before.settings, settings.clone());
    if before.family != IntegrationFamily::Addon {
        return Ok(merged);
    }
    for agent_id in &before.agents {
        let policies = read_policies(deps, agent_id).await?;
        let Some(rule) = policies.addon(kind.id()) else { continue };
        let changed = changed_keys(&before.settings, &merged);
        refuse_locked(kind, rule, |field| settings.get(field).is_some() && changed.iter().any(|key| key == field))?;
        if let Some(map) = merged.as_object_mut() {
            for field in policy::locked_fields(kind, rule) {
                match before.settings.get(&field) {
                    Some(stored) => map.insert(field, stored.clone()),
                    None => map.remove(&field),
                };
            }
        }
    }
    Ok(merged)
}

/// Edit, enable or disable. Returns the integration as saved and the agents affected.
pub async fn update(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    id: &str,
    patch: IntegrationPatch,
    can_view: &(dyn Fn(&AgentConfig) -> bool + Sync),
) -> ServiceResult<(Integration, Vec<AgentId>)> {
    let mut integration = editable(deps, actor, id, can_view).await?;
    let kind = usable_kind(deps, &integration.kind)?;

    let before = integration.clone();
    if let Some(name) = patch.name {
        integration.name = name.trim().to_string();
    }
    if let Some(settings) = patch.settings {
        integration.settings = keep_locked(deps, kind.as_ref(), &before, settings).await?;
    }
    if let Some(enabled) = patch.enabled {
        integration.enabled = enabled;
    }
    let only_off = !integration.enabled
        && before.name == integration.name
        && before.settings == integration.settings;
    if before.enabled && !integration.enabled {
        refuse_required(deps, &before).await?;
    }
    let change = if only_off { KindChange::Reduce } else { KindChange::Extend };
    check_change(deps, actor, kind.as_ref(), change).await?;
    if before.settings != integration.settings {
        let owner = match integration.owner_agent() {
            Some(id) => Some(deps.storage.get_agent(id).await.map_err(ServiceError::Storage)?.ok_or(ServiceError::NotFound)?),
            None => None,
        };
        let target = owner.as_ref().map_or(Target::SeveralAgents, Target::Agent);
        references::check(actor, target, kind.as_ref(), Some(&before.settings), &integration.settings)?;
    }
    kind.validate(&integration.name, &integration.settings).map_err(ServiceError::Invalid)?;
    integration.updated_at = crate::time::now();

    let mut fields = changed_keys(&before.settings, &integration.settings);
    if before.name != integration.name {
        fields.insert(0, "name".into());
    }
    let mut events = vec![];
    let toggled = before.enabled != integration.enabled;
    if !fields.is_empty() || !toggled {
        let mut edited = actor.draft(EventAction::Edited);
        edited.fields = fields;
        events.push(edited);
    }
    if toggled {
        events.push(actor.draft(if integration.enabled {
            EventAction::Enabled
        } else {
            EventAction::Disabled
        }));
    }
    let affected = deps
        .storage
        .save_integration(&integration, None, &events)
        .await
        .map_err(ServiceError::from_storage)?;
    let at = crate::time::now();
    for (ordinal, event) in events.iter().enumerate().filter(|_| actor.notifies()) {
        deps.notifications
            .integration_event(
                &integration.id,
                &integration.name,
                integration.family,
                &actor.requester(),
                event.action,
                ordinal,
                &affected,
                at,
            )
            .await;
    }
    publish(&deps.transport, &integration, affected.clone());
    Ok((integration, affected))
}

/// Delete it, or, for a legacy row linked to several agents, unlink it from `from_agent` only.
/// Returns the agents affected.
pub async fn delete(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    id: &str,
    from_agent: Option<&str>,
    can_view: &(dyn Fn(&AgentConfig) -> bool + Sync),
) -> ServiceResult<Vec<AgentId>> {
    let integration = editable(deps, actor, id, can_view).await?;
    if let Some(agent_id) = from_agent
        && !integration.agents.iter().any(|a| a == agent_id)
    {
        return Err(ServiceError::NotFound);
    }
    // A kind this build doesn't know has no rules of its own, and can still be removed.
    if let Some(kind) = deps.integration_kinds.get(&integration.kind) {
        check_kind(actor, kind.as_ref(), KindChange::Reduce)?;
    }
    refuse_required(deps, &integration).await?;
    let (action, affected) = match from_agent {
        Some(agent_id) if integration.agents.len() > 1 => (
            EventAction::Unlinked,
            deps.storage
                .unlink(id, agent_id, &actor.draft(EventAction::Unlinked))
                .await
                .map_err(ServiceError::from_storage)?,
        ),
        _ => (
            EventAction::Deleted,
            deps.storage
                .delete_integration(id, &actor.draft(EventAction::Deleted))
                .await
                .map_err(ServiceError::from_storage)?,
        ),
    };
    if actor.notifies() {
        deps.notifications
            .integration_event(
                &integration.id,
                &integration.name,
                integration.family,
                &actor.requester(),
                action,
                0,
                &affected,
                crate::time::now(),
            )
            .await;
    }
    // Removing what is on by default means not wanting it, so the default doesn't bring it back.
    if integration.family == IntegrationFamily::Addon {
        let subject = PolicySubject::addon(&integration.kind);
        for agent_id in &affected {
            if read_policies(deps, agent_id).await?.availability(&subject) == Availability::Default {
                deps.storage
                    .set_opt_out(&subject, &integration.name, agent_id, true, &actor.draft(EventAction::Disabled))
                    .await
                    .map_err(ServiceError::Storage)?;
            }
        }
    }
    publish(&deps.transport, &integration, affected.clone());
    // Triggers of a kind this addon contributed stop with it, and are kept.
    for agent_id in &affected {
        crate::triggers::addon_removed(deps, agent_id, &integration.kind).await;
    }
    Ok(affected)
}

/// One connection of an agent as its people and the agent itself may see it.
pub struct AgentConnection {
    /// With only the settings that are the agent's own. `enabled` is what counts.
    pub integration: Integration,
    /// Required settings with no value, neither its own nor from a policy.
    pub missing: Vec<String>,
    pub policy: Option<PolicyNote>,
}

/// What `agent_id` has set up, and the addons it has, or would have had it not turned them off,
/// because an administrator decided so.
pub async fn agent_connections(deps: &VizierDependencies, agent_id: &str) -> ServiceResult<Vec<AgentConnection>> {
    let kinds = &deps.integration_kinds;
    let (connections, policies) =
        policy::connections(&deps.storage, kinds, agent_id).await.map_err(ServiceError::Storage)?;
    let mut out: Vec<AgentConnection> = connections
        .integrations
        .iter()
        .map(|integration| {
            let kind = kinds.get(&integration.kind);
            let own = (!integration.id.starts_with(policy::POLICY_ID)).then_some(integration);
            AgentConnection {
                missing: kind.as_ref().map(|k| k.missing(&connections.settings(integration))).unwrap_or_default(),
                policy: kind
                    .filter(|_| integration.family == IntegrationFamily::Addon)
                    .and_then(|kind| policy::note(kind.as_ref(), &policies, own)),
                integration: integration.clone(),
            }
        })
        .collect();
    for kind in kinds.by_family(Some(IntegrationFamily::Addon)) {
        if out.iter().any(|connection| connection.integration.kind == kind.id()) {
            continue;
        }
        let Some(note) = policy::note(kind.as_ref(), &policies, None).filter(|note| note.turned_off_here) else { continue };
        let integration = Integration { enabled: false, ..policy::given_addon(kind.as_ref(), agent_id) };
        out.push(AgentConnection { integration, missing: vec![], policy: Some(note) });
    }
    Ok(out)
}

/// Turn an addon that is on by default off for one agent, or on again. One the agent has set up
/// itself is turned off with its own switch.
pub async fn set_default_addon(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    agent_id: &str,
    agent: &AgentConfig,
    kind: &str,
    on: bool,
) -> ServiceResult<()> {
    may_change_family(actor, agent_id, agent, IntegrationFamily::Addon)?;
    let kind = usable_kind(deps, kind)?;
    let change = if on { KindChange::Extend } else { KindChange::Reduce };
    check_change(deps, actor, kind.as_ref(), change).await?;
    let name = kind.listing().name;
    let subject = PolicySubject::addon(kind.id());
    match read_policies(deps, agent_id).await?.availability(&subject) {
        Availability::Required if !on => return Err(ServiceError::Required { name: name.into_owned() }),
        Availability::Default => {}
        _ => return Err(ServiceError::Invalid(format!("{name} isn't on by default for this agent"))),
    }
    let action = if on { EventAction::Enabled } else { EventAction::Disabled };
    let changed = deps
        .storage
        .set_opt_out(&subject, &name, agent_id, !on, &actor.draft(action))
        .await
        .map_err(ServiceError::Storage)?;
    if changed {
        deps.transport.publish_integration_change(IntegrationChanged {
            integration_id: policy::policy_id(kind.id()),
            family: IntegrationFamily::Addon,
            agents: vec![agent_id.to_string()],
        });
    }
    Ok(())
}

/// Whether `actor` may change `agent_id`'s connections of `family` at all.
fn may_change_family(actor: &Actor<'_>, agent_id: &str, agent: &AgentConfig, family: IntegrationFamily) -> ServiceResult<()> {
    match actor {
        Actor::Person(caller) | Actor::OnBehalf(caller) => may_manage(*caller, agent).map_err(ServiceError::Forbidden),
        Actor::Agent { agent_id: actor_agent, .. } if *actor_agent != agent_id => {
            Err(ServiceError::Forbidden("an agent may only change itself".into()))
        }
        Actor::Agent { granted, .. } if !granted.contains(&family) => Err(not_enabled(family)),
        Actor::Agent { .. } => Ok(()),
    }
}

/// A global server as an agent and its people see it. It has no field for an address, a command
/// or a setting, on purpose: only those who set up global servers may see them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct AgentGlobalServer {
    pub id: String,
    pub name: String,
    pub description: String,
    pub connected: bool,
    /// This agent's connection; absent while it is not connected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<IntegrationStatus>,
    /// The agent has a server of its own by this name, so connecting is refused.
    pub name_taken: bool,
    /// `required`: only an administrator can disconnect it. `default`: every agent has it unless it
    /// is disconnected.
    pub availability: Availability,
}

/// The global servers `agent_id` is connected to and, with `offered`, the others that are on.
pub async fn agent_global_servers(
    deps: &VizierDependencies,
    agent_id: &str,
    offered: bool,
) -> ServiceResult<Vec<AgentGlobalServer>> {
    let (connections, policies) = policy::connections(&deps.storage, &deps.integration_kinds, agent_id)
        .await
        .map_err(ServiceError::Storage)?;
    let is_connected = |server: &GlobalServer| connections.servers.iter().any(|connected| connected.id == server.id);
    let mut servers = deps.storage.list_global_servers().await.map_err(ServiceError::Storage)?;
    servers.retain(|server| is_connected(server) || (offered && server.enabled));
    if servers.is_empty() {
        return Ok(vec![]);
    }
    let own = deps.storage.list_agent_integrations(agent_id).await.map_err(ServiceError::Storage)?;
    let statuses = agent_statuses(deps, agent_id).await;
    Ok(servers
        .into_iter()
        .map(|server| {
            let connected = is_connected(&server);
            AgentGlobalServer {
                connected,
                status: connected.then(|| match server.enabled {
                    false => IntegrationStatus::TurnedOff,
                    true => statuses.get(&server.id).cloned().unwrap_or(IntegrationStatus::Unknown),
                }),
                availability: policies.availability(&PolicySubject::server(&server.id)),
                name_taken: !connected
                    && own.iter().any(|i| i.family == IntegrationFamily::Mcp && i.name == server.name),
                id: server.id,
                name: server.name,
                description: server.description,
            }
        })
        .collect())
}

/// Connect an agent to a global server, or disconnect it. Whoever may manage its MCP servers
/// may. Disconnecting always works, also from a server that is off.
pub async fn set_connection(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    agent_id: &str,
    agent: &AgentConfig,
    server_id: &str,
    on: bool,
) -> ServiceResult<()> {
    may_change_family(actor, agent_id, agent, IntegrationFamily::Mcp)?;
    let server = deps
        .storage
        .get_global_server(server_id)
        .await
        .map_err(ServiceError::Storage)?
        .ok_or(ServiceError::NotFound)?;
    if on && !server.enabled {
        return Err(ServiceError::TurnedOff { name: format!("The global MCP server '{}'", server.name) });
    }
    let action = if on { EventAction::Connected } else { EventAction::Disconnected };
    let subject = PolicySubject::server(server_id);
    let availability = read_policies(deps, agent_id).await?.availability(&subject);
    if availability == Availability::Required {
        return if on { Ok(()) } else { Err(ServiceError::Required { name: server.name }) };
    }
    let draft = actor.draft(action);
    let by_default = availability == Availability::Default
        && deps.storage.count_own_servers_named(&server.name, Some(&[agent_id.to_string()].into())).await.map_err(ServiceError::Storage)? == 0;
    let mut changed = false;
    if availability == Availability::Default {
        changed = deps
            .storage
            .set_opt_out(&subject, &server.name, agent_id, !on, &draft)
            .await
            .map_err(ServiceError::Storage)?;
    }
    // While it is on by default, being connected needs no more than not having opted out.
    if !(on && by_default) {
        changed |= deps
            .storage
            .set_connection(server_id, agent_id, on, &draft)
            .await
            .map_err(ServiceError::from_storage)?;
    }
    if !changed {
        return Ok(());
    }
    let affected = vec![agent_id.to_string()];
    if actor.notifies() {
        deps.notifications
            .integration_event(
                &server.id,
                &server.name,
                IntegrationFamily::Mcp,
                &actor.requester(),
                action,
                0,
                &affected,
                crate::time::now(),
            )
            .await;
    }
    publish(&deps.transport, &server.as_integration(agent_id), affected);
    Ok(())
}

/// Switch self-management on or off for some families of `agent_id`. Only someone who manages
/// that agent's integrations may, and only themselves: an agent never decides what an agent may
/// manage. Nothing restarts.
pub async fn set_grants(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    agent_id: &str,
    agent: &AgentConfig,
    changes: &[(IntegrationFamily, bool)],
) -> ServiceResult<()> {
    let Actor::Person(caller) = actor else {
        return Err(ServiceError::Forbidden(
            "only a person can change what an agent may manage, from the agent's Addons page".into(),
        ));
    };
    may_manage(*caller, agent).map_err(ServiceError::Forbidden)?;
    for (family, on) in changes {
        let changed = deps
            .storage
            .set_grant(agent_id, *family, *on, caller.user_id)
            .await
            .map_err(ServiceError::Storage)?;
        if changed {
            deps.notifications
                .integration_grant(
                    agent_id,
                    *family,
                    *on,
                    &Requester::User(caller.user_id.to_string()),
                    crate::time::now(),
                )
                .await;
            deps.transport.publish_integration_change(IntegrationChanged {
                integration_id: String::new(),
                family: *family,
                agents: vec![agent_id.to_string()],
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};

    use super::*;
    use crate::{
        config::VizierConfig,
        integrations::kind::{AgentToolContext, Contribution, KindListing},
        tests_support::agent_config,
    };

    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
        (VizierDependencies::new(config).await.unwrap(), dir)
    }

    #[cfg(feature = "addon-documents")]
    #[tokio::test]
    async fn seeding_adds_the_addon_once_with_its_event_and_needs_no_permission() {
        let (deps, _dir) = deps().await;
        let mut config = agent_config("a");
        config.owner_id = Some("owner-1".into());
        deps.storage.create_agent("a", &config).await.unwrap();

        let first = seed_default(&deps, "a", Some("owner-1"), "office", "Office").await.unwrap();
        assert!(first.is_some_and(|i| i.enabled && i.kind == "office"));
        // The addon_installed conflict counts as success.
        assert!(seed_default(&deps, "a", Some("owner-1"), "office", "Office").await.unwrap().is_none());

        let listed = deps.storage.list_agent_integrations("a").await.unwrap();
        assert_eq!(listed.len(), 1);
        let events = deps.storage.list_events("a", None, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, EventAction::Created);
        assert_eq!(events[0].actor, Requester::User("owner-1".into()));
    }

    /// The next integration change, which arrives after one hop through the bus rather than
    /// synchronously with the write.
    #[cfg(feature = "addon-documents")]
    async fn next_change(
        changes: &mut tokio::sync::broadcast::Receiver<crate::schema::IntegrationChanged>,
    ) -> crate::schema::IntegrationChanged {
        tokio::time::timeout(std::time::Duration::from_secs(5), changes.recv())
            .await
            .expect("the write publishes IntegrationChanged")
            .expect("an open channel")
    }

    #[cfg(feature = "addon-documents")]
    #[tokio::test]
    async fn seeding_announces_the_change_so_running_agents_recompose() {
        let (deps, _dir) = deps().await;
        deps.storage.create_agent("c", &agent_config("c")).await.unwrap();
        let mut changes = deps.transport.subscribe_integration_changes();

        seed_default(&deps, "c", None, "office", "Office").await.unwrap();
        let change = next_change(&mut changes).await;
        assert_eq!(change.family, crate::schema::IntegrationFamily::Addon);
        assert_eq!(change.agents, vec!["c".to_string()]);
    }

    #[cfg(feature = "addon-documents")]
    #[tokio::test]
    async fn turning_the_addon_off_and_on_publishes_without_touching_the_agent() {
        let (deps, _dir) = deps().await;
        deps.storage.create_agent("e", &agent_config("e")).await.unwrap();
        // Subscribed before the seed, so its announcement is read here rather than mistaken
        // for the first toggle's: events reach subscribers after one hop through the bus.
        let mut changes = deps.transport.subscribe_integration_changes();
        let office = seed_default(&deps, "e", None, "office", "Office").await.unwrap().unwrap();
        let actor = Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] });
        let _seeded = next_change(&mut changes).await;

        for enabled in [false, true] {
            let patch = IntegrationPatch { enabled: Some(enabled), ..Default::default() };
            let (saved, affected) = update(&deps, &actor, &office.id, patch, &|_| true).await.unwrap();
            assert_eq!(saved.enabled, enabled);
            assert_eq!(affected, vec!["e".to_string()]);
            let change = next_change(&mut changes).await;
            assert_eq!(change.integration_id, office.id);
            let stored = deps.storage.list_agent_integrations("e").await.unwrap();
            assert_eq!(stored.len(), 1);
            assert_eq!(stored[0].enabled, enabled);
        }
    }

    /// A person turned the addon off: seeding again (as a restart or an update would, were
    /// either to seed) neither turns it on nor adds a second one.
    #[cfg(feature = "addon-documents")]
    #[tokio::test]
    async fn a_disabled_addon_is_not_re_enabled_or_duplicated_by_seeding() {
        let (deps, _dir) = deps().await;
        deps.storage.create_agent("d", &agent_config("d")).await.unwrap();
        let mut office = seed_default(&deps, "d", None, "office", "Office").await.unwrap().unwrap();
        office.enabled = false;
        let draft = crate::schema::EventDraft::new(Requester::User("p".into()), EventAction::Disabled);
        deps.storage.save_integration(&office, None, &[draft]).await.unwrap();

        assert!(seed_default(&deps, "d", None, "office", "Office").await.unwrap().is_none());
        let listed = deps.storage.list_agent_integrations("d").await.unwrap();
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].enabled);
    }

    #[cfg(feature = "addon-documents")]
    #[tokio::test]
    async fn an_agent_without_an_owner_is_seeded_as_system() {
        let (deps, _dir) = deps().await;
        deps.storage.create_agent("b", &agent_config("b")).await.unwrap();
        seed_default(&deps, "b", None, "office", "Office").await.unwrap();
        let events = deps.storage.list_events("b", None, None, 10).await.unwrap();
        assert_eq!(events[0].actor, Requester::User("system".into()));
    }

    #[test]
    fn changed_keys_names_only_what_differs() {
        let old = json!({"transport": "http", "uri": "a", "env": {"K": "1"}});
        let new = json!({"transport": "http", "uri": "b", "args": []});
        assert_eq!(changed_keys(&old, &new), ["args", "env", "uri"]);
        assert!(changed_keys(&old, &old).is_empty());
    }

    /// A kind people keep to themselves, with a permission of its own.
    struct KeptKind;

    impl IntegrationKind for KeptKind {
        fn id(&self) -> &'static str {
            "kept"
        }
        fn family(&self) -> IntegrationFamily {
            IntegrationFamily::Addon
        }
        fn listing(&self) -> KindListing {
            KindListing { name: "Kept".into(), description: "".into(), icon: "".into(), fields: vec![] }
        }
        fn required_permission(&self) -> Option<&'static str> {
            Some("kept:use")
        }
        fn agents_may_install(&self) -> bool {
            false
        }
        fn validate(&self, _: &str, _: &Value) -> Result<(), String> {
            Ok(())
        }
        fn contribute(&self, _: &Integration, _: &AgentToolContext) -> Contribution {
            Contribution::default()
        }
    }

    /// Agent `a`, owned by `ana`, in an install that knows the kept kind.
    async fn with_kept_kind() -> (VizierDependencies, tempfile::TempDir, AgentConfig) {
        let (mut deps, dir) = deps().await;
        deps.integration_kinds =
            Arc::new(crate::integrations::IntegrationKinds::builtin().with(vec![Arc::new(KeptKind)]));
        let mut config = agent_config("a");
        config.owner_id = Some("ana".into());
        deps.storage.create_agent("a", &config).await.unwrap();
        (deps, dir, config)
    }

    fn permissions(more: &[&str]) -> Vec<String> {
        more.iter().chain(&[crate::access::perm::INTEGRATIONS]).map(|p| p.to_string()).collect()
    }

    fn ana(permissions: &[String]) -> Caller<'_> {
        Caller { user_id: "ana", is_system: false, permissions }
    }

    fn itself() -> Actor<'static> {
        Actor::Agent { agent_id: "a", session: None, granted: vec![IntegrationFamily::Addon] }
    }

    fn a_new(kind: &str) -> NewIntegration {
        NewIntegration { kind: kind.into(), name: kind.into(), settings: json!({}), enabled: true }
    }

    fn turned(enabled: bool) -> IntegrationPatch {
        IntegrationPatch { enabled: Some(enabled), ..Default::default() }
    }

    fn refusal<T>(result: ServiceResult<T>) -> String {
        match result {
            Err(e @ (ServiceError::Forbidden(_) | ServiceError::MissingPermission(_))) => e.to_string(),
            Err(other) => panic!("refused another way: {other:?}"),
            Ok(_) => panic!("not refused"),
        }
    }

    const PERSON_ONLY: &str = "only a person can add or change Kept, from the agent's Addons page";

    /// Older apps still add them for a person, and what is stored still works.
    #[tokio::test]
    async fn the_old_app_addons_are_added_by_people_only() {
        let (deps, _dir, config) = with_kept_kind().await;
        let mine = permissions(&[]);
        for kind in ["web_browser", "computer_use"] {
            assert!(refusal(create(&deps, &itself(), "a", &config, a_new(kind)).await).starts_with("only a person"));
            create(&deps, &Actor::Person(ana(&mine)), "a", &config, a_new(kind)).await.unwrap();
        }
        let stored = deps.storage.list_agent_integrations("a").await.unwrap();
        assert_eq!(stored.len(), 2);
    }

    #[tokio::test]
    async fn a_person_needs_the_kinds_permission_to_add_enable_or_change_it() {
        let (deps, _dir, config) = with_kept_kind().await;
        let (with, without) = (permissions(&["kept:use"]), permissions(&[]));
        let (allowed, lacking) = (Actor::Person(ana(&with)), Actor::Person(ana(&without)));
        let see = |_: &AgentConfig| true;

        assert_eq!(refusal(create(&deps, &lacking, "a", &config, a_new("kept")).await), "Your role doesn't include kept:use");
        let kept = create(&deps, &allowed, "a", &config, a_new("kept")).await.unwrap();

        // Turning it off is always allowed, whoever can manage the agent's integrations.
        let renamed = IntegrationPatch { name: Some("other".into()), enabled: Some(false), ..Default::default() };
        refusal(update(&deps, &lacking, &kept.id, renamed, &see).await);
        update(&deps, &lacking, &kept.id, turned(false), &see).await.unwrap();
        refusal(update(&deps, &lacking, &kept.id, turned(true), &see).await);
        update(&deps, &allowed, &kept.id, turned(true), &see).await.unwrap();
        delete(&deps, &lacking, &kept.id, None, &see).await.unwrap();
    }

    #[tokio::test]
    async fn an_agent_never_gains_a_kind_kept_for_people_but_may_give_up_its_own() {
        let (deps, _dir, config) = with_kept_kind().await;
        let with = permissions(&["kept:use"]);
        let person = Actor::Person(ana(&with));
        let see = |_: &AgentConfig| true;

        assert_eq!(refusal(create(&deps, &itself(), "a", &config, a_new("kept")).await), PERSON_ONLY);
        let kept = create(&deps, &person, "a", &config, a_new("kept")).await.unwrap();
        let renamed = IntegrationPatch { name: Some("other".into()), ..Default::default() };
        assert_eq!(refusal(update(&deps, &itself(), &kept.id, renamed, &see).await), PERSON_ONLY);
        update(&deps, &itself(), &kept.id, turned(false), &see).await.unwrap();
        assert_eq!(refusal(update(&deps, &itself(), &kept.id, turned(true), &see).await), PERSON_ONLY);
        delete(&deps, &itself(), &kept.id, None, &see).await.unwrap();
    }

    /// Asking an agent to do it is refused even for someone who could do it by hand.
    #[tokio::test]
    async fn acting_for_a_person_never_touches_a_kind_kept_for_people() {
        let (deps, _dir, config) = with_kept_kind().await;
        let with = permissions(&["kept:use"]);
        let (person, agent) = (Actor::Person(ana(&with)), Actor::OnBehalf(ana(&with)));
        let root = Actor::OnBehalf(Caller { user_id: "root", is_system: true, permissions: &[] });
        let see = |_: &AgentConfig| true;

        for actor in [&agent, &root] {
            assert_eq!(refusal(create(&deps, actor, "a", &config, a_new("kept")).await), PERSON_ONLY);
        }
        let kept = create(&deps, &person, "a", &config, a_new("kept")).await.unwrap();
        for actor in [&agent, &root] {
            assert_eq!(refusal(update(&deps, actor, &kept.id, turned(false), &see).await), PERSON_ONLY);
            assert_eq!(refusal(delete(&deps, actor, &kept.id, None, &see).await), PERSON_ONLY);
            refusal(set_grants(&deps, actor, "a", &config, &[(IntegrationFamily::Addon, true)]).await);
        }
        assert!(deps.storage.list_grants("a").await.unwrap().is_empty());
        set_grants(&deps, &person, "a", &config, &[(IntegrationFamily::Addon, true)]).await.unwrap();
        assert_eq!(deps.storage.list_grants("a").await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn shell_needs_its_permission_whoever_asks_for_it() {
        let (deps, _dir, config) = with_kept_kind().await;
        let (with, without) = (permissions(&["agents:shell"]), permissions(&[]));
        let see = |_: &AgentConfig| true;

        for lacking in [Actor::Person(ana(&without)), Actor::OnBehalf(ana(&without))] {
            assert_eq!(refusal(create(&deps, &lacking, "a", &config, a_new("shell")).await), "Your role doesn't include agents:shell");
        }
        let shell = create(&deps, &Actor::OnBehalf(ana(&with)), "a", &config, a_new("shell")).await.unwrap();
        for lacking in [Actor::Person(ana(&without)), Actor::OnBehalf(ana(&without))] {
            update(&deps, &lacking, &shell.id, turned(false), &see).await.unwrap();
            refusal(update(&deps, &lacking, &shell.id, turned(true), &see).await);
        }
    }

    const ROOT: Actor<'static> = Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] });

    /// Agent `a` of ana's with an addon, a channel and a server of its own, all on.
    async fn with_one_of_each() -> (VizierDependencies, tempfile::TempDir, AgentConfig, Vec<Integration>) {
        let (deps, dir) = deps().await;
        let mut config = agent_config("a");
        config.owner_id = Some("ana".into());
        deps.storage.create_agent("a", &config).await.unwrap();
        let mut all = vec![];
        for (kind, settings) in one_of_each() {
            let new = NewIntegration { kind: kind.into(), name: format!("{kind}-1"), settings, enabled: true };
            all.push(create(&deps, &ROOT, "a", &config, new).await.unwrap());
        }
        (deps, dir, config, all)
    }

    fn one_of_each() -> Vec<(&'static str, Value)> {
        let mut kinds = vec![
            ("http", json!({})),
            ("mcp", json!({"transport": "http", "uri": "http://127.0.0.1:9/mcp"})),
        ];
        if cfg!(feature = "channel-telegram") {
            kinds.push(("telegram", json!({"token": "1:one"})));
        }
        kinds
    }

    fn off_by_install(result: ServiceResult<impl Sized>) {
        assert_eq!(result.err().expect("refused").code(), "turned_off");
    }

    /// While a kind is off, whoever asks may only reduce what the agent has of it.
    #[tokio::test]
    async fn install_integrations_refuse_every_way_to_gain_a_kind_that_is_off() {
        let with = permissions(&[]);
        let actors = || {
            [
                Actor::Person(ana(&with)),
                Actor::OnBehalf(ana(&with)),
                Actor::Agent {
                    agent_id: "a",
                    session: None,
                    granted: vec![IntegrationFamily::Addon, IntegrationFamily::Channel, IntegrationFamily::Mcp],
                },
                Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] }),
            ]
        };
        let see = |_: &AgentConfig| true;
        for index in 0..actors().len() {
            let (deps, _dir, config, all) = with_one_of_each().await;
            let actor = &actors()[index];
            for (kind, _) in one_of_each() {
                crate::integrations::install::set_kind_on(&deps, &ROOT, kind, false).await.unwrap();
            }
            for (had, (kind, settings)) in all.iter().zip(one_of_each()) {
                let another = match kind {
                    "telegram" => json!({"token": "2:two"}),
                    _ => settings.clone(),
                };
                let new = NewIntegration { kind: kind.into(), name: format!("{kind}-2"), settings: another, enabled: true };
                off_by_install(create(&deps, actor, "a", &config, new).await);
                let renamed = IntegrationPatch { name: Some("other".into()), ..Default::default() };
                off_by_install(update(&deps, actor, &had.id, renamed, &see).await);
                let changed = IntegrationPatch { settings: Some(settings), ..Default::default() };
                off_by_install(update(&deps, actor, &had.id, changed, &see).await);

                update(&deps, actor, &had.id, turned(false), &see).await.unwrap();
                off_by_install(update(&deps, actor, &had.id, turned(true), &see).await);
                let stored = deps.storage.get_integration(&had.id).await.unwrap().unwrap();
                assert_eq!((stored.name.as_str(), stored.enabled), (had.name.as_str(), false));
                delete(&deps, actor, &had.id, None, &see).await.unwrap();
            }
            assert!(deps.storage.list_agent_integrations("a").await.unwrap().is_empty());
        }
    }

    /// The install's switch is what is shown over the agent's own, running or not.
    #[tokio::test]
    async fn install_integrations_show_as_turned_off_whatever_the_agents_own_switch() {
        let (deps, _dir, _config, all) = with_one_of_each().await;
        let http = all.iter().find(|i| i.kind == "http").unwrap();
        let see = |_: &AgentConfig| true;
        for (install, mine, expected) in [
            (true, false, Some(IntegrationStatus::Disabled)),
            (true, true, None),
            (false, true, Some(IntegrationStatus::TurnedOff)),
            (false, false, Some(IntegrationStatus::TurnedOff)),
        ] {
            let (id, kind) = (&http.id, "http");
            crate::integrations::install::set_kind_on(&deps, &ROOT, kind, true).await.unwrap();
            update(&deps, &ROOT, id, turned(mine), &see).await.unwrap();
            crate::integrations::install::set_kind_on(&deps, &ROOT, kind, install).await.unwrap();
            let stored = deps.storage.get_integration(id).await.unwrap().unwrap();
            let shown = shown_status(&deps, &stored, &agent_statuses(&deps, "a").await);
            match expected {
                Some(expected) => assert_eq!(shown, expected, "install {install}, agent {mine}"),
                None => assert!(!matches!(shown, IntegrationStatus::TurnedOff | IntegrationStatus::Disabled), "{shown:?}"),
            }
        }
    }

    async fn a_global(deps: &VizierDependencies, name: &str) -> GlobalServer {
        let new = crate::integrations::install::NewServer {
            name: name.into(),
            description: String::new(),
            settings: json!({"transport": "http", "uri": "http://127.0.0.1:9/mcp"}),
            enabled: true,
        };
        crate::integrations::install::create_server(deps, &ROOT, new).await.unwrap()
    }

    #[tokio::test]
    async fn install_integrations_servers_are_connected_by_who_manages_the_agent() {
        let (deps, _dir, config, _) = with_one_of_each().await;
        let server = a_global(&deps, "github").await;
        let (with, none) = (permissions(&[]), vec![]);
        let stranger = Caller { user_id: "bob", is_system: false, permissions: &with };
        let agent = |id, granted| Actor::Agent { agent_id: id, session: None, granted };
        for refused in [
            Actor::Person(stranger),
            Actor::OnBehalf(stranger),
            Actor::Person(ana(&none)),
            agent("a", vec![IntegrationFamily::Addon, IntegrationFamily::Channel]),
            agent("b", vec![IntegrationFamily::Mcp]),
        ] {
            refusal(set_connection(&deps, &refused, "a", &config, &server.id, true).await);
        }
        for actor in [Actor::Person(ana(&with)), Actor::OnBehalf(ana(&with)), agent("a", vec![IntegrationFamily::Mcp])] {
            for on in [true, false] {
                set_connection(&deps, &actor, "a", &config, &server.id, on).await.unwrap();
                let now = deps.storage.get_global_server(&server.id).await.unwrap().unwrap();
                assert_eq!(now.agents.len(), usize::from(on));
            }
        }
        let events = deps.storage.list_events("a", None, None, 2).await.unwrap();
        let actions: Vec<_> = events.iter().map(|e| e.action).collect();
        assert_eq!(actions, [EventAction::Disconnected, EventAction::Connected]);
    }

    #[tokio::test]
    async fn install_integrations_servers_that_are_off_or_whose_name_is_taken_are_not_connected() {
        let (deps, _dir, config, _) = with_one_of_each().await;
        let server = a_global(&deps, "github").await;
        let turn = |enabled| crate::integrations::install::ServerPatch { enabled: Some(enabled), ..Default::default() };
        set_connection(&deps, &ROOT, "a", &config, &server.id, true).await.unwrap();
        crate::integrations::install::update_server(&deps, &ROOT, &server.id, turn(false)).await.unwrap();
        set_connection(&deps, &ROOT, "a", &config, &server.id, false).await.unwrap();
        off_by_install(set_connection(&deps, &ROOT, "a", &config, &server.id, true).await);

        // `with_one_of_each` named the agent's own server.
        let taken = a_global(&deps, "mcp-1").await;
        let refused = set_connection(&deps, &ROOT, "a", &config, &taken.id, true).await;
        assert_eq!(refused.err().unwrap().code(), "name_in_use_on_agent");
        let listed = agent_global_servers(&deps, "a", true).await.unwrap();
        let seen: Vec<_> = listed.iter().map(|s| (s.name.as_str(), s.connected, s.name_taken)).collect();
        assert_eq!(seen, [("mcp-1", false, true)], "one that is off is not offered");
        assert!(agent_global_servers(&deps, "a", false).await.unwrap().is_empty());
        assert_eq!(set_connection(&deps, &ROOT, "a", &config, "nope", true).await.err().unwrap().code(), "not_found");
    }
}
