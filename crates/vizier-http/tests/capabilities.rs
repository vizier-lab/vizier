//! What the build can do, over the real router: the public capabilities read, and the refusal of
//! an integration whose kind this build left out.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    build,
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::AgentConfig,
    storage::{agent::AgentStorage, user::UserStorage},
};
use vizier_http::auth::AuthService;

fn agent(owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "A", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

async fn send(router: &axum::Router, method: &str, uri: &str, token: Option<&str>, body: Option<Value>) -> (u16, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let req = match body {
        Some(json) => req.header("content-type", "application/json").body(Body::from(json.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn start() -> (VizierRuntime, axum::Router, AuthService, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "capabilities-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);
    (runtime, router, auth, dir)
}

#[tokio::test]
async fn capabilities_are_public_and_name_the_build() {
    let (_runtime, router, _auth, _dir) = start().await;
    let (status, body) = send(&router, "GET", "/api/v1/utils/capabilities", None, None).await;
    assert_eq!(status, 200, "{body}");
    let data = &body["data"];
    let api = vizier_http::API_VERSION;
    assert_eq!(data["api_version"], json!({ "major": api.major, "minor": api.minor }), "{body}");
    assert_eq!(data["version"], env!("CARGO_PKG_VERSION"), "{body}");
    assert_eq!(data["local_speech"], "server", "unless the operator chose otherwise: {body}");
    assert!(["full", "default", "custom"].contains(&data["flavour"].as_str().unwrap()), "{body}");
    let features: Vec<String> = serde_json::from_value(data["features"].clone()).unwrap();
    let mut sorted = features.clone();
    sorted.sort();
    assert_eq!(features, sorted, "sorted");
    for row in build::FEATURES {
        assert_eq!(features.contains(&row.name.to_string()), row.enabled, "{}", row.name);
    }
}

/// Only a build that left a channel or addon kind out can show the refusal; a full build has
/// every kind, so there is nothing to refuse.
#[tokio::test]
async fn a_kind_this_build_left_out_is_refused_with_its_flag() {
    let candidates = [
        ("discord", "channel-discord"),
        ("telegram", "channel-telegram"),
        ("whatsapp", "channel-whatsapp"),
        ("searxng", "addon-searxng"),
        ("metavizier", "addon-metavizier"),
        ("office", "addon-documents"),
    ];
    let missing: Vec<_> = candidates.into_iter().filter(|(_, flag)| !build::has_flag(flag)).collect();
    if missing.is_empty() {
        return;
    }

    let (runtime, router, auth, _dir) = start().await;
    let storage = runtime.deps().storage.clone();
    let role = storage.create_role("member", vec![], false).await.unwrap();
    let owner = storage.create_user("owner", "", &role.role_id).await.unwrap();
    let token = auth.generate_token(&owner.user_id, "owner", vec![]).unwrap();
    storage.create_agent("agent-a", &agent(&owner.user_id)).await.unwrap();

    let (_, body) = send(&router, "GET", "/api/v1/integrations/kinds", Some(&token), None).await;
    for (kind, flag) in missing {
        assert!(!body.to_string().contains(&format!("\"id\":\"{kind}\"")), "{kind} is not listed: {body}");
        let new = json!({ "kind": kind, "name": kind, "settings": { "token": "t" } });
        let (status, body) = send(&router, "POST", "/api/v1/agents/agent-a/integrations", Some(&token), Some(new)).await;
        assert_eq!(status, 422, "{kind}: {body}");
        assert_eq!(body["code"], "capability_unavailable", "{body}");
        assert_eq!(body["data"]["flag"], flag, "{body}");
        assert_eq!(body["data"]["capability"], flag.replacen('-', "/", 1), "{body}");
    }
}
