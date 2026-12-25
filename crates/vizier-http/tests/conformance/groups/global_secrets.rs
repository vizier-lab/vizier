//! Global secrets, for those who may manage them.
//!
//! Vectors must not change state (each is sent twice), so every write here is refused. The full
//! flow is in `tests/global_secrets.rs`.

use crate::common::{Vector, v};
use serde_json::json;

pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/global-secrets", None),
        v("PUT", "/global-secrets/GITHUB_TOKEN", Some(json!({ "value": "" }))),
        v("PUT", "/global-secrets/not%20a%20name", Some(json!({ "value": "long-enough-0123" }))),
        v("DELETE", "/global-secrets/MISSING", None),
        v("GET", "/global-secret-events", None),
        v("GET", "/global-secret-events?limit=1", None),
    ]
}
