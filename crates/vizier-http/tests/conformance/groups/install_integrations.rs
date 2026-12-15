//! What the whole install allows, and an agent's global servers.
//!
//! Vectors must not change state (each is sent twice): a switch is set to what it is, and the
//! servers are ones nobody has. The full flow is in `tests/install_integrations.rs`.

use crate::common::{Vector, v};
use serde_json::json;

pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/install-integrations/kinds", None),
        v("PUT", "/install-integrations/kinds/http", Some(json!({ "on": true }))),
        v("PUT", "/install-integrations/kinds/nothing", Some(json!({ "on": false }))),
        v("GET", "/install-integrations/servers", None),
        // Refused: a remote server needs an address.
        v("POST", "/install-integrations/servers", Some(json!({ "name": "github", "settings": { "transport": "http" } }))),
        v("PUT", "/install-integrations/servers/missing", Some(json!({ "enabled": false }))),
        v("DELETE", "/install-integrations/servers/missing", None),
        v("GET", "/install-integrations/events", None),
        v("GET", "/install-integrations/events?limit=1", None),
        v("GET", "/agents/agent-a/global-servers", None),
        v("GET", "/agents/agent-b/global-servers", None),
        v("GET", "/agents/missing/global-servers", None),
        v("PUT", "/agents/agent-a/global-servers/missing", Some(json!({ "connected": true }))),
        v("PUT", "/agents/agent-b/global-servers/missing", Some(json!({ "connected": false }))),
    ]
}
