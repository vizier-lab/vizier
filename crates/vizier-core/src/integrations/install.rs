//! The one write path for what the whole install allows: kinds turned on or off for every agent,
//! the global MCP servers agents can connect to, and the global secrets those servers use.
//! [`super::service`] is its counterpart for one agent's integrations.
//!
//! Only a person whose role says so decides this. An agent never does, not even one acting for
//! such a person: a rule the administrator relies on must not be one prompt away.

use std::{collections::BTreeSet, sync::Arc};

use serde_json::Value;

use crate::{
    access::perm,
    dependencies::VizierDependencies,
    integrations::{
        kind::IntegrationKind,
        policy::{self, Problem},
        references::{self, Target},
        resolve,
        service::{Actor, ServiceError, ServiceResult, changed_keys},
    },
    schema::{
        AgentId, GlobalServer, InstallAction, InstallEventDraft, IntegrationChanged, IntegrationFamily, MCP_KIND,
        policy::{Availability, ConnectionPolicy, PolicyRule, PolicySubjectKind},
    },
    secrets::{reference::Scope, validate_name, validate_value},
    storage::{
        agent::AgentStorage,
        connection_policy::ConnectionPolicyStorage,
        global_secret::GlobalSecretStorage, install_integration::InstallIntegrationStorage,
        integration::IntegrationStorage, secret::SecretWrite,
    },
};

/// The person, if they may change what the install allows.
fn administrator<'a>(actor: &Actor<'a>) -> ServiceResult<&'a str> {
    person_with(actor, perm::SETTINGS_INTEGRATIONS)
}

fn person_with<'a>(actor: &Actor<'a>, permission: &'static str) -> ServiceResult<&'a str> {
    let Actor::Person(caller) = actor else {
        return Err(ServiceError::Forbidden(
            "only a person can change what the install allows, from Settings".into(),
        ));
    };
    if !caller.is_system && !caller.has(permission) {
        return Err(ServiceError::MissingPermission(permission));
    }
    Ok(caller.user_id)
}

/// Turn a kind on or off for every agent. No agent's setup changes, so turning it on again
/// brings back exactly what each had. Returns whether anything changed.
pub async fn set_kind_on(deps: &VizierDependencies, actor: &Actor<'_>, kind: &str, on: bool) -> ServiceResult<bool> {
    let by = administrator(actor)?;
    let kind = deps.integration_kinds.get(kind).ok_or(ServiceError::NotFound)?;
    let changed = deps
        .storage
        .set_kind_on(kind.id(), &kind.listing().name, on, by)
        .await
        .map_err(ServiceError::Storage)?;
    if !changed {
        return Ok(false);
    }
    // The write stands even if this fails: agents compare the revision before they start work.
    let affected = match deps.storage.list_integrations().await {
        Ok(all) => all.into_iter().filter(|i| i.kind == kind.id()).flat_map(|i| i.agents).collect(),
        Err(e) => {
            tracing::warn!(kind = kind.id(), "could not list who uses it after a switch: {e}");
            vec![]
        }
    };
    // Like a grant change, with an empty id: no single integration changed.
    publish(deps, "", kind.family(), affected);
    Ok(true)
}

/// Decide which agents have an addon or a global server and which of its settings are theirs to
/// choose, in place of what was decided before. Returns the agents it may change something for.
pub async fn set_policy(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    mut policy: ConnectionPolicy,
) -> ServiceResult<Vec<AgentId>> {
    let by = administrator(actor)?;
    let agents: BTreeSet<AgentId> =
        deps.storage.list_agents().await.map_err(ServiceError::Storage)?.into_iter().map(|(id, _)| id).collect();
    policy.chosen.agents.retain(|id| agents.contains(id));
    if policy.chosen.agents.is_empty() {
        policy.chosen.rule = PolicyRule::default();
    }
    let before = deps
        .storage
        .list_policies()
        .await
        .map_err(ServiceError::Storage)?
        .into_iter()
        .find(|known| known.subject == policy.subject)
        .unwrap_or_else(|| ConnectionPolicy::new(policy.subject.clone()));
    if before == policy {
        return Ok(vec![]);
    }

    let (name, family) = match policy.subject.kind {
        PolicySubjectKind::Addon => {
            let kind = addon_kind(deps, &policy.subject.id)?;
            for (was, is) in [(&before.all, &policy.all), (&before.chosen.rule, &policy.chosen.rule)] {
                references::check(actor, Target::Install, kind.as_ref(), Some(&values(was)), &values(is))?;
            }
            policy::check(kind.as_ref(), &policy).map_err(|problem| refused(kind.as_ref(), problem))?;
            (kind.listing().name.into_owned(), kind.family())
        }
        PolicySubjectKind::Server => {
            if !policy.all.settings.is_empty() || !policy.chosen.rule.settings.is_empty() {
                return Err(ServiceError::Invalid("a global server's settings are set on the server itself".into()));
            }
            (stored(deps, &policy.subject.id).await?.name, IntegrationFamily::Mcp)
        }
    };

    let availability = |p: &ConnectionPolicy| (p.all.availability, p.chosen.rule.availability, p.chosen.agents.clone());
    let action = if availability(&before) == availability(&policy) {
        InstallAction::Edited
    } else {
        match policy.all.availability.max(policy.chosen.rule.availability) {
            Availability::Required => InstallAction::Required,
            Availability::Default => InstallAction::OnByDefault,
            Availability::Available => InstallAction::MadeAvailable,
        }
    };
    let mut event = InstallEventDraft::new(by, action);
    event.fields = changed_keys(&settings(&before.all), &settings(&policy.all));
    event.fields.extend(changed_keys(&settings(&before.chosen.rule), &settings(&policy.chosen.rule)));
    event.fields.sort();
    event.fields.dedup();
    deps.storage.set_policy(&policy, &name, &event).await.map_err(ServiceError::from_storage)?;

    let affected: Vec<AgentId> = if before.all == policy.all {
        before.chosen.agents.union(&policy.chosen.agents).cloned().collect()
    } else {
        agents.into_iter().collect()
    };
    publish(deps, "", family, affected.clone());
    Ok(affected)
}

/// The kind of an addon a policy can be about.
pub fn addon_kind(deps: &VizierDependencies, id: &str) -> ServiceResult<Arc<dyn IntegrationKind>> {
    let kind = deps.integration_kinds.get(id).ok_or(ServiceError::NotFound)?;
    if kind.family() != IntegrationFamily::Addon {
        return Err(ServiceError::Invalid("only addons and global MCP servers can be required or given settings".into()));
    }
    Ok(kind)
}

fn settings(rule: &PolicyRule) -> Value {
    serde_json::to_value(&rule.settings).unwrap_or_default()
}

fn values(rule: &PolicyRule) -> Value {
    rule.settings.iter().map(|(field, held)| (field.clone(), held.value.clone())).collect::<serde_json::Map<_, _>>().into()
}

pub(crate) fn refused(kind: &dyn IntegrationKind, problem: Problem) -> ServiceError {
    match problem {
        Problem::UnknownField(field) => ServiceError::Invalid(format!("{} has no setting '{field}'", kind.listing().name)),
        Problem::NotASecretReference(field) => ServiceError::Invalid(format!(
            "{field} is a secret: save it under Global secrets and refer to it as ${{global:secret:NAME}}"
        )),
        Problem::NeedsSettings(fields) => ServiceError::NeedsSettings { name: kind.listing().name.into_owned(), fields },
        Problem::Refused(message) => ServiceError::Invalid(message),
    }
}

/// The global secrets a policy refers to.
pub fn secrets_of_policy(deps: &VizierDependencies, policy: &ConnectionPolicy) -> Vec<String> {
    let Some(kind) = deps.integration_kinds.get(&policy.subject.id) else { return vec![] };
    let mut names: Vec<String> = [&policy.all, &policy.chosen.rule]
        .into_iter()
        .flat_map(|rule| resolve::references(kind.as_ref(), &values(rule)))
        .map(|secret| secret.name)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The longest description of a global server, in characters.
const MAX_DESCRIPTION: usize = 200;

pub struct NewServer {
    pub name: String,
    pub description: String,
    /// The settings of kind [`MCP_KIND`].
    pub settings: Value,
    pub enabled: bool,
}

/// What to change; what is `None` stays as it is.
#[derive(Default)]
pub struct ServerPatch {
    pub name: Option<String>,
    pub description: Option<String>,
    /// Whole settings. A secret left out or sent back masked is kept, as for any integration.
    pub settings: Option<Value>,
    pub enabled: Option<bool>,
}

fn mcp_kind(deps: &VizierDependencies) -> ServiceResult<Arc<dyn IntegrationKind>> {
    deps.integration_kinds.get(MCP_KIND).ok_or(ServiceError::NotFound)
}

fn check_server(kind: &dyn IntegrationKind, server: &GlobalServer) -> ServiceResult<()> {
    if server.description.chars().count() > MAX_DESCRIPTION {
        return Err(ServiceError::Invalid(format!("the description may be at most {MAX_DESCRIPTION} characters")));
    }
    kind.validate(&server.name, &server.settings).map_err(ServiceError::Invalid)
}

/// Add a global server. No agent uses it until somebody connects one.
pub async fn create_server(deps: &VizierDependencies, actor: &Actor<'_>, new: NewServer) -> ServiceResult<GlobalServer> {
    let by = administrator(actor)?;
    let now = crate::time::now();
    let server = GlobalServer {
        id: uuid::Uuid::new_v4().to_string(),
        name: new.name.trim().to_string(),
        description: new.description.trim().to_string(),
        settings: new.settings,
        enabled: new.enabled,
        agents: vec![],
        created_by: by.to_string(),
        created_at: now,
        updated_at: now,
    };
    let kind = mcp_kind(deps)?;
    references::check(actor, Target::Install, kind.as_ref(), None, &server.settings)?;
    check_server(kind.as_ref(), &server)?;
    deps.storage
        .save_global_server(&server, &[InstallEventDraft::new(by, InstallAction::Created)])
        .await
        .map_err(ServiceError::from_storage)?;
    Ok(server)
}

/// Change a global server for every agent connected to it, or turn it on or off.
pub async fn update_server(
    deps: &VizierDependencies,
    actor: &Actor<'_>,
    id: &str,
    patch: ServerPatch,
) -> ServiceResult<GlobalServer> {
    let by = administrator(actor)?;
    let kind = mcp_kind(deps)?;
    let before = stored(deps, id).await?;
    let mut server = before.clone();
    if let Some(name) = patch.name {
        server.name = name.trim().to_string();
    }
    if let Some(description) = patch.description {
        server.description = description.trim().to_string();
    }
    if let Some(settings) = patch.settings {
        server.settings = kind.merge_secrets(&server.settings, settings);
    }
    server.enabled = patch.enabled.unwrap_or(server.enabled);

    let mut fields = vec![];
    if server.name != before.name {
        fields.push("name".to_string());
    }
    if server.description != before.description {
        fields.push("description".to_string());
    }
    fields.extend(changed_keys(&before.settings, &server.settings));
    let mut events = vec![];
    if !fields.is_empty() {
        references::check(actor, Target::Install, kind.as_ref(), Some(&before.settings), &server.settings)?;
        check_server(kind.as_ref(), &server)?;
        let mut edited = InstallEventDraft::new(by, InstallAction::Edited);
        edited.fields = fields;
        events.push(edited);
    }
    if server.enabled != before.enabled {
        let action = if server.enabled { InstallAction::TurnedOn } else { InstallAction::TurnedOff };
        events.push(InstallEventDraft::new(by, action));
    }
    if events.is_empty() {
        return Ok(before);
    }
    server.updated_at = crate::time::now();
    let affected = deps.storage.save_global_server(&server, &events).await.map_err(ServiceError::from_storage)?;
    publish(deps, &server.id, IntegrationFamily::Mcp, affected);
    Ok(server)
}

/// Delete a global server and every agent's connection to it. Returns those agents.
pub async fn delete_server(deps: &VizierDependencies, actor: &Actor<'_>, id: &str) -> ServiceResult<Vec<AgentId>> {
    let by = administrator(actor)?;
    let server = stored(deps, id).await?;
    let affected = deps.storage.delete_global_server(id, by).await.map_err(ServiceError::from_storage)?;
    publish(deps, &server.id, IntegrationFamily::Mcp, affected.clone());
    Ok(affected)
}

/// Create or replace a global secret. The servers that refer to it use the new value from their
/// agents' next turn.
pub async fn set_secret(deps: &VizierDependencies, actor: &Actor<'_>, name: &str, value: &str) -> ServiceResult<SecretWrite> {
    let by = person_with(actor, perm::SETTINGS_SECRETS)?;
    validate_name(name).map_err(ServiceError::Invalid)?;
    validate_value(value).map_err(ServiceError::Invalid)?;
    let write = deps.storage.set_global_secret(name, value, by).await.map_err(ServiceError::Storage)?;
    secret_changed(deps, name).await;
    Ok(write)
}

/// Delete a global secret, in use or not. A server that refers to it stops working until there
/// is one by that name again.
pub async fn delete_secret(deps: &VizierDependencies, actor: &Actor<'_>, name: &str) -> ServiceResult<()> {
    let by = person_with(actor, perm::SETTINGS_SECRETS)?;
    if !deps.storage.delete_global_secret(name, by).await.map_err(ServiceError::Storage)? {
        return Err(ServiceError::NotFound);
    }
    secret_changed(deps, name).await;
    Ok(())
}

/// The names of the global secrets `server` refers to.
pub fn secrets_of(deps: &VizierDependencies, server: &GlobalServer) -> Vec<String> {
    let kind = deps.integration_kinds.get(MCP_KIND);
    let references = kind.map(|kind| resolve::references(kind.as_ref(), &server.settings)).unwrap_or_default();
    references.into_iter().filter(|secret| secret.scope == Scope::Global).map(|secret| secret.name).collect()
}

/// Tell the agents connected to servers that refer to it. The write stands even if this fails:
/// agents compare the revision, which it moved, before they start work.
async fn secret_changed(deps: &VizierDependencies, name: &str) {
    match deps.storage.list_global_servers().await {
        Ok(servers) => {
            let using = servers.into_iter().filter(|server| secrets_of(deps, server).iter().any(|used| used == name));
            let agents: Vec<AgentId> = using.flat_map(|server| server.agents).collect();
            if !agents.is_empty() {
                publish(deps, "", IntegrationFamily::Mcp, agents);
            }
        }
        Err(e) => tracing::warn!("could not list who uses a global secret after it changed: {e}"),
    }
    let policies = match deps.storage.list_policies().await {
        Ok(policies) => policies,
        Err(e) => return tracing::warn!("could not list which policies use a global secret after it changed: {e}"),
    };
    if policies.iter().any(|policy| secrets_of_policy(deps, policy).iter().any(|used| used == name))
        && let Ok(agents) = deps.storage.list_agents().await
    {
        publish(deps, "", IntegrationFamily::Addon, agents.into_iter().map(|(id, _)| id).collect());
    }
}

async fn stored(deps: &VizierDependencies, id: &str) -> ServiceResult<GlobalServer> {
    deps.storage.get_global_server(id).await.map_err(ServiceError::Storage)?.ok_or(ServiceError::NotFound)
}

fn publish(deps: &VizierDependencies, id: &str, family: IntegrationFamily, mut agents: Vec<AgentId>) {
    agents.sort();
    agents.dedup();
    deps.transport.publish_integration_change(IntegrationChanged { integration_id: id.to_string(), family, agents });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::{
        access::Caller,
        config::VizierConfig,
        integrations::service::{NewIntegration, create},
        tests_support::agent_config,
    };

    const ROOT: Actor<'static> = Actor::Person(Caller { user_id: "root", is_system: true, permissions: &[] });

    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig { workspace: dir.path().to_string_lossy().to_string(), ..Default::default() };
        (VizierDependencies::new(config).await.unwrap(), dir)
    }

    async fn off(deps: &VizierDependencies) -> Vec<String> {
        deps.storage.list_kinds_off().await.unwrap().into_iter().map(|k| k.kind).collect()
    }

    #[tokio::test]
    async fn install_integrations_are_switched_only_by_a_person_with_the_permission() {
        let (deps, _dir) = deps().await;
        let every_other: Vec<String> = crate::storage::user::AVAILABLE_PERMISSIONS
            .iter()
            .filter(|p| **p != perm::SETTINGS_INTEGRATIONS)
            .map(|p| p.to_string())
            .collect();
        let just_this = vec![perm::SETTINGS_INTEGRATIONS.to_string()];

        let without = Actor::Person(Caller { user_id: "u", is_system: false, permissions: &every_other });
        assert!(matches!(
            set_kind_on(&deps, &without, "http", false).await,
            Err(ServiceError::MissingPermission(perm::SETTINGS_INTEGRATIONS))
        ));
        let behalf = Actor::OnBehalf(Caller { user_id: "root", is_system: true, permissions: &just_this });
        assert!(matches!(set_kind_on(&deps, &behalf, "http", false).await, Err(ServiceError::Forbidden(_))));
        let agent = Actor::Agent { agent_id: "a", session: None, granted: vec![IntegrationFamily::Addon] };
        assert!(matches!(set_kind_on(&deps, &agent, "http", false).await, Err(ServiceError::Forbidden(_))));
        assert!(off(&deps).await.is_empty());

        let with = Actor::Person(Caller { user_id: "u", is_system: false, permissions: &just_this });
        assert!(set_kind_on(&deps, &with, "http", false).await.unwrap());
        assert_eq!(off(&deps).await, ["http"]);
        assert!(matches!(set_kind_on(&deps, &with, "nope", false).await, Err(ServiceError::NotFound)));
    }

    fn github() -> NewServer {
        NewServer {
            name: " github ".into(),
            description: "  Issues and code ".into(),
            settings: json!({"transport": "http", "uri": "http://a/mcp", "headers": {"Authorization": "Bearer secret-a91c"}}),
            enabled: true,
        }
    }

    #[tokio::test]
    async fn install_integrations_servers_are_set_up_only_by_a_person_with_the_permission() {
        let (deps, _dir) = deps().await;
        let server = create_server(&deps, &ROOT, github()).await.unwrap();
        let none = Actor::Person(Caller { user_id: "u", is_system: false, permissions: &[] });
        let behalf = Actor::OnBehalf(Caller { user_id: "root", is_system: true, permissions: &[] });
        let agent = Actor::Agent { agent_id: "a", session: None, granted: vec![IntegrationFamily::Mcp] };
        for actor in [none, behalf, agent] {
            let off = ServerPatch { enabled: Some(false), ..Default::default() };
            for refused in [
                create_server(&deps, &actor, github()).await.err(),
                update_server(&deps, &actor, &server.id, off).await.err(),
                delete_server(&deps, &actor, &server.id).await.err(),
            ] {
                assert_eq!(refused.expect("refused").code(), "forbidden");
            }
        }
        assert_eq!(deps.storage.list_install_events(None, 10).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn install_integrations_server_edits_keep_masked_secrets_and_record_names_only() {
        let (deps, _dir) = deps().await;
        let server = create_server(&deps, &ROOT, github()).await.unwrap();
        assert_eq!((server.name.as_str(), server.description.as_str()), ("github", "Issues and code"));

        let moved = json!({"transport": "http", "uri": "http://b/mcp", "headers": {"Authorization": "••••a91c"}});
        let patch = ServerPatch { settings: Some(moved), enabled: Some(false), ..Default::default() };
        let saved = update_server(&deps, &ROOT, &server.id, patch).await.unwrap();
        assert_eq!(saved.settings["uri"], "http://b/mcp");
        assert_eq!(saved.settings["headers"]["Authorization"], "Bearer secret-a91c");
        assert!(!saved.enabled);

        let same = ServerPatch { name: Some("github".into()), enabled: Some(false), ..Default::default() };
        update_server(&deps, &ROOT, &server.id, same).await.unwrap();
        let events = deps.storage.list_install_events(None, 10).await.unwrap();
        let seen: Vec<_> = events.iter().map(|e| (e.action, e.fields.join(","))).collect();
        assert_eq!(
            seen,
            [
                (InstallAction::TurnedOff, String::new()),
                (InstallAction::Edited, "uri".into()),
                (InstallAction::Created, String::new()),
            ]
        );
    }

    #[tokio::test]
    async fn install_integrations_refuse_a_server_that_is_not_one() {
        let (deps, _dir) = deps().await;
        for new in [
            NewServer { name: "Bad Name".into(), ..github() },
            NewServer { settings: json!({"transport": "http"}), ..github() },
            NewServer { description: "x".repeat(MAX_DESCRIPTION + 1), ..github() },
        ] {
            assert!(matches!(create_server(&deps, &ROOT, new).await, Err(ServiceError::Invalid(_))));
        }
        create_server(&deps, &ROOT, NewServer { description: "é".repeat(MAX_DESCRIPTION), ..github() }).await.unwrap();
        assert_eq!(create_server(&deps, &ROOT, github()).await.err().unwrap().code(), "name_in_use");
        assert_eq!(delete_server(&deps, &ROOT, "nope").await.err().unwrap().code(), "not_found");
    }

    #[tokio::test]
    async fn install_integrations_changes_name_every_agent_that_has_the_kind() {
        let (deps, _dir) = deps().await;
        for id in ["a", "b", "c"] {
            deps.storage.create_agent(id, &agent_config(id)).await.unwrap();
        }
        for (id, kind) in [("b", "http"), ("a", "http"), ("c", "brave_search")] {
            let new = NewIntegration { kind: kind.into(), name: kind.into(), settings: json!({}), enabled: true };
            create(&deps, &ROOT, id, &agent_config(id), new).await.unwrap();
        }
        let mut changes = deps.transport.subscribe_integration_changes();

        // What creating them published may still be arriving; the switch's own has no id.
        assert!(set_kind_on(&deps, &ROOT, "http", false).await.unwrap());
        let change = loop {
            let change = tokio::time::timeout(Duration::from_secs(5), changes.recv()).await.unwrap().unwrap();
            if change.integration_id.is_empty() {
                break change;
            }
        };
        assert_eq!((change.family, change.agents), (IntegrationFamily::Addon, vec!["a".into(), "b".into()]));
        assert!(!set_kind_on(&deps, &ROOT, "http", false).await.unwrap(), "already off");
    }
}
