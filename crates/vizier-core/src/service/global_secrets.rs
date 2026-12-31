//! The install's own secrets, which global MCP servers refer to, for people whose role includes
//! them. They read like an agent's ([`super::secrets`]): no result carries a value, only its mask.
//! Writes go through [`crate::integrations::install`].

use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use super::{
    ServiceError, Services,
    integrations::{actor, agents_by_id, refusal, storage, usernames},
    secrets::{SecretDeleted, SecretEventItem, SecretItem, SecretUse, SecretWriteResponse, item, write_status},
};
use crate::{
    access::{Caller, perm},
    auth::Principal,
    integrations::install,
    secrets::reference,
    schema::{InstallAction, MCP_KIND, Requester, SecretAction},
    storage::{connection_policy::ConnectionPolicyStorage, global_secret::GlobalSecretStorage, install_integration::InstallIntegrationStorage, plugin::PluginStorage},
};

fn require(who: &Principal) -> Result<(), ServiceError> {
    let caller = Caller::from(who);
    if caller.is_system || caller.has(perm::SETTINGS_SECRETS) {
        return Ok(());
    }
    Err(ServiceError::MissingPermission {
        permission: perm::SETTINGS_SECRETS.into(),
        message: format!("Your role doesn't include {}", perm::SETTINGS_SECRETS),
    })
}

/// The global servers by the secret they refer to.
async fn uses(s: &Services) -> Result<HashMap<String, Vec<SecretUse>>, ServiceError> {
    let mut out: HashMap<String, Vec<SecretUse>> = HashMap::new();
    for server in s.deps().storage.list_global_servers().await.map_err(storage)? {
        for name in install::secrets_of(s.deps(), &server) {
            out.entry(name).or_default().push(SecretUse {
                id: server.id.clone(),
                kind: MCP_KIND.into(),
                name: server.name.clone(),
                agents: Some(server.agents.len()),
            });
        }
    }
    for policy in s.deps().storage.list_policies().await.map_err(storage)? {
        let Some(kind) = s.deps().integration_kinds.get(&policy.subject.id) else { continue };
        for name in install::secrets_of_policy(s.deps(), &policy) {
            out.entry(name).or_default().push(SecretUse {
                id: policy.subject.id.clone(),
                kind: policy.subject.id.clone(),
                name: kind.listing().name.into_owned(),
                agents: None,
            });
        }
    }
    for plugin in s.deps().storage.list_plugins().await.map_err(storage)? {
        let texts = plugin.settings.values().flat_map(|value| match value {
            Value::Object(map) => map.values().filter_map(Value::as_str).collect(),
            other => other.as_str().into_iter().collect::<Vec<_>>(),
        });
        let mut names: BTreeSet<String> = texts.flat_map(reference::find).map(|secret| secret.name).collect();
        names.extend(plugin.source.secret().map(str::to_string));
        for name in names {
            out.entry(name).or_default().push(SecretUse {
                id: plugin.id.clone(),
                kind: "plugin".into(),
                name: plugin.current.manifest.name.clone(),
                agents: None,
            });
        }
    }
    Ok(out)
}

/// Sorted by name. Paging is the adapter's.
pub async fn list(s: &Services, who: &Principal) -> Result<Vec<SecretItem>, ServiceError> {
    require(who)?;
    let records = s.deps().storage.list_global_secrets().await.map_err(storage)?;
    let mut uses = uses(s).await?;
    let (agents, users) = (agents_by_id(s).await, usernames(s).await);
    Ok(records.into_iter().map(|record| item(record, &agents, &users, &mut uses)).collect())
}

/// Create or replace one. Agents use the new value from their next turn.
pub async fn set(s: &Services, who: &Principal, name: &str, value: &str) -> Result<SecretWriteResponse, ServiceError> {
    require(who)?;
    let write = install::set_secret(s.deps(), &actor(who), name, value).await.map_err(refusal)?;
    let (agents, users) = (agents_by_id(s).await, usernames(s).await);
    Ok(SecretWriteResponse {
        status: write_status(write.outcome).to_string(),
        secret: item(write.record, &agents, &users, &mut uses(s).await?),
    })
}

pub async fn delete(s: &Services, who: &Principal, name: &str) -> Result<SecretDeleted, ServiceError> {
    require(who)?;
    install::delete_secret(s.deps(), &actor(who), name).await.map_err(|e| match refusal(e) {
        ServiceError::NotFound(_) => ServiceError::NotFound("secret not found".into()),
        other => other,
    })?;
    Ok(SecretDeleted { name: name.to_string(), deleted: true })
}

/// Who changed which, newest first. The limit is 20 unless given, and kept within 1 to 100.
pub async fn events(s: &Services, who: &Principal, limit: Option<usize>) -> Result<Vec<SecretEventItem>, ServiceError> {
    require(who)?;
    let limit = limit.unwrap_or(20).clamp(1, 100);
    let events = s.deps().storage.list_global_secret_events(limit).await.map_err(storage)?;
    let users = usernames(s).await;
    Ok(events
        .into_iter()
        .map(|event| SecretEventItem {
            id: event.seq.to_string(),
            name: event.subject_name,
            action: match event.action {
                InstallAction::Created => SecretAction::Created,
                InstallAction::Deleted => SecretAction::Deleted,
                _ => SecretAction::Replaced,
            },
            actor_name: users.get(&event.actor).cloned().unwrap_or_else(|| event.actor.clone()),
            actor: Requester::User(event.actor),
            at: event.at,
        })
        .collect())
}
