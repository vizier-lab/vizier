//! Sample REST JSON built from an OpenAPI schema, for the round-trip test. The OpenAPI document
//! carries no examples, so every field gets a value of its type: non-default values, so a field
//! the proto drops or mistypes shows up as a difference.

use serde_json::{Map, Value, json};

use super::{SampleSource, ref_name};

const MAX_DEPTH: usize = 10;

pub(super) fn for_source(doc: &Value, src: &SampleSource) -> Vec<Value> {
    let s = Sampler { doc };
    match src {
        SampleSource::Schema(schema) => s.variants(schema),
        SampleSource::Response(None) => vec![json!({})],
        SampleSource::Response(Some(data)) => s.variants(data).into_iter().map(|d| json!({ "data": d })).collect(),
        SampleSource::Request { params, body } => {
            let mut base = Map::new();
            for (name, schema) in params {
                base.insert(name.clone(), s.value(schema, 0, true));
            }
            match body {
                None => vec![Value::Object(base)],
                Some((flat, schema)) => s
                    .variants(schema)
                    .into_iter()
                    .map(|b| {
                        let mut obj = base.clone();
                        match (flat, b) {
                            (true, Value::Object(fields)) => obj.extend(fields),
                            (_, b) => {
                                obj.insert("body".into(), b);
                            }
                        }
                        Value::Object(obj)
                    })
                    .collect(),
            }
        }
    }
}

struct Sampler<'a> {
    doc: &'a Value,
}

impl Sampler<'_> {
    fn resolve<'s>(&'s self, schema: &'s Value) -> &'s Value {
        let mut s = schema;
        for _ in 0..32 {
            match ref_name(s).and_then(|n| self.doc.pointer(&format!("/components/schemas/{n}"))) {
                Some(next) => s = next,
                None => break,
            }
        }
        s
    }

    /// One sample per union variant; for anything else a full sample and one with only the
    /// required fields.
    fn variants(&self, schema: &Value) -> Vec<Value> {
        let s = self.resolve(schema);
        if let Some(alts) = s.get("oneOf").or_else(|| s.get("anyOf")).and_then(Value::as_array) {
            let alts: Vec<&Value> = alts.iter().filter(|a| !is_null(a)).collect();
            if alts.len() > 1 {
                return alts.into_iter().map(|a| self.value(a, 0, true)).collect();
            }
        }
        let full = self.value(s, 0, true);
        let minimal = self.value(s, 0, false);
        if full == minimal { vec![full] } else { vec![full, minimal] }
    }

    fn value(&self, schema: &Value, depth: usize, full: bool) -> Value {
        let s = self.resolve(schema);
        if depth > MAX_DEPTH + 4 {
            return Value::Null;
        }
        // Past the depth limit only required fields, so recursive types end.
        let full = full && depth < MAX_DEPTH;
        let Some(obj) = s.as_object() else {
            return json!({ "k": "v" });
        };
        if let Some(alts) = obj.get("oneOf").or_else(|| obj.get("anyOf")).and_then(Value::as_array) {
            return match alts.iter().find(|a| !is_null(a)) {
                Some(a) => self.value(a, depth + 1, full),
                None => Value::Null,
            };
        }
        if let Some(parts) = obj.get("allOf").and_then(Value::as_array) {
            let mut merged = Map::new();
            for p in parts {
                match self.value(p, depth + 1, full) {
                    Value::Object(m) => merged.extend(m),
                    other if parts.len() == 1 => return other,
                    _ => {}
                }
            }
            return Value::Object(merged);
        }
        let ty = match obj.get("type") {
            Some(Value::String(t)) => Some(t.as_str()),
            Some(Value::Array(ts)) => ts.iter().filter_map(Value::as_str).find(|t| *t != "null"),
            _ => None,
        };
        if let Some(first) = obj.get("enum").and_then(Value::as_array).and_then(|v| v.first()) {
            return first.clone();
        }
        if let Some(c) = obj.get("const") {
            return c.clone();
        }
        let format = obj.get("format").and_then(Value::as_str);
        match ty {
            Some("string") => json!(match format {
                Some("date-time") => "2026-01-02T03:04:05.678+07:00",
                Some("date") => "2026-01-02",
                _ => "text",
            }),
            Some("integer") => match format {
                Some("int32") | Some("uint32") => json!(42),
                _ => json!(1_234_567_890_123_i64),
            },
            Some("number") => json!(1.5),
            Some("boolean") => json!(true),
            Some("array") => match obj.get("items") {
                Some(items) => json!([self.value(items, depth + 1, full)]),
                None => json!([1, "two"]),
            },
            Some("object") | None => {
                let props = obj.get("properties").and_then(Value::as_object);
                let required: Vec<&str> = obj
                    .get("required")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                match props {
                    Some(props) if !props.is_empty() => {
                        let mut out = Map::new();
                        for (k, v) in props {
                            if full || required.contains(&k.as_str()) {
                                out.insert(k.clone(), self.value(v, depth + 1, full));
                            }
                        }
                        Value::Object(out)
                    }
                    _ => match obj.get("additionalProperties") {
                        Some(Value::Object(ap)) if !ap.is_empty() => {
                            json!({ "key": self.value(&Value::Object(ap.clone()), depth + 1, full) })
                        }
                        // A free-form value: a bit of everything JSON has.
                        _ if ty.is_none() => json!({ "k": [1, "two", true, null], "n": { "x": 2.5 } }),
                        _ => json!({ "k": "v", "n": 3 }),
                    },
                }
            }
            Some(_) => Value::Null,
        }
    }
}

fn is_null(s: &Value) -> bool {
    s.get("type").and_then(Value::as_str) == Some("null")
}
