//! The Learning page over the real router: its shape, who may read it, and what it refuses.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, VizierSession, learning::LearningEntry},
    storage::{
        agent::AgentStorage,
        learning::{Finished, LearningStorage},
        user::UserStorage,
    },
};
use vizier_http::auth::AuthService;

fn agent(owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "Talos", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1, "dream_enabled": true,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

async fn call(router: &axum::Router, method: &str, uri: &str, token: &str) -> (u16, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn learning_is_read_by_the_owner_and_nobody_edits_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "learning-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
        .await
        .unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);

    let role = storage.create_role("member", vec![], false).await.unwrap();
    let alice = storage.create_user("alice", "", &role.role_id).await.unwrap();
    let carol = storage.create_user("carol", "", &role.role_id).await.unwrap();
    let alice_token = auth.generate_token(&alice.user_id, "alice", vec![]).unwrap();
    let carol_token = auth.generate_token(&carol.user_id, "carol", vec![]).unwrap();
    storage.create_agent("talos", &agent(&alice.user_id)).await.unwrap();

    let base = "/api/v1/agents/talos";
    let (status, body) = call(&router, "POST", &format!("{base}/dream/trigger"), &alice_token).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["message"], "There is nothing new to review", "{body}");

    let session: VizierSession = serde_json::from_value(json!([
        "talos", {"HTTP": ["alice", "vizier-webui"]}, "k3x9"
    ]))
    .unwrap();
    let now = vizier_core::time::now();
    storage.learning_make_due(&session, now).await.unwrap();
    storage.learning_claim(&session, now).await.unwrap().unwrap();
    let entry = LearningEntry {
        id: "r1".into(),
        agent_id: "talos".into(),
        session: session.clone(),
        learned: vec!["Deploys are on Tuesdays".into()],
        noticed: vec![],
        created_at: now,
        reviewed_by: None,
        reviewed_at: None,
    };
    let finished = Finished {
        reflected_seq: 1,
        entry: Some(entry),
        more_left: false,
    };
    storage.learning_finish(&session, finished, now).await.unwrap();

    let (status, body) = call(&router, "GET", &format!("{base}/learning"), &alice_token).await;
    assert_eq!(status, 200, "{body}");
    let item = &body["data"]["items"][0];
    assert_eq!(item["type"], "reflection", "{body}");
    assert_eq!(item["id"], "r1");
    assert_eq!(item["learned"], json!(["Deploys are on Tuesdays"]));
    // The chat has no conversation behind it, so it reads like a deleted one.
    assert_eq!(item["chat"], Value::Null);
    assert_eq!(item["reviewed"], Value::Null);
    assert_eq!(body["data"]["next"], Value::Null);

    let (status, one) = call(&router, "GET", &format!("{base}/learning/r1"), &alice_token).await;
    assert_eq!((status, &one["data"]["id"]), (200, &json!("r1")), "{one}");
    assert_eq!(call(&router, "GET", &format!("{base}/learning/nope"), &alice_token).await.0, 404);
    assert_eq!(call(&router, "GET", &format!("{base}/learning"), &carol_token).await.0, 403);
    for method in ["PUT", "PATCH", "DELETE"] {
        let (status, _) = call(&router, method, &format!("{base}/learning/r1"), &alice_token).await;
        assert_eq!(status, 405, "{method}");
    }

    let (status, body) = call(&router, "GET", &format!("{base}/dream/status"), &alice_token).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["status"], "idle", "{body}");
    assert_eq!(body["data"]["unreviewed"], 1, "{body}");
}
