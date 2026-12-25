//! The one place validation, actors and storage meet for secrets (`specs/027-agent-secrets`
//! data-model.md §6). Both the agent tools and the HTTP handlers call here, so an invalid name
//! or value is refused identically on both surfaces and nothing is written.

use std::collections::{HashMap, HashSet};

use anyhow::Error;

use crate::{
    dependencies::VizierDependencies,
    integrations::resolve,
    schema::{AgentSecretEvent, Integration, IntegrationChanged, IntegrationFamily, Requester},
    secrets::{reference::Scope, validate_name, validate_value},
    storage::{
        VizierStorage,
        integration::{IntegrationConflict, IntegrationStorage},
        secret::{SecretRecord, SecretStorage, SecretWrite},
    },
};

/// How a secret operation failed. Validation is separated from storage so a caller can map a
/// bad name to a `422` (HTTP) or a `refused` result (tools) and a real failure to a `500` or a
/// raised script error.
#[derive(Debug)]
pub enum SecretError {
    InvalidName(String),
    InvalidValue(String),
    NotFound,
    /// It would give a bot that refers to it a token another bot has.
    TokenInUse(IntegrationConflict),
    Storage(Error),
}

impl SecretError {
    /// A message safe to show to a person or return to a script.
    pub fn message(&self) -> String {
        match self {
            Self::InvalidName(message) | Self::InvalidValue(message) => message.clone(),
            Self::NotFound => "secret not found".to_string(),
            Self::TokenInUse(conflict) => conflict.to_string(),
            Self::Storage(err) => err.to_string(),
        }
    }
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for SecretError {}

impl From<SecretError> for crate::error::VizierError {
    fn from(err: SecretError) -> Self {
        crate::error::VizierError(err.message())
    }
}

/// Create or replace one value, recording the change. Connections that refer to it use the new
/// value from the agent's next turn; the running one is left alone.
pub async fn set(
    deps: &VizierDependencies,
    agent_id: &str,
    name: &str,
    value: &str,
    actor: &Requester,
) -> Result<SecretWrite, SecretError> {
    validate_name(name).map_err(SecretError::InvalidName)?;
    validate_value(value).map_err(SecretError::InvalidValue)?;
    let write = deps.storage.set_agent_secret(agent_id, name, value, actor).await.map_err(|e| {
        match e.downcast::<IntegrationConflict>() {
            Ok(conflict) => SecretError::TokenInUse(conflict),
            Err(e) => SecretError::Storage(e),
        }
    })?;
    changed(deps, agent_id, name).await;
    Ok(write)
}

/// Tell the agent and the channel readers, if a connection refers to `name`. The write stands even
/// if this fails or the event is lost: both also look for themselves.
async fn changed(deps: &VizierDependencies, agent_id: &str, name: &str) {
    match used_by(deps, agent_id).await {
        Ok(mut uses) => {
            let using = uses.remove(name).unwrap_or_default();
            let families: HashSet<IntegrationFamily> = using.iter().map(|integration| integration.family).collect();
            for family in families {
                deps.transport.publish_integration_change(IntegrationChanged {
                    integration_id: String::new(),
                    family,
                    agents: vec![agent_id.to_string()],
                });
            }
        }
        Err(e) => tracing::warn!(agent_id, "could not tell which connections use a secret after it changed: {e}"),
    }
}

/// The agent's connections that refer to one of its secrets, on or off, by the secret's name.
pub async fn used_by(deps: &VizierDependencies, agent_id: &str) -> anyhow::Result<HashMap<String, Vec<Integration>>> {
    let mut out: HashMap<String, Vec<Integration>> = HashMap::new();
    for integration in deps.storage.list_agent_integrations(agent_id).await? {
        let Some(kind) = deps.integration_kinds.get(&integration.kind) else { continue };
        for secret in resolve::references(kind.as_ref(), &integration.settings) {
            if secret.scope == Scope::Agent {
                out.entry(secret.name).or_default().push(integration.clone());
            }
        }
    }
    Ok(out)
}

/// The stored value. An invalid name is refused before storage, so it is never reported as a
/// misleading not-found.
pub async fn get(
    storage: &VizierStorage,
    agent_id: &str,
    name: &str,
) -> Result<String, SecretError> {
    validate_name(name).map_err(SecretError::InvalidName)?;
    storage
        .get_agent_secret(agent_id, name)
        .await
        .map_err(SecretError::Storage)?
        .ok_or(SecretError::NotFound)
}

/// Delete one value and record the change, in use or not. A missing name is `NotFound`.
pub async fn delete(
    deps: &VizierDependencies,
    agent_id: &str,
    name: &str,
    actor: &Requester,
) -> Result<(), SecretError> {
    validate_name(name).map_err(SecretError::InvalidName)?;
    let deleted = deps
        .storage
        .delete_agent_secret(agent_id, name, actor)
        .await
        .map_err(SecretError::Storage)?;
    if deleted {
        changed(deps, agent_id, name).await;
        Ok(())
    } else {
        Err(SecretError::NotFound)
    }
}

/// Metadata for every secret of one agent, sorted by name. Never a value.
pub async fn list(
    storage: &VizierStorage,
    agent_id: &str,
) -> Result<Vec<SecretRecord>, SecretError> {
    storage
        .list_agent_secrets(agent_id)
        .await
        .map_err(SecretError::Storage)
}

/// The change log, newest first. `limit` is clamped to 1–100 so a caller cannot ask for an
/// unbounded read.
pub async fn events(
    storage: &VizierStorage,
    agent_id: &str,
    limit: usize,
) -> Result<Vec<AgentSecretEvent>, SecretError> {
    let limit = limit.clamp(1, 100);
    storage
        .list_agent_secret_events(agent_id, limit)
        .await
        .map_err(SecretError::Storage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        schema::SecretAction,
        storage::{
            agent::AgentStorage,
            sqlite::SqlStorage,
        },
    };

    fn agent_actor() -> Requester {
        Requester::Agent("dp-a".into())
    }

    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        (VizierDependencies::new(config).await.unwrap(), dir)
    }

    #[tokio::test]
    async fn a_set_then_get_reads_through_immediately() {
        let (deps, _dir) = deps().await;
        let storage = &deps.storage;
        let write = set(
            &deps,
            "dp-a",
            "TOKEN",
            "agent-token-abc123",
            &agent_actor(),
        )
        .await
        .unwrap();
        assert_eq!(
            write.outcome,
            crate::storage::secret::SecretOutcome::Created
        );
        assert_eq!(
            get(storage, "dp-a", "TOKEN").await.unwrap(),
            "agent-token-abc123"
        );

        // No cache: a second set is visible to the very next get.
        set(
            &deps,
            "dp-a",
            "TOKEN",
            "rotated-token-xyz789",
            &agent_actor(),
        )
        .await
        .unwrap();
        assert_eq!(
            get(storage, "dp-a", "TOKEN").await.unwrap(),
            "rotated-token-xyz789"
        );

        // And a delete is visible just as immediately.
        delete(&deps, "dp-a", "TOKEN", &agent_actor())
            .await
            .unwrap();
        assert!(matches!(
            get(storage, "dp-a", "TOKEN").await,
            Err(SecretError::NotFound)
        ));
    }

    #[tokio::test]
    async fn invalid_input_is_refused_before_storage() {
        let (deps, _dir) = deps().await;
        let storage = &deps.storage;
        match set(
            &deps,
            "dp-a",
            "a/b",
            "agent-token-abc123",
            &agent_actor(),
        )
        .await
        {
            Err(SecretError::InvalidName(message)) => {
                assert_eq!(message, crate::secrets::NAME_RULE)
            }
            other => panic!("expected InvalidName, got {other:?}"),
        }
        match set(&deps, "dp-a", "TOKEN", "short", &agent_actor()).await {
            Err(SecretError::InvalidValue(message)) => {
                assert_eq!(message, crate::secrets::VALUE_RULE)
            }
            other => panic!("expected InvalidValue, got {other:?}"),
        }
        assert!(list(storage, "dp-a").await.unwrap().is_empty());
        assert!(
            storage
                .list_agent_secret_events("dp-a", 20)
                .await
                .unwrap()
                .is_empty()
        );

        // Get and delete validate the name too, rather than reporting a misleading not-found.
        assert!(matches!(
            get(storage, "dp-a", "a/b").await,
            Err(SecretError::InvalidName(_))
        ));
        assert!(matches!(
            delete(&deps, "dp-a", "a/b", &agent_actor()).await,
            Err(SecretError::InvalidName(_))
        ));
    }

    #[tokio::test]
    async fn a_missing_name_is_not_found() {
        let (deps, _dir) = deps().await;
        let storage = &deps.storage;
        assert!(matches!(
            get(storage, "dp-a", "MISSING").await,
            Err(SecretError::NotFound)
        ));
        assert!(matches!(
            delete(&deps, "dp-a", "MISSING", &agent_actor()).await,
            Err(SecretError::NotFound)
        ));
    }

    #[tokio::test]
    async fn list_and_events_never_carry_a_value() {
        let (deps, _dir) = deps().await;
        let storage = &deps.storage;
        set(
            &deps,
            "dp-a",
            "TOKEN",
            "agent-token-abc123",
            &agent_actor(),
        )
        .await
        .unwrap();
        let list = list(storage, "dp-a").await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].masked, "••••c123");
        let events = events(storage, "dp-a", 20).await.unwrap();
        assert_eq!(events[0].action, SecretAction::Created);
        let text = format!(
            "{} {}",
            serde_json::to_string(&list.iter().map(|s| s.masked.clone()).collect::<Vec<_>>())
                .unwrap(),
            serde_json::to_string(&events).unwrap()
        );
        assert!(!text.contains("agent-token-abc123"), "{text}");
    }

    #[tokio::test]
    async fn the_event_limit_is_clamped() {
        let (deps, _dir) = deps().await;
        let storage = &deps.storage;
        for i in 0..3 {
            set(
                &deps,
                "dp-a",
                "T",
                &format!("agent-token-{i:04}"),
                &agent_actor(),
            )
            .await
            .unwrap();
        }
        // 0 becomes 1, and 1000 becomes 100 (which is more than there are).
        assert_eq!(events(storage, "dp-a", 0).await.unwrap().len(), 1);
        assert_eq!(events(storage, "dp-a", 1000).await.unwrap().len(), 3);
    }

    #[tokio::test]
    async fn a_storage_failure_is_mapped_not_swallowed() {
        // No schema at all: the read fails at the database, not at validation.
        let storage = VizierStorage::new(SqlStorage::new(
            crate::storage::sql::SqlStore::sqlite(rusqlite::Connection::open_in_memory().unwrap()),
        ));
        assert!(matches!(
            list(&storage, "dp-a").await,
            Err(SecretError::Storage(_))
        ));
        assert!(matches!(
            get(&storage, "dp-a", "TOKEN").await,
            Err(SecretError::Storage(_))
        ));
    }

    /// A connection of `agent` with `header` as its authorization.
    async fn server(deps: &VizierDependencies, agent: &str, header: &str) {
        let mut config = crate::tests_support::agent_config(agent);
        config.owner_id = Some("ana".into());
        deps.storage.create_agent(agent, &config).await.unwrap();
        let root = crate::access::Caller { user_id: "root", is_system: true, permissions: &[] };
        let new = crate::integrations::service::NewIntegration {
            kind: "mcp".into(),
            name: "linear".into(),
            settings: serde_json::json!({
                "transport": "http", "uri": "http://127.0.0.1:9/mcp", "headers": { "Authorization": header },
            }),
            enabled: true,
        };
        let actor = crate::integrations::service::Actor::Person(root);
        crate::integrations::service::create(deps, &actor, agent, &config, new).await.unwrap();
    }

    /// Only the agent whose connection refers to the secret hears of a change to it.
    #[tokio::test]
    async fn secret_ref_changes_are_announced_to_who_uses_them() {
        let (deps, _dir) = deps().await;
        server(&deps, "dp-a", "Bearer ${secret:TOKEN}").await;
        server(&deps, "dp-b", "Bearer typed-by-hand").await;
        let mut changes = deps.transport.subscribe_integration_changes();
        for agent in ["dp-b", "dp-a"] {
            set(&deps, agent, "OTHER", "another-value-1", &agent_actor()).await.unwrap();
            set(&deps, agent, "TOKEN", "agent-token-abc123", &agent_actor()).await.unwrap();
        }
        delete(&deps, "dp-a", "TOKEN", &agent_actor()).await.unwrap();
        let mut heard = vec![];
        while let Ok(Ok(change)) = tokio::time::timeout(std::time::Duration::from_millis(300), changes.recv()).await {
            // Creating the connections announces them too, with an id.
            if change.integration_id.is_empty() {
                assert_eq!(change.family, IntegrationFamily::Mcp);
                heard.extend(change.agents);
            }
        }
        assert_eq!(heard, ["dp-a", "dp-a"]);
        assert_eq!(used_by(&deps, "dp-a").await.unwrap()["TOKEN"][0].name, "linear");
        assert!(used_by(&deps, "dp-b").await.unwrap().is_empty());
    }
}
