//! Plugins. Vectors must not change state (each is sent twice), so none is installed here and
//! every install asked for is refused; the full flow is in `tests/plugins.rs`.

use crate::common::{Vector, v};
use serde_json::json;

pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/plugins", None),
        v("GET", "/plugins/missing", None),
        v("PUT", "/plugins/missing", Some(json!({ "enabled": false }))),
        v("PUT", "/plugins/missing", Some(json!({ "settings": { "key": "value" }, "limits": { "daily_calls": 5 } }))),
        v("DELETE", "/plugins/missing", None),
        v("DELETE", "/plugins/missing?confirm=token", None),
        v("POST", "/plugins/missing/restart", None),
        v("POST", "/plugins/missing/go-back", None),
        v("GET", "/plugins/missing/output", None),
        v("GET", "/plugins/missing/output?node=here&after=3", None),
        v("GET", "/plugins/installs", None),
        v("POST", "/plugins/installs", Some(json!({}))),
        v("POST", "/plugins/installs", Some(json!({ "update": "missing" }))),
        // Refused: a password in an address would be kept and shown.
        v("POST", "/plugins/installs", Some(json!({ "source": { "kind": "git", "url": "https://me:pass@example.com/x.git" } }))),
        v("GET", "/plugins/installs/missing", None),
        v("GET", "/plugins/installs/missing/output?after=0", None),
        v("POST", "/plugins/installs/missing/approve", Some(json!({ "fingerprint": "x" }))),
        v("POST", "/plugins/installs/missing/check", None),
        v("POST", "/plugins/installs/missing/cancel", None),
        v("POST", "/plugins/installs/missing/retry", None),
    ]
}
