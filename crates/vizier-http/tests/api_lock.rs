//! Keeps `API_VERSION` honest: the API description is pinned in `api.lock.json`, and any change
//! to it must come with the version bump it needs. `just api-lock` rewrites the lock, and only
//! when the bump is right.

use std::path::PathBuf;

use serde_json::{Value, json};
use vizier_http::{API_VERSION, ApiVersion, api_version};

fn lock_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("api.lock.json")
}

fn current() -> Value {
    let doc = serde_json::to_value(vizier_http::openapi()).expect("the OpenAPI document serializes");
    api_version::canonical(&doc)
}

fn write(api: &Value) {
    let lock = json!({ "api_version": API_VERSION, "openapi": api });
    let text = serde_json::to_string_pretty(&lock).expect("the lock serializes") + "\n";
    std::fs::write(lock_path(), text).expect("api.lock.json is writable");
}

fn list(items: &[String]) -> String {
    items.iter().map(|i| format!("  {i}")).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_api_matches_its_version() {
    let writing = std::env::var_os("VIZIER_WRITE_API_LOCK").is_some();
    let now = current();
    let Ok(text) = std::fs::read_to_string(lock_path()) else {
        assert!(writing, "crates/vizier-http/api.lock.json is missing: run `just api-lock`");
        write(&now);
        return;
    };
    let lock: Value = serde_json::from_str(&text).expect("api.lock.json is JSON");
    let locked: ApiVersion =
        serde_json::from_value(lock["api_version"].clone()).expect("api.lock.json has api_version");
    let diff = api_version::compare(&lock["openapi"], &now);

    assert!(
        API_VERSION >= locked,
        "API_VERSION {API_VERSION} is below the lock's {locked}: versions only go up"
    );
    if API_VERSION.major == locked.major {
        assert!(
            diff.breaking.is_empty(),
            "These changes break apps built for API {locked}. Within a major nothing is removed, \
             renamed, retyped or made required: add the new shape beside the old one instead \
             (docs/architecture/desktop.md).\n{}",
            list(&diff.breaking)
        );
        assert!(
            diff.additions.is_empty() || API_VERSION.minor > locked.minor,
            "The API grew, so API_VERSION needs a minor bump past {locked} (crates/vizier-http/src/lib.rs), \
             then `just api-lock`:\n{}",
            list(&diff.additions)
        );
    }
    if writing {
        write(&now);
        return;
    }
    assert!(
        diff.is_empty() && API_VERSION == locked,
        "api.lock.json is out of date for API {API_VERSION}: run `just api-lock` and commit it.\n{}",
        list(&[diff.breaking, diff.additions].concat())
    );
}
