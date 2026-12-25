//! Taking secrets out of settings on export, and putting the given ones back on import.
//!
//! What is secret comes from the kind's own listing (`Secret` fields as `key`, `SecretMap` fields
//! as `key.*`), the same paths encryption at rest protects, so a new kind is covered without
//! anyone remembering this module.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::secrets::reference;

/// `settings` with every secret path removed, and the paths that held a value.
///
/// `paths` is `None` for a kind this build doesn't know: then nothing of its settings is trusted
/// to be safe, and none of them leave.
pub fn strip_secrets(paths: Option<&[String]>, settings: &Value) -> (Value, Vec<String>) {
    strip_unless(paths, settings, |_| false)
}

/// The same for a connection, whose settings may name the agent's secrets in place of a value:
/// a name travels, as the secret itself is listed by name.
pub fn strip_but_references(paths: Option<&[String]>, settings: &Value) -> (Value, Vec<String>) {
    strip_unless(paths, settings, reference::only_agent_refs)
}

/// `settings` with every reference to a secret removed, and the paths that held one.
pub fn strip_references(paths: &[String], settings: &Value) -> (Value, Vec<String>) {
    strip_unless(Some(paths), settings, |text| reference::find(text).is_empty())
}

fn strip_unless(paths: Option<&[String]>, settings: &Value, keep: impl Fn(&str) -> bool) -> (Value, Vec<String>) {
    let keep = |value: &Value| value.as_str().is_some_and(&keep);
    let Some(paths) = paths else {
        return (Value::Object(Map::new()), Vec::new());
    };
    let mut out = settings.clone();
    let mut needs = Vec::new();
    let Some(map) = out.as_object_mut() else {
        return (Value::Object(Map::new()), Vec::new());
    };
    for path in paths {
        match path.strip_suffix(".*") {
            // A map of secrets: the names stay readable, the values go.
            Some(key) => {
                if let Some(Value::Object(inner)) = map.get_mut(key) {
                    for (name, value) in inner.iter_mut() {
                        if keep(value) {
                            continue;
                        }
                        if has_value(value) {
                            needs.push(format!("{key}.{name}"));
                        }
                        *value = Value::String(String::new());
                    }
                }
            }
            None => {
                if !map.get(path.as_str()).is_some_and(keep)
                    && let Some(value) = map.remove(path.as_str())
                    && has_value(&value)
                {
                    needs.push(path.clone());
                }
            }
        }
    }
    (out, needs)
}

pub fn has_value(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Puts each given value at its path (`key` or `key.name`) in `settings`.
pub fn fill_secrets(settings: &mut Value, given: &BTreeMap<String, String>) {
    if !settings.is_object() {
        *settings = Value::Object(Map::new());
    }
    let Some(map) = settings.as_object_mut() else { return };
    for (path, value) in given {
        match path.split_once('.') {
            Some((key, name)) => {
                let inner = map.entry(key.to_string()).or_insert_with(|| Value::Object(Map::new()));
                if !inner.is_object() {
                    *inner = Value::Object(Map::new());
                }
                if let Some(inner) = inner.as_object_mut() {
                    inner.insert(name.to_string(), Value::String(value.clone()));
                }
            }
            None => {
                map.insert(path.clone(), Value::String(value.clone()));
            }
        }
    }
}

/// `base` with every key of `changes` laid over it, one level deep in objects.
pub fn overlay(base: &mut Value, changes: &Value) {
    match (base, changes) {
        (Value::Object(base), Value::Object(changes)) => {
            for (key, value) in changes {
                match base.get_mut(key) {
                    Some(existing) if existing.is_object() && value.is_object() => overlay(existing, value),
                    _ => {
                        base.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base, changes) => *base = changes.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn secret_fields_and_map_values_are_removed() {
        let paths = vec!["api_key".to_string(), "env.*".to_string(), "token".to_string()];
        let settings = json!({
            "api_key": "SECRET-1",
            "env": { "GITHUB_TOKEN": "SECRET-2", "EMPTY": "" },
            "token": "",
            "command": "github-mcp"
        });
        let (out, needs) = strip_secrets(Some(&paths), &settings);
        let text = out.to_string();
        assert!(!text.contains("SECRET"), "{text}");
        assert_eq!(out["command"], "github-mcp");
        assert_eq!(out["env"]["GITHUB_TOKEN"], "");
        assert_eq!(needs, vec!["api_key".to_string(), "env.GITHUB_TOKEN".to_string()]);
    }

    #[test]
    fn secret_refs_stay_unless_something_is_typed_beside_them() {
        let paths = vec!["api_key".to_string(), "headers.*".to_string()];
        let settings = json!({
            "api_key": "${secret:KEY}",
            "headers": { "Authorization": "Bearer ${secret:TOKEN}", "X-Mixed": "typed-${secret:TOKEN}", "X-Global": "${global:secret:G}" }
        });
        let (out, needs) = strip_but_references(Some(&paths), &settings);
        assert_eq!(
            out,
            json!({
                "api_key": "${secret:KEY}",
                "headers": { "Authorization": "Bearer ${secret:TOKEN}", "X-Mixed": "", "X-Global": "" }
            })
        );
        assert_eq!(needs, ["headers.X-Global", "headers.X-Mixed"]);

        // Elsewhere, such as a trigger's settings, text that looks like a reference is a value.
        assert_eq!(strip_secrets(Some(&paths), &settings).1.len(), 4);

        let (out, asked) = strip_references(&paths, &out);
        assert_eq!(out, json!({ "headers": { "Authorization": "", "X-Mixed": "", "X-Global": "" } }));
        assert_eq!(asked, ["api_key", "headers.Authorization"]);
    }

    #[test]
    fn an_unknown_kind_exports_no_settings() {
        let (out, needs) = strip_secrets(None, &json!({ "api_key": "SECRET" }));
        assert_eq!(out, json!({}));
        assert!(needs.is_empty());
    }

    #[test]
    fn given_values_go_back_at_their_paths() {
        let mut settings = json!({ "env": { "GITHUB_TOKEN": "" }, "command": "x" });
        let given = BTreeMap::from([
            ("env.GITHUB_TOKEN".to_string(), "t".to_string()),
            ("api_key".to_string(), "k".to_string()),
        ]);
        fill_secrets(&mut settings, &given);
        assert_eq!(settings, json!({ "env": { "GITHUB_TOKEN": "t" }, "command": "x", "api_key": "k" }));
    }
}
