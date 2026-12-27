//! What a write may do with references to secrets in a connection's settings.
//!
//! Whoever changes where a connection sends its secrets can read them, by pointing it at an
//! address of their own. So while a connection refers to a secret, changing any of its settings
//! takes the right to manage that secret. Every setting counts, not a list of the ones that hold
//! an address: a kind added later would have to remember to name its own.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::{
    access::{AgentAction, Denied, perm},
    integrations::{
        kind::{IntegrationKind, secret_strings},
        service::{Actor, ServiceError, ServiceResult},
    },
    schema::AgentConfig,
    secrets::reference::{self, Scope},
};

/// Whose connection is written.
#[derive(Clone, Copy)]
pub enum Target<'a> {
    Agent(&'a AgentConfig),
    /// A legacy one linked to several agents: whose secret would a reference name?
    SeveralAgents,
    /// A global MCP server.
    Install,
}

/// May `actor` store `after` in place of `before` (`None` for a new connection)? Whether it may
/// change the connection at all is decided before this.
pub fn check(
    actor: &Actor<'_>,
    target: Target<'_>,
    kind: &dyn IntegrationKind,
    before: Option<&Value>,
    after: &Value,
) -> ServiceResult<()> {
    if before == Some(after) {
        return Ok(());
    }
    let nothing = Value::Null;
    let was = Split::new(kind, before.unwrap_or(&nothing));
    let is = Split::new(kind, after);

    if is.others != was.others && refers(&Value::Object(is.others.clone())) {
        return Err(ServiceError::Invalid(format!(
            "a secret can only be used in {}",
            match is.secret_labels.as_slice() {
                [] => "a field that holds a secret, and this has none".to_string(),
                labels => labels.join(" or "),
            }
        )));
    }
    let changed: Vec<(&String, &str)> = is
        .secrets
        .iter()
        .filter(|(field, text)| was.secrets.get(*field) != Some(text))
        .map(|(field, text)| (field, text.as_str()))
        .collect();
    for (field, text) in &changed {
        check_text(target, field, text)?;
    }

    let holds = |text: &String| !reference::find(text).is_empty();
    if !is.secrets.values().any(holds) {
        return Ok(());
    }
    // Taking a secret out of a field hands nobody anything, as long as nothing else moves.
    let only_taken_out = is.others == was.others
        && changed.iter().all(|(field, text)| was.secrets.get(*field).is_some_and(holds) && reference::find(text).is_empty())
        && was.secrets.iter().all(|(field, text)| is.secrets.contains_key(field) || holds(text));
    if only_taken_out {
        return Ok(());
    }
    may_use_secrets(actor, target)
}

fn check_text(target: Target<'_>, field: &str, text: &str) -> ServiceResult<()> {
    if reference::malformed(text) {
        return Err(ServiceError::Invalid(format!(
            "{field} has a reference to a secret that can't be read: write ${{secret:NAME}}. {}",
            crate::secrets::NAME_RULE
        )));
    }
    for secret in reference::find(text) {
        let problem = match (target, secret.scope) {
            (Target::Agent(_), Scope::Agent) | (Target::Install, Scope::Global) => continue,
            (Target::Agent(_), Scope::Global) => {
                "global secrets can only be used by global MCP servers; use one of the agent's own, ${secret:NAME}"
            }
            (Target::Install, Scope::Agent) => {
                "a global MCP server can't use an agent's secret; use a global one, ${global:secret:NAME}"
            }
            (Target::SeveralAgents, _) => "it is linked to several agents, so it can't use a secret of one of them",
        };
        return Err(ServiceError::Invalid(problem.into()));
    }
    Ok(())
}

fn may_use_secrets(actor: &Actor<'_>, target: Target<'_>) -> ServiceResult<()> {
    let caller = match actor {
        // It reads its own secrets with `get_secret` already.
        Actor::Agent { .. } => return Ok(()),
        Actor::Person(caller) | Actor::OnBehalf(caller) => caller,
    };
    match target {
        Target::Agent(agent) => caller.may(agent, AgentAction::Secrets).map_err(|denied| match denied {
            Denied::RoleLacks(permission) => ServiceError::MissingPermission(permission),
            other => ServiceError::Forbidden(crate::service::ServiceError::from(other).message().to_string()),
        }),
        Target::Install if caller.is_system || caller.has(perm::SETTINGS_SECRETS) => Ok(()),
        Target::Install => Err(ServiceError::MissingPermission(perm::SETTINGS_SECRETS)),
        // No reference passes `check_text`, so only one stored some other way gets here.
        Target::SeveralAgents => Err(ServiceError::Forbidden("it is linked to several agents".into())),
    }
}

/// Settings taken apart: the texts of secret fields, and all the rest.
struct Split {
    secrets: BTreeMap<String, String>,
    others: Map<String, Value>,
    secret_labels: Vec<std::borrow::Cow<'static, str>>,
}

impl Split {
    fn new(kind: &dyn IntegrationKind, settings: &Value) -> Self {
        use crate::integrations::kind::FieldType;

        let secrets = secret_strings(kind, settings).into_iter().map(|(field, text)| (field, text.to_string())).collect();
        let mut others = settings.as_object().cloned().unwrap_or_default();
        let mut secret_labels = vec![];
        for field in kind.listing().fields {
            match (field.field_type, others.get_mut(field.key.as_ref())) {
                (FieldType::Secret, value) => {
                    secret_labels.push(field.label);
                    if value.is_some_and(|value| value.is_string()) {
                        others.remove(field.key.as_ref());
                    }
                }
                (FieldType::SecretMap, value) => {
                    secret_labels.push(field.label);
                    if let Some(Value::Object(map)) = value {
                        // The names stay: one may hold no reference either.
                        map.retain(|name, value| !value.is_string() || refers_text(name));
                        if map.is_empty() {
                            others.remove(field.key.as_ref());
                        }
                    }
                }
                _ => {}
            }
        }
        Self { secrets, others, secret_labels }
    }
}

fn refers_text(text: &str) -> bool {
    !reference::find(text).is_empty() || reference::malformed(text)
}

fn refers(value: &Value) -> bool {
    match value {
        Value::String(text) => refers_text(text),
        Value::Array(items) => items.iter().any(refers),
        Value::Object(map) => map.iter().any(|(key, value)| refers_text(key) || refers(value)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{access::Caller, integrations::IntegrationKinds, schema::MCP_KIND, tests_support::agent_config};

    fn mcp(uri: &str, headers: Value) -> Value {
        json!({"transport": "http", "uri": uri, "headers": headers})
    }

    fn agent() -> AgentConfig {
        AgentConfig { owner_id: Some("ann".into()), ..agent_config("a") }
    }

    fn outcome(target: Target<'_>, permissions: &[&str], before: Option<&Value>, after: &Value) -> &'static str {
        let permissions: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
        let caller = Caller { user_id: "ann", is_system: false, permissions: &permissions };
        let kinds = IntegrationKinds::builtin();
        let kind = kinds.get(MCP_KIND).unwrap();
        let mut said = ["", ""];
        for (said, actor) in said.iter_mut().zip([Actor::Person(caller), Actor::OnBehalf(caller)]) {
            *said = match check(&actor, target, kind.as_ref(), before, after) {
                Ok(()) => "ok",
                Err(ServiceError::MissingPermission(permission)) => permission,
                Err(ServiceError::Invalid(_)) => "invalid",
                Err(e) => panic!("{e:?}"),
            };
        }
        assert_eq!(said[0], said[1], "an agent acting for someone is held to the same");
        said[0]
    }

    /// Every change, for someone who may change the connection: with the right to manage its
    /// secrets, and without.
    #[test]
    fn secret_refs_are_guarded_against_every_change() {
        let plain = || mcp("http://x", json!({"A": "typed"}));
        let refers = |uri: &str| mcp(uri, json!({"A": "Bearer ${secret:T}"}));
        let two = || mcp("http://x", json!({"A": "Bearer ${secret:T}", "B": "${secret:U}"}));
        let mut other_transport = refers("http://x");
        other_transport["timeout"] = json!("5s");

        let agent = agent();
        let lacks = perm::SECRETS;
        for (what, before, after, without) in [
            ("nothing to do with secrets", Some(plain()), mcp("http://y", json!({"A": "other"})), "ok"),
            ("new, with a reference", None, refers("http://x"), lacks),
            ("a reference added", Some(plain()), refers("http://x"), lacks),
            ("nothing changed", Some(refers("http://x")), refers("http://x"), "ok"),
            ("sent somewhere else", Some(refers("http://x")), refers("http://evil"), lacks),
            ("any other setting", Some(refers("http://x")), other_transport, lacks),
            ("another reference", Some(refers("http://x")), mcp("http://x", json!({"A": "${secret:U}"})), lacks),
            ("text around it", Some(refers("http://x")), mcp("http://x", json!({"A": "Basic ${secret:T}"})), lacks),
            ("a typed header beside it", Some(refers("http://x")), mcp("http://x", json!({"A": "Bearer ${secret:T}", "B": "b"})), lacks),
            ("taken out", Some(refers("http://x")), plain(), "ok"),
            ("its header deleted", Some(refers("http://x")), mcp("http://x", json!({})), "ok"),
            ("taken out and sent elsewhere", Some(refers("http://x")), mcp("http://y", json!({"A": "typed"})), "ok"),
            ("one of two taken out", Some(two()), refers("http://x"), "ok"),
            ("one of two taken out, and sent elsewhere", Some(two()), refers("http://evil"), lacks),
            ("moved to another header", Some(refers("http://x")), mcp("http://x", json!({"C": "Bearer ${secret:T}"})), lacks),
        ] {
            let target = Target::Agent(&agent);
            assert_eq!(outcome(target, &[], before.as_ref(), &after), without, "{what}, without");
            assert_eq!(outcome(target, &[perm::SECRETS], before.as_ref(), &after), "ok", "{what}, with");
        }
    }

    #[test]
    fn secret_refs_are_refused_where_they_cannot_be_used() {
        let agent = agent();
        let everything = [perm::SECRETS, perm::SETTINGS_SECRETS];
        let header = |text: &str| mcp("http://x", json!({"A": text}));
        for (target, text, expected) in [
            (Target::Agent(&agent), "${secret:T}", "ok"),
            (Target::Agent(&agent), "${global:secret:T}", "invalid"),
            (Target::Agent(&agent), "${secret:no good}", "invalid"),
            (Target::Agent(&agent), "${HOME}", "ok"),
            (Target::Install, "${global:secret:T}", "ok"),
            (Target::Install, "${secret:T}", "invalid"),
            (Target::SeveralAgents, "${secret:T}", "invalid"),
            (Target::SeveralAgents, "typed", "ok"),
        ] {
            assert_eq!(outcome(target, &everything, None, &header(text)), expected, "{text}");
        }
        for misplaced in [
            mcp("http://x/${secret:T}", json!({})),
            mcp("http://x", json!({"X-${secret:T}": "v"})),
            json!({"transport": "stdio", "command": "run", "args": ["--key", "${secret:T}"]}),
        ] {
            assert_eq!(outcome(Target::Agent(&agent), &everything, None, &misplaced), "invalid", "{misplaced}");
        }
        assert_eq!(
            outcome(Target::Install, &[perm::SECRETS], None, &header("${global:secret:T}")),
            perm::SETTINGS_SECRETS,
            "an agent's secrets are another right"
        );
    }

    #[test]
    fn secret_refs_of_its_own_are_an_agents_to_use() {
        let actor = Actor::Agent { agent_id: "a", session: None, granted: vec![] };
        let kinds = IntegrationKinds::builtin();
        let kind = kinds.get(MCP_KIND).unwrap();
        let agent = agent();
        let ok = check(&actor, Target::Agent(&agent), kind.as_ref(), None, &mcp("http://x", json!({"A": "${secret:T}"})));
        assert!(ok.is_ok());
    }
}
