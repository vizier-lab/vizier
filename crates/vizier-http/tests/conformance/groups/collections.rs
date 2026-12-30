use crate::common::{Vector, v};
use serde_json::json;

/// Model collections. Reads and refusals only, so both passes leave the same state.
pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/collections", None),
        v("POST", "/collections", Some(json!({ "name": "", "models": [] }))),
        v("GET", "/collections/collection.00000000", None),
        v("PUT", "/collections/collection.00000000", Some(json!({ "name": "Nope", "models": [] }))),
        v("DELETE", "/collections/collection.00000000", None),
        v("POST", "/auth/roles/nope/model-check", Some(json!({}))),
    ]
}
