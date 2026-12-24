//! Taking secrets out of settings on export, and putting the given ones back on import.
//!
//! What is secret comes from the kind's own listing (`Secret` fields as `key`, `SecretMap` fields
//! as `key.*`), the same paths encryption at rest protects, so a new kind is covered without
//! anyone remembering this module.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// `settings` with every secret path removed, and the paths that held a value.
///
/// `paths` is `None` for a kind this build doesn't know: then nothing of its settings is trusted
/// to be safe, and none of them leave.
pub fn strip_secrets(paths: Option<&[String]>, settings: &Value) -> (Value, Vec<String>) {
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
                        if has_value(value) {
                            needs.push(format!("{key}.{name}"));
                        }
                        *value = Value::String(String::new());
                    }
                }
            }
            None => {
                if let Some(value) = map.remove(path.as_str())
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
