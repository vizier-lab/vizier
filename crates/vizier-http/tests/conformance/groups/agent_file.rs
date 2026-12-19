//! Export and import. An export answers with a file, which both sides read as the same non-JSON
//! body; an import sent without its file is refused before anything is read, so no vector creates
//! an agent between the harness's two sends.
use serde_json::json;

use crate::common::{Vector, v};

pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/agents/agent-a/export/summary", None),
        v("GET", "/agents/agent-b/export/summary", None),
        v("GET", "/agents/missing/export/summary", None),
        v("GET", "/agents/agent-a/export?parts=memories", None),
        v("GET", "/agents/agent-b/export", None),
        v("GET", "/agents/agent-a/export?parts=nonsense", None),
        v("POST", "/agents/import/inspect", Some(json!({}))),
        v("POST", "/agents/import", Some(json!({ "agent": { "agent_id": "x" } }))),
    ]
}
