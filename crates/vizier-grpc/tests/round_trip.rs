//! Every generated message carries REST JSON unchanged: a sample built from the OpenAPI schema
//! the message came from goes into the message and back out equal. A field the proto drops,
//! renames or mistypes shows up here before any handler uses it.

use serde_json::Value;

#[test]
fn every_message_round_trips_its_rest_json() {
    let doc = serde_json::to_value(vizier_http::openapi()).expect("the OpenAPI document serializes");
    let generated = vizier_grpc::generator::generate(&doc, "").expect("the proto generates");

    let mut checked = 0;
    let mut failures = Vec::new();
    for (name, samples) in &generated.samples {
        let full = format!("{}.{name}", vizier_grpc::generator::PACKAGE);
        for sample in samples {
            let Some(result) = vizier_grpc::registry::json_round_trip(&full, sample.clone()) else {
                failures.push(format!("{full}: no generated message of that name"));
                continue;
            };
            match result {
                Ok(mut back) => {
                    vizier_grpc::convert::normalize(&full, &mut back);
                    if !same(sample, &back) {
                        failures.push(format!("{full}:\n  sent {sample}\n  got  {back}"));
                    }
                }
                Err(e) => failures.push(format!("{full}: {e}")),
            }
            checked += 1;
        }
    }
    assert!(checked > 0, "no samples were generated");
    assert!(failures.is_empty(), "{} of {checked} samples changed:\n{}", failures.len(), failures.join("\n"));
}

/// Equal as REST JSON: a field that is absent means the same as `null`, and, since proto3 cannot
/// tell an absent repeated or map field from an empty one, the same as `[]` or `{}`.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys = x.keys().chain(y.keys());
            keys.into_iter().all(|k| match (x.get(k), y.get(k)) {
                (Some(l), Some(r)) => same(l, r),
                (Some(v), None) => absent(v),
                // Every field is written back, so one the sample left out (a raw body has no
                // schema to sample) returns as its default: `""` for a string or bytes.
                (None, Some(v)) => absent(v) || v.as_str() == Some(""),
                (None, None) => true,
            })
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(l, r)| same(l, r)),
        _ => a == b,
    }
}

fn absent(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}
