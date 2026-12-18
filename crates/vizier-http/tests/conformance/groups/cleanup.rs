//! Settings › Cleanup. Every route needs `settings:cleanup`, which only `root` has.
//!
//! Vectors must not change state (each is sent twice): the fixture's cleanup is set by the
//! config file, so a save is refused, and no vector starts a run.

use crate::common::{Vector, v};
use serde_json::json;

pub fn vectors() -> Vec<Vector> {
    vec![
        v("GET", "/cleanup", None),
        v("PUT", "/cleanup", Some(json!({ "conversations": 90, "files": null }))),
        v("PUT", "/cleanup", Some(json!({ "conversations": 0, "files": null }))),
        v("POST", "/cleanup/preview", Some(json!({ "conversations": 30, "files": 7 }))),
        v("POST", "/cleanup/preview", Some(json!({ "conversations": 3651, "files": null }))),
        v("POST", "/cleanup/preview", None),
        // Both off: nothing to clean, and nothing runs.
        v("POST", "/cleanup/run", Some(json!({ "conversations": null, "files": null }))),
    ]
}
