//! Home's lists over the real router: what waits for whom, and what is refused.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    questions::QuestionSetRecord,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::AgentConfig,
    storage::{agent::AgentStorage, question::QuestionStorage, user::UserStorage},
};
use vizier_http::auth::AuthService;

fn agent(owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "Talos", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

fn question_set(id: &str, channel: Value, topic: Option<&str>) -> QuestionSetRecord {
    serde_json::from_value(json!({
        "set_id": id, "short_id": id, "session": ["talos", channel, topic], "state": "pending",
        "set": {"questions": [{"id": "folder", "prompt": "Which folder should I use?", "type": "text"}]},
        "created_at": "2026-12-12T09:14:00+07:00"
    }))
    .unwrap()
}

async fn get(router: &axum::Router, uri: &str, token: Option<&str>) -> (u16, Value) {
    let mut req = Request::builder().method("GET").uri(uri);
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let res = router.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn waiting_lists_only_the_persons_own_web_questions() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "overview-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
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

    storage.create_question_set(&question_set("mine", json!({"HTTP": ["alice", "vizier-webui"]}), Some("k3x9"))).await.unwrap();
    storage.create_question_set(&question_set("theirs", json!({"HTTP": ["carol", "vizier-webui"]}), Some("c1"))).await.unwrap();
    storage.create_question_set(&question_set("telegram", json!({"TelegramChannel": -9}), None)).await.unwrap();

    let (status, body) = get(&router, "/api/v1/overview/waiting", Some(&alice_token)).await;
    assert_eq!(status, 200, "{body}");
    let items = body["data"].as_array().expect("a list");
    assert_eq!(items.len(), 1, "only alice's own web question: {body}");
    assert_eq!(items[0]["kind"], "question");
    assert_eq!(items[0]["title"], "Which folder should I use?");
    assert_eq!(items[0]["href"], "/talos/chat/k3x9");

    // Carol can't see the agent, so her question on it is not hers to answer from Home either.
    let (_, body) = get(&router, "/api/v1/overview/waiting", Some(&carol_token)).await;
    assert_eq!(body["data"], json!([]), "{body}");

    let (status, body) = get(&router, "/api/v1/overview/recent?limit=5", Some(&alice_token)).await;
    assert_eq!(status, 200, "{body}");
    assert!(body["data"].is_array(), "{body}");

    let (_, body) = get(&router, "/api/v1/overview/activity?all=false", Some(&alice_token)).await;
    assert!(body["data"]["all"].is_null(), "{body}");

    for uri in ["/api/v1/overview/waiting", "/api/v1/overview/recent"] {
        assert_eq!(get(&router, uri, None).await.0, 401, "{uri} needs a session");
    }
}
