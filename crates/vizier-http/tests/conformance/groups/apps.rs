//! Agent apps (`specs/072-agent-apps/contracts/http.md`). The harness runs a server runtime,
//! where apps are off, so every one of them is the same `404` for everyone on both transports
//! (SC-009). The routes with apps on are covered by `tests/apps.rs`.

use crate::common::{Vector, v};
use serde_json::json;

pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/utils/capabilities", None),
        v("GET", "/apps", None),
        v("POST", "/apps", Some(json!({}))),
        v(
            "POST",
            "/apps/from-page",
            Some(json!({
                "agent_id": "agent-a", "channel_id": "c", "topic_id": "t",
                "page_id": "pg_x", "version": 1
            })),
        ),
        v("GET", "/apps/ap_missing", None),
        v("PATCH", "/apps/ap_missing", Some(json!({ "name": "x" }))),
        v("DELETE", "/apps/ap_missing", None),
        v("GET", "/apps/ap_missing/removed", None),
        v("GET", "/apps/ap_missing/drivers", None),
        v("PUT", "/apps/ap_missing/driver", Some(json!({ "agent_id": "agent-a" }))),
        v("POST", "/apps/ap_missing/functions/f/call", Some(json!({ "input": {} }))),
        v("GET", "/apps/ap_missing/schedules", None),
        v("POST", "/apps/ap_missing/chat", Some(json!({ "text": "x", "gesture_at_ms": 0 }))),
        v("GET", "/apps/ap_missing/files", None),
        v("POST", "/apps/ap_missing/files", Some(json!({ "name": "a.txt", "content": "eA==" }))),
        v("GET", "/apps/ap_missing/files/af_x", None),
        v("POST", "/apps/ap_missing/files/f/keep", None),
        v("POST", "/apps/ap_missing/files/af_x/share", None),
        v("GET", "/apps/ap_missing/db/tables", None),
        v("GET", "/apps/ap_missing/db/download", None),
        v("GET", "/apps/ap_missing/versions", None),
        v("POST", "/apps/ap_missing/current", Some(json!({ "version": 1 }))),
        v("GET", "/apps/ap_missing/frame-ticket", None),
        v("POST", "/apps/ap_missing/db/query", Some(json!({ "sql": "select 1" }))),
    ]
}
