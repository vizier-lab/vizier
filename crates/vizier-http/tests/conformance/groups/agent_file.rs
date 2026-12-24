//! Export and import. An export answers with a file, which both sides read as the same non-JSON
//! body; an import sent without its file is refused, after the permission check, so no vector creates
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
        v("POST", "/agents/agent-a/export", Some(json!({}))),
        v("POST", "/agents/agent-a/export", Some(json!({ "parts": ["memories"], "settings": true }))),
        v("POST", "/agents/agent-a/export", Some(json!({ "parts": ["nonsense"] }))),
        v("POST", "/agents/agent-a/export", Some(json!({ "schedules": ["lost"] }))),
        v("POST", "/agents/agent-b/export", Some(json!({}))),
        v("POST", "/agents/missing/export", Some(json!({}))),
        v("POST", "/agents/import/inspect", Some(json!({}))),
        // The form's fields with no file: refused as having none, or before that for want of the
        // permission to create agents.
        v("POST", "/agents/import", Some(json!({ "choices": "{}" }))),
    ]
}
