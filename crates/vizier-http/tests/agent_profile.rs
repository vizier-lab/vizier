//! The agent profile over the real router: who may change it, what it answers, and where it shows.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, Preset, Share},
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

async fn send(router: &axum::Router, method: &str, uri: &str, token: &str, body: Option<Value>) -> (u16, Value) {
    let req = Request::builder().method(method).uri(uri).header("authorization", format!("Bearer {token}"));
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

#[tokio::test]
async fn the_profile_is_saved_shown_and_limited_to_those_who_may_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "agent-profile-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);

    let role = storage.create_role("member", vec![], false).await.unwrap();
    let owner = storage.create_user("owner", "", &role.role_id).await.unwrap();
    let bob = storage.create_user("bob", "", &role.role_id).await.unwrap();
    let dave = storage.create_user("dave", "", &role.role_id).await.unwrap();
    let token = |user: &vizier_core::storage::user::User, name: &str| auth.generate_token(&user.user_id, name, vec![]).unwrap();
    let (owner_token, bob_token, dave_token) = (token(&owner, "owner"), token(&bob, "bob"), token(&dave, "dave"));
    let mut stored = agent(&owner.user_id);
    stored.shared_to = vec![Share::new(bob.user_id.clone(), Preset::Full)];
    storage.create_agent("agent-a", &stored).await.unwrap();

    let url = "/api/v1/agents/agent-a/profile";
    let face = json!({ "style": "ring", "color": "blue", "seed": "k3f9zq", "avatar_url": "" });

    // An agent that never set a face has none, in the list and in the detail.
    let (_, detail) = send(&router, "GET", "/api/v1/agents/agent-a", &owner_token, None).await;
    assert!(detail["data"].get("profile").is_none(), "{detail}");

    let (status, body) = send(&router, "PUT", url, &owner_token, Some(face.clone())).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["profile"], json!({ "style": "ring", "color": "blue", "seed": "k3f9zq" }), "{body}");
    assert!(body["data"]["avatar_url"].is_null(), "{body}");

    // Everyone who sees the agent sees it, in the list and in the detail.
    let (_, list) = send(&router, "GET", "/api/v1/agents", &bob_token, None).await;
    let listed = list["data"].as_array().unwrap().iter().find(|a| a["agent_id"] == "agent-a").unwrap().clone();
    assert_eq!(listed["profile"]["color"], "blue", "{list}");
    let (_, detail) = send(&router, "GET", "/api/v1/agents/agent-a", &bob_token, None).await;
    assert_eq!(detail["data"]["profile"]["style"], "ring", "{detail}");

    // A sharee, even at Full, and a stranger may not change it; an unknown agent is not found.
    assert_eq!(send(&router, "PUT", url, &bob_token, Some(face.clone())).await.0, 403);
    assert_eq!(send(&router, "PUT", url, &dave_token, Some(face.clone())).await.0, 403);
    assert_eq!(send(&router, "PUT", "/api/v1/agents/missing/profile", &owner_token, Some(face)).await.0, 404);

    // A style or color we don't draw, and a bad seed, are refused and store nothing.
    for bad in [json!({"style": "marble"}), json!({"color": "teal"}), json!({"seed": "  "}), json!({"seed": "x".repeat(65)})] {
        let (status, body) = send(&router, "PUT", url, &owner_token, Some(bad.clone())).await;
        assert!(status == 400 || status == 422, "{bad} -> {status} {body}");
    }
    let (_, detail) = send(&router, "GET", "/api/v1/agents/agent-a", &owner_token, None).await;
    assert_eq!(detail["data"]["profile"]["seed"], "k3f9zq", "{detail}");

    // Nothing set clears it.
    let (status, body) = send(&router, "PUT", url, &owner_token, Some(json!({}))).await;
    assert_eq!(status, 200, "{body}");
    assert!(body["data"].get("profile").is_none(), "{body}");

    runtime.shutdown().await.unwrap();
}
