//! The REST API's version, and the comparison `tests/api_lock.rs` runs against
//! `api.lock.json` so the version can't drift from what the API actually is.

use serde_json::{Map, Value};

/// The API version a server reports and an app checks before signing in.
///
/// `major` is the `N` of `/api/vN` and changes only with an overhaul of the API, the WebUI and
/// the desktop app together. `minor` rises with every addition (a route, a response field, an
/// optional request field). Within one major nothing is removed, renamed or retyped, so an app
/// accepts any server with its own major and at least the minor it was built against.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
pub struct ApiVersion {
    /// The `N` of `/api/vN`.
    pub major: u32,
    /// Raised with every addition within the major.
    pub minor: u32,
}

impl ApiVersion {
    /// Whether an app built against `self` can use a server reporting `server`.
    pub fn accepts(self, server: ApiVersion) -> bool {
        server.major == self.major && server.minor >= self.minor
    }
}

impl std::fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// What changed between two API descriptions, each entry a JSON-pointer-like path.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ApiDiff {
    /// Removed, renamed or retyped, or a request made stricter: refused within a major.
    pub breaking: Vec<String>,
    /// New routes, fields, parameters or enum values: needs a minor bump.
    pub additions: Vec<String>,
}

impl ApiDiff {
    pub fn is_empty(&self) -> bool {
        self.breaking.is_empty() && self.additions.is_empty()
    }
}

/// Keys that describe without changing the shape. Wording edits never need a bump.
const PROSE: &[&str] = &["description", "summary", "title", "example", "examples", "externalDocs", "tags"];

/// The OpenAPI document with prose and the `info` block removed, as stored in the lock.
pub fn canonical(doc: &Value) -> Value {
    fn strip(v: &Value) -> Value {
        match v {
            Value::Object(map) => Value::Object(
                map.iter()
                    .filter(|(k, _)| !PROSE.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), strip(v)))
                    .collect(),
            ),
            Value::Array(items) => Value::Array(items.iter().map(strip).collect()),
            other => other.clone(),
        }
    }
    let mut doc = strip(doc);
    if let Value::Object(map) = &mut doc {
        map.remove("info");
    }
    doc
}

/// Compares two canonical documents, old (the lock) against new (the code).
pub fn compare(old: &Value, new: &Value) -> ApiDiff {
    let mut diff = ApiDiff::default();
    walk("", old, new, &mut diff);
    diff.breaking.sort();
    diff.additions.sort();
    diff
}

fn walk(path: &str, old: &Value, new: &Value, diff: &mut ApiDiff) {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => objects(path, a, b, diff),
        (Value::Array(a), Value::Array(b)) => arrays(path, a, b, diff),
        (a, b) if a == b => {}
        _ => diff.breaking.push(format!("{path} changed")),
    }
}

fn objects(path: &str, a: &Map<String, Value>, b: &Map<String, Value>, diff: &mut ApiDiff) {
    for (k, va) in a {
        let p = format!("{path}/{k}");
        match b.get(k) {
            Some(vb) if k == "required" => required(&p, a, va, vb, diff),
            Some(vb) => walk(&p, va, vb, diff),
            None => diff.breaking.push(format!("{p} removed")),
        }
    }
    for (k, vb) in b {
        if a.contains_key(k) {
            continue;
        }
        let p = format!("{path}/{k}");
        // A `required: true` that appears on a parameter makes an existing request stricter.
        if k == "required" && vb == &Value::Bool(true) {
            diff.breaking.push(format!("{p} became required"));
        } else if k == "required" && vb.is_array() {
            required(&p, a, &Value::Array(vec![]), vb, diff);
        } else {
            diff.additions.push(format!("{p} added"));
        }
    }
}

/// A schema's `required` list. A name newly listed is an addition when its property is new too
/// (a new field), and breaking when the property already existed (an optional field made
/// required). A name dropped from the list made a field optional: breaking for readers.
fn required(path: &str, schema: &Map<String, Value>, old: &Value, new: &Value, diff: &mut ApiDiff) {
    let names = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    if !old.is_array() || !new.is_array() {
        if old != new {
            diff.breaking.push(format!("{path} changed"));
        }
        return;
    }
    let (old, new) = (names(old), names(new));
    let existed = |n: &str| schema.get("properties").and_then(|p| p.get(n)).is_some();
    for n in new.iter().filter(|n| !old.contains(n)) {
        if existed(n) {
            diff.breaking.push(format!("{path}/{n} became required"));
        } else {
            diff.additions.push(format!("{path}/{n} added"));
        }
    }
    for n in old.iter().filter(|n| !new.contains(n)) {
        diff.breaking.push(format!("{path}/{n} no longer required"));
    }
}

/// Arrays are matched by a key per item rather than by position, so reordering is no change
/// and an inserted variant is an addition rather than every later one shifting.
fn arrays(path: &str, a: &[Value], b: &[Value], diff: &mut ApiDiff) {
    // Keys made unique by occurrence, so two items that look alike never pair with one partner.
    let keyed = |items: &[Value]| -> Vec<(String, Value)> {
        let mut seen: std::collections::HashMap<String, usize> = Default::default();
        items
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let key = item_key(v, i);
                let n = seen.entry(key.clone()).or_default();
                *n += 1;
                let key = if *n == 1 { key } else { format!("{key}~{n}") };
                (key, v.clone())
            })
            .collect()
    };
    let (ka, kb) = (keyed(a), keyed(b));
    for (key, va) in &ka {
        match kb.iter().find(|(k, _)| k == key) {
            Some((_, vb)) => walk(&format!("{path}[{key}]"), va, vb, diff),
            None => diff.breaking.push(format!("{path}[{key}] removed")),
        }
    }
    for (key, vb) in &kb {
        if ka.iter().any(|(k, _)| k == key) {
            continue;
        }
        let p = format!("{path}[{key}]");
        // A new parameter the caller must send makes every existing call invalid.
        if vb.get("in").is_some() && vb.get("required") == Some(&Value::Bool(true)) {
            diff.breaking.push(format!("{p} added as required"));
        } else {
            diff.additions.push(format!("{p} added"));
        }
    }
}

fn item_key(v: &Value, index: usize) -> String {
    if let Some(s) = v.as_str() {
        return s.to_owned();
    }
    if let (Some(name), Some(place)) = (v.get("name").and_then(Value::as_str), v.get("in").and_then(Value::as_str)) {
        return format!("{place}:{name}");
    }
    if let Some(r) = v.get("$ref").and_then(Value::as_str) {
        return r.to_owned();
    }
    // An internally tagged enum variant: a property whose only allowed value is the tag.
    if let Some(props) = v.get("properties").and_then(Value::as_object) {
        for (name, schema) in props {
            if let Some([tag]) = schema.get("enum").and_then(Value::as_array).map(Vec::as_slice) {
                return format!("tag:{name}={tag}");
            }
        }
    }
    // An externally tagged enum variant: one property, required.
    if let Some(props) = v.get("properties").and_then(Value::as_object)
        && props.len() == 1
        && let Some(name) = props.keys().next()
    {
        return format!("variant:{name}");
    }
    // A unit variant: a single-value enum.
    if let Some([one]) = v.get("enum").and_then(Value::as_array).map(Vec::as_slice) {
        return format!("value:{}", one);
    }
    format!("#{index}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn doc(schema: Value) -> Value {
        json!({ "paths": { "/a": { "get": { "operationId": "a" } } }, "components": { "schemas": { "Thing": schema } } })
    }

    #[test]
    fn an_app_takes_its_own_major_and_any_later_minor() {
        let app = ApiVersion { major: 1, minor: 2 };
        assert!(app.accepts(ApiVersion { major: 1, minor: 2 }));
        assert!(app.accepts(ApiVersion { major: 1, minor: 9 }));
        assert!(!app.accepts(ApiVersion { major: 1, minor: 1 }));
        assert!(!app.accepts(ApiVersion { major: 2, minor: 2 }));
        assert_eq!(ApiVersion { major: 1, minor: 10 }.to_string(), "1.10");
        assert!(ApiVersion { major: 1, minor: 10 } > ApiVersion { major: 1, minor: 9 });
    }

    #[test]
    fn prose_never_counts() {
        let a = canonical(&json!({ "info": { "version": "1" }, "paths": { "/a": { "get": { "description": "old" } } } }));
        let b = canonical(&json!({ "info": { "version": "2" }, "paths": { "/a": { "get": { "description": "new" } } } }));
        assert!(compare(&a, &b).is_empty());
    }

    #[test]
    fn a_new_field_or_route_is_an_addition() {
        let a = doc(json!({ "type": "object", "properties": { "x": { "type": "string" } }, "required": ["x"] }));
        let mut b = doc(json!({ "type": "object", "properties": { "x": { "type": "string" }, "y": { "type": "integer" } }, "required": ["x", "y"] }));
        b["paths"]["/b"] = json!({ "get": { "operationId": "b" } });
        let d = compare(&a, &b);
        assert!(d.breaking.is_empty(), "{d:?}");
        assert_eq!(d.additions.len(), 3, "{d:?}");
    }

    #[test]
    fn a_removed_or_retyped_field_breaks() {
        let a = doc(json!({ "properties": { "x": { "type": "string" }, "y": { "type": "string" } } }));
        let b = doc(json!({ "properties": { "x": { "type": "integer" } } }));
        let d = compare(&a, &b);
        assert_eq!(d.breaking, vec![
            "/components/schemas/Thing/properties/x/type changed".to_owned(),
            "/components/schemas/Thing/properties/y removed".to_owned(),
        ]);
    }

    #[test]
    fn an_optional_field_made_required_breaks() {
        let a = doc(json!({ "properties": { "x": { "type": "string" } }, "required": [] }));
        let b = doc(json!({ "properties": { "x": { "type": "string" } }, "required": ["x"] }));
        assert_eq!(compare(&a, &b).breaking, vec!["/components/schemas/Thing/required/x became required".to_owned()]);
    }

    #[test]
    fn a_new_required_parameter_breaks_and_an_optional_one_adds() {
        let p = |ps: Value| json!({ "paths": { "/a": { "get": { "parameters": ps } } } });
        let a = p(json!([{ "name": "q", "in": "query", "required": false }]));
        let b = p(json!([
            { "name": "q", "in": "query", "required": false },
            { "name": "r", "in": "query", "required": true },
            { "name": "s", "in": "query", "required": false },
        ]));
        let d = compare(&a, &b);
        // Path keys start with `/`, so a route shows as `/paths//a`.
        assert_eq!(d.breaking, vec!["/paths//a/get/parameters[query:r] added as required".to_owned()]);
        assert_eq!(d.additions.len(), 1);
    }

    #[test]
    fn internally_tagged_variants_match_by_tag() {
        let v = |t: &str| json!({ "type": "object", "properties": { "status": { "type": "string", "enum": [t] } } });
        let a = doc(json!({ "oneOf": [v("ok"), v("failed")] }));
        let b = doc(json!({ "oneOf": [v("failed"), v("ok"), v("late")] }));
        let d = compare(&a, &b);
        assert!(d.breaking.is_empty(), "{d:?}");
        assert_eq!(d.additions.len(), 1, "{d:?}");
    }

    #[test]
    fn variants_match_by_name_not_position() {
        let v = |n: &str| json!({ "type": "object", "properties": { n: { "type": "string" } }, "required": [n] });
        let a = doc(json!({ "oneOf": [v("a"), v("c")] }));
        let b = doc(json!({ "oneOf": [v("a"), v("b"), v("c")] }));
        let d = compare(&a, &b);
        assert!(d.breaking.is_empty(), "{d:?}");
        assert_eq!(d.additions, vec!["/components/schemas/Thing/oneOf[variant:b] added".to_owned()]);
    }
}
