//! The rail arrangement over the real router: whose it is, what it answers, what it refuses.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    storage::user::UserStorage,
};
use vizier_http::auth::AuthService;

const URL: &str = "/api/v1/auth/users/me/rail";

async fn send(router: &axum::Router, method: &str, token: Option<&str>, body: Option<Value>) -> (u16, Value) {
    let mut req = Request::builder().method(method).uri(URL);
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

#[tokio::test]
async fn the_rail_is_saved_per_person_and_refuses_what_is_malformed() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "rail-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);

    let role = storage.create_role("member", vec![], false).await.unwrap();
    let alice = storage.create_user("alice", "", &role.role_id).await.unwrap();
    let bob = storage.create_user("bob", "", &role.role_id).await.unwrap();
    let alice_token = auth.generate_token(&alice.user_id, "alice", vec![]).unwrap();
    let bob_token = auth.generate_token(&bob.user_id, "bob", vec![]).unwrap();
    let (alice_token, bob_token) = (Some(alice_token.as_str()), Some(bob_token.as_str()));

    // Nothing saved reads null; no session is refused.
    let (status, body) = send(&router, "GET", alice_token, None).await;
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["arrangement"].is_null(), "{body}");
    assert_eq!(send(&router, "GET", None, None).await.0, 401);
    assert_eq!(send(&router, "PUT", None, Some(json!({"agents": []}))).await.0, 401);

    // Agents only, then apps only: the section left out is kept.
    let agents = json!([
        {"type": "tile", "id": "shen"},
        {"type": "folder", "id": "f_1", "tiles": ["nancy", "orion"]}
    ]);
    let (status, body) = send(&router, "PUT", alice_token, Some(json!({"agents": agents}))).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["arrangement"]["agents"], agents, "{body}");
    assert_eq!(body["data"]["arrangement"]["apps"], json!([]), "{body}");
    let apps = json!([{"type": "tile", "id": "notes"}]);
    let (_, body) = send(&router, "PUT", alice_token, Some(json!({"apps": apps}))).await;
    assert_eq!(body["data"]["arrangement"]["agents"], agents, "{body}");
    assert_eq!(body["data"]["arrangement"]["apps"], apps, "{body}");
    let (_, body) = send(&router, "GET", alice_token, None).await;
    assert_eq!(body["data"]["arrangement"]["apps"], apps, "{body}");

    // The same body twice leaves the same arrangement.
    let (_, again) = send(&router, "PUT", alice_token, Some(json!({"apps": apps}))).await;
    assert_eq!(again["data"]["arrangement"]["apps"], apps);

    // Bob never sees alice's.
    let (_, body) = send(&router, "GET", bob_token, None).await;
    assert!(body["data"]["arrangement"].is_null(), "{body}");

    // A body naming no section.
    let (status, body) = send(&router, "PUT", alice_token, Some(json!({}))).await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["code"], "rail_empty_update", "{body}");

    // Malformed arrangements store nothing.
    let too_many: Vec<Value> = (0..1001).map(|i| json!({"type": "tile", "id": format!("t{i}")})).collect();
    for bad in [
        json!({"agents": [{"type": "folder", "id": "f_1", "tiles": []}]}),
        json!({"agents": [{"type": "tile", "id": "a"}, {"type": "tile", "id": "a"}]}),
        json!({"agents": [{"type": "tile", "id": "a"}, {"type": "folder", "id": "f_1", "tiles": ["a"]}]}),
        json!({"agents": [{"type": "tile", "id": "x".repeat(129)}]}),
        json!({"agents": [{"type": "folder", "id": "f 1", "tiles": ["a"]}]}),
        json!({"agents": too_many}),
    ] {
        let (status, body) = send(&router, "PUT", alice_token, Some(bad.clone())).await;
        assert_eq!(status, 422, "{bad} -> {body}");
        assert_eq!(body["code"], "rail_invalid", "{body}");
    }
    let (_, body) = send(&router, "GET", alice_token, None).await;
    assert_eq!(body["data"]["arrangement"]["agents"], agents, "nothing malformed was stored: {body}");

    // An empty section is valid and empties it.
    let (_, body) = send(&router, "PUT", alice_token, Some(json!({"agents": []}))).await;
    assert_eq!(body["data"]["arrangement"]["agents"], json!([]));
    assert_eq!(body["data"]["arrangement"]["apps"], apps);

    runtime.shutdown().await.unwrap();
}
