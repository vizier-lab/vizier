//! From the settings a connection is stored with to the ones it is used with: each reference to
//! a secret in a secret field becomes the secret's value.
//!
//! Only the two places that decide what may be used call this ([`super::effective`] and
//! [`crate::channels::connections`]). Everything read for showing, editing or exporting keeps
//! the reference, so a value can't be saved back or shown by accident.

use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result};

use crate::{
    agents::mcp::NOT_SET_UP,
    integrations::{
        IntegrationKinds,
        kind::{IntegrationKind, secret_strings, secret_strings_mut},
        policy::Held,
    },
    schema::Integration,
    secrets::{
        SecretRedactor,
        reference::{self, Scope, SecretRef},
    },
    storage::{VizierStorage, global_secret::GlobalSecretStorage, secret::SecretStorage},
};

#[derive(Debug, Default)]
pub struct Resolved {
    pub usable: Vec<Integration>,
    /// Why the others can't be used, by id. Fit to show to whoever sees the integration.
    pub unusable: HashMap<String, String>,
}

/// The secrets the secret fields of `settings` refer to, each once.
pub fn references(kind: &dyn IntegrationKind, settings: &serde_json::Value) -> BTreeSet<SecretRef> {
    secret_strings(kind, settings).iter().flat_map(|(_, text)| reference::find(text)).collect()
}

/// Whether any of `integrations` refers to a secret of its agent.
pub fn uses_agent_secrets<'a>(
    kinds: &IntegrationKinds,
    integrations: impl IntoIterator<Item = &'a Integration>,
) -> bool {
    integrations.into_iter().any(|integration| {
        kinds
            .get(&integration.kind)
            .is_some_and(|kind| references(kind.as_ref(), &integration.settings).iter().any(|r| r.scope == Scope::Agent))
    })
}

/// Fill in the secrets `integrations` refer to. A secret that doesn't exist or doesn't fit makes
/// only that integration unusable. Failing to read one is an error: nothing can be said then, and
/// what runs should stay as it is.
pub async fn resolve(
    storage: &VizierStorage,
    kinds: &IntegrationKinds,
    integrations: Vec<Integration>,
) -> Result<Resolved> {
    let mut out = Resolved::default();
    for mut integration in integrations {
        // A kind this build doesn't know is ignored by whoever uses the result.
        let Some(kind) = kinds.get(&integration.kind) else {
            out.usable.push(integration);
            continue;
        };
        let wanted = references(kind.as_ref(), &integration.settings);
        if wanted.is_empty() {
            out.usable.push(integration);
            continue;
        }
        let mut values = HashMap::new();
        for secret in &wanted {
            if let Some(value) = look_up(storage, &integration, secret).await? {
                values.insert(secret.clone(), value);
            }
        }
        match fill(kind.as_ref(), &mut integration, &wanted, &values) {
            Ok(()) => {
                integration.secret_values = values.into_values().collect::<Vec<_>>().into();
                out.usable.push(integration);
            }
            Err(reason) => {
                tracing::warn!(integration = %integration.id, name = %integration.name, "not used: {reason}");
                // Somebody else set a global server up, and its secrets are none of the agent's business.
                let shown = if integration.global { NOT_SET_UP.to_string() } else { reason };
                out.unusable.insert(integration.id, shown);
            }
        }
    }
    Ok(out)
}

/// Put what a policy holds into the settings, its global secrets filled in. `false` when it can't be
/// used: a secret is gone or doesn't fit. The agent's people are told only that it isn't set up,
/// since the policy isn't theirs to mend.
pub async fn fill_held(
    storage: &VizierStorage,
    kinds: &IntegrationKinds,
    integration: &mut Integration,
    held: &Held,
) -> Result<bool> {
    let Some(kind) = kinds.get(&integration.kind) else { return Ok(true) };
    let mut given = serde_json::Value::Object(held.values.clone());
    let wanted = references(kind.as_ref(), &given);
    let mut values = HashMap::new();
    for secret in &wanted {
        let value = storage
            .get_global_secret(&secret.name)
            .await
            .with_context(|| format!("cannot read the global secret {}", secret.name))?;
        // Only a global one may stand in a policy, whatever is stored.
        let Some(value) = value.filter(|_| secret.scope == Scope::Global) else {
            tracing::warn!(integration = %integration.id, secret = %secret.name, "not used: a policy refers to a secret that doesn't exist");
            return Ok(false);
        };
        values.insert(secret.clone(), value);
    }
    for (field, text) in secret_strings_mut(kind.as_ref(), &mut given) {
        let filled = reference::fill(text, |secret| {
            let value = values.get(secret).cloned().unwrap_or_default();
            kind.check_secret_value(&value).map(|()| value)
        });
        match filled {
            Ok(filled) => *text = filled,
            Err(problem) => {
                tracing::warn!(integration = %integration.id, field, "not used: a policy's secret doesn't fit: {problem}");
                return Ok(false);
            }
        }
    }
    if let (Some(settings), serde_json::Value::Object(given)) = (integration.settings.as_object_mut(), given) {
        settings.extend(given);
    }
    if kind.validate(&integration.name, &integration.settings).is_err() {
        tracing::warn!(integration = %integration.id, kind = kind.id(), "not used: the kind refuses the settings a policy gives it");
        return Ok(false);
    }
    integration.secret_values = integration.secret_values.iter().cloned().chain(values.into_values()).collect::<Vec<_>>().into();
    Ok(true)
}

/// The value `secret` names for this integration, or `None` if there is none it may use.
async fn look_up(storage: &VizierStorage, integration: &Integration, secret: &SecretRef) -> Result<Option<String>> {
    match (secret.scope, integration.owner_agent()) {
        (Scope::Agent, Some(agent_id)) if !integration.global => storage
            .get_agent_secret(agent_id, &secret.name)
            .await
            .with_context(|| format!("cannot read the secret {}", secret.name)),
        (Scope::Global, _) if integration.global => storage
            .get_global_secret(&secret.name)
            .await
            .with_context(|| format!("cannot read the global secret {}", secret.name)),
        _ => Ok(None),
    }
}

/// `names` as a person reads them: `A`, `A and B`, `A, B and C`.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => only.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Put `values` into the settings, or say why they can't be used. The reason names secrets and
/// fields, never a value.
fn fill(
    kind: &dyn IntegrationKind,
    integration: &mut Integration,
    wanted: &BTreeSet<SecretRef>,
    values: &HashMap<SecretRef, String>,
) -> Result<(), String> {
    let missing: Vec<&str> = wanted.iter().filter(|s| !values.contains_key(s)).map(|s| s.name.as_str()).collect();
    if !missing.is_empty() {
        let (noun, verb) = if missing.len() == 1 { ("secret", "doesn't") } else { ("secrets", "don't") };
        return Err(format!("The {noun} {} {verb} exist.", listed(&missing)));
    }

    let was_complete = kind.missing(&integration.settings).is_empty();
    for (field, text) in secret_strings_mut(kind, &mut integration.settings) {
        *text = reference::fill(text, |secret| {
            let value = values.get(secret).cloned().unwrap_or_default();
            kind.check_secret_value(&value)
                .map_err(|problem| format!("The secret {} can't be used in {field}: {problem}.", secret.name))?;
            Ok::<_, String>(value)
        })?;
    }

    let names: Vec<&str> = wanted.iter().map(|s| s.name.as_str()).collect();
    let unfit = |problem: String| {
        let redactor = SecretRedactor::with_values(values.values().cloned());
        format!("It can't be used with {}: {}.", listed(&names), redactor.text(&problem))
    };
    kind.validate(&integration.name, &integration.settings).map_err(unfit)?;
    let empty = kind.missing(&integration.settings);
    if was_complete && !empty.is_empty() {
        return Err(unfit(format!("{} is empty", empty.join(", "))));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::{
        encryption::storage_tests::{file_backed, vizier_storage},
        integrations::kind::FieldType,
        schema::{IntegrationFamily, MCP_KIND, Requester},
    };

    const TOKEN: &str = "lin_api_0123456789";

    fn connection(kind: &str, family: IntegrationFamily, settings: Value) -> Integration {
        Integration {
            id: format!("{kind}-1"),
            kind: kind.into(),
            family,
            name: kind.into(),
            settings,
            enabled: true,
            creator: None,
            agents: vec!["a".into()],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
            global: false,
            secret_values: Default::default(),
        }
    }

    fn server(headers: Value) -> Integration {
        connection(
            MCP_KIND,
            IntegrationFamily::Mcp,
            json!({"transport": "http", "uri": "http://x/mcp", "headers": headers}),
        )
    }

    async fn storage(agent: &[(&str, &str)], global: &[(&str, &str)]) -> (VizierStorage, tempfile::TempDir) {
        let harness = file_backed();
        let storage = vizier_storage(&harness);
        for (name, value) in agent {
            storage.set_agent_secret("a", name, value, &Requester::User("ann".into())).await.unwrap();
        }
        for (name, value) in global {
            storage.set_global_secret(name, value, "root").await.unwrap();
        }
        (storage, harness.dir)
    }

    async fn one(storage: &VizierStorage, integration: Integration) -> Result<Integration, String> {
        let mut out = resolve(storage, &IntegrationKinds::builtin(), vec![integration]).await.unwrap();
        match out.usable.pop() {
            Some(usable) => Ok(usable),
            None => Err(out.unusable.into_values().next().unwrap()),
        }
    }

    /// A value each registered kind accepts beside its secret, so none can be forgotten here.
    fn settings_beside_secret(kind: &str) -> Value {
        match kind {
            "mcp" => json!({"transport": "http", "uri": "http://x/mcp"}),
            "searxng" => json!({"base_url": "http://x", "url": "http://x", "username": "u"}),
            "shell" => json!({"environment": "local", "path": "."}),
            _ => json!({}),
        }
    }

    /// Whatever a kind builds its tools or reader from has no reference left in it.
    #[tokio::test]
    async fn secret_refs_are_filled_in_for_every_kind_with_a_secret() {
        let (storage, _dir) = storage(&[("TOKEN", TOKEN)], &[]).await;
        let kinds = IntegrationKinds::builtin();
        let mut seen = 0;
        for kind in kinds.all() {
            for field in kind.listing().fields {
                let mut settings = settings_beside_secret(kind.id());
                settings[field.key.as_ref()] = match (field.field_type, kind.id()) {
                    (FieldType::Secret, "shell") => json!("A=1\nTOKEN=${secret:TOKEN}"),
                    (FieldType::Secret, _) => json!("${secret:TOKEN}"),
                    (FieldType::SecretMap, _) => json!({"K": "x ${secret:TOKEN} ${secret:TOKEN}"}),
                    _ => continue,
                };
                seen += 1;
                let used = one(&storage, connection(kind.id(), kind.family(), settings)).await;
                let used = used.unwrap_or_else(|e| panic!("{} {}: {e}", kind.id(), field.key));
                let text = used.settings.to_string();
                assert!(text.contains(TOKEN) && !text.contains("${"), "{} {}: {text}", kind.id(), field.key);
                assert_eq!(*used.secret_values, [TOKEN.to_string()]);
                assert!(!format!("{used:?}").contains(&format!("secret_values: [\"{TOKEN}")));
            }
        }
        assert!(seen >= 4, "{seen}");
    }

    #[tokio::test]
    async fn secret_refs_that_cannot_be_used_say_why_without_a_value() {
        let (storage, _dir) = storage(&[("TOKEN", TOKEN), ("LINES", "one\ntwo"), ("REF", "${secret:TOKEN}")], &[]).await;
        let of = |value: &str| server(json!({"Authorization": value}));

        assert_eq!(one(&storage, of("${secret:NONE}")).await.unwrap_err(), "The secret NONE doesn't exist.");
        assert_eq!(
            one(&storage, of("${secret:NONE} ${secret:TOKEN} ${secret:ALSO}")).await.unwrap_err(),
            "The secrets ALSO and NONE don't exist."
        );
        let shell = connection(
            "shell",
            IntegrationFamily::Addon,
            json!({"environment": "local", "path": ".", "env": "A=${secret:LINES}"}),
        );
        let reason = one(&storage, shell).await.unwrap_err();
        assert!(reason.contains("LINES") && reason.contains("Environment") && !reason.contains("two"), "{reason}");

        // A value that looks like a reference is a value.
        let used = one(&storage, of("${secret:REF}")).await.unwrap();
        assert_eq!(used.settings["headers"]["Authorization"], "${secret:TOKEN}");
        // And a connection without one is passed on as it is.
        let used = one(&storage, of("Bearer ${HOME}")).await.unwrap();
        assert_eq!(used.settings["headers"]["Authorization"], "Bearer ${HOME}");
        assert!(used.secret_values.is_empty());
    }

    #[tokio::test]
    async fn global_secret_refs_are_only_for_global_servers() {
        let (storage, _dir) = storage(&[("MINE", TOKEN)], &[("SHARED", "glob_0123456789")]).await;
        let as_global = |value: &str| Integration { global: true, ..server(json!({"Authorization": value})) };

        let used = one(&storage, as_global("Bearer ${global:secret:SHARED}")).await.unwrap();
        assert_eq!(used.settings["headers"]["Authorization"], "Bearer glob_0123456789");
        // Whoever uses the agent isn't told what the administrator's secrets are called.
        assert_eq!(one(&storage, as_global("${global:secret:GONE}")).await.unwrap_err(), NOT_SET_UP);
        assert_eq!(one(&storage, as_global("${secret:MINE}")).await.unwrap_err(), NOT_SET_UP);
        // Stored some other way: still not filled in.
        assert!(one(&storage, server(json!({"Authorization": "${global:secret:SHARED}"}))).await.is_err());
    }

    /// One agent's reference never finds another's secret, and several agents have none.
    #[tokio::test]
    async fn secret_refs_name_the_owners_secret_only() {
        let (storage, _dir) = storage(&[("TOKEN", TOKEN)], &[]).await;
        for agents in [vec!["b".to_string()], vec!["a".to_string(), "b".to_string()]] {
            let other = Integration { agents, ..server(json!({"Authorization": "${secret:TOKEN}"})) };
            assert!(one(&storage, other).await.is_err());
        }
    }

    #[tokio::test]
    async fn secret_refs_that_cannot_be_read_are_an_error_not_a_missing_secret() {
        let harness = file_backed();
        let storage = vizier_storage(&harness);
        storage.set_agent_secret("a", "TOKEN", TOKEN, &Requester::User("ann".into())).await.unwrap();
        harness.storage.conn.lock().unwrap().execute("UPDATE agent_secret SET value = 'broken'", []).unwrap();
        let of = vec![server(json!({"Authorization": "${secret:TOKEN}"}))];
        assert!(resolve(&storage, &IntegrationKinds::builtin(), of).await.is_err());
    }
}
