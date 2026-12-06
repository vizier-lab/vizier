//! Agent sharing over the real router (spec 074): a share stored before shares carried grants
//! (a bare user id) reads as Chat, and the next save writes every share in the current form.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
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
async fn a_bare_id_share_reads_as_chat_and_the_next_save_writes_the_new_form() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "agent-sharing-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);

    let role = storage.create_role("member", vec![], false).await.unwrap();
    let owner = storage.create_user("owner", "", &role.role_id).await.unwrap();
    let bob = storage.create_user("bob", "", &role.role_id).await.unwrap();
    let carol = storage.create_user("carol", "", &role.role_id).await.unwrap();
    let token = auth.generate_token(&owner.user_id, "owner", vec![]).unwrap();
    let bob_token = auth.generate_token(&bob.user_id, "bob", vec![]).unwrap();
    storage.create_agent("agent-a", &agent(&owner.user_id)).await.unwrap();

    // Write the share as an older release did: a bare user id in the stored config.
    let stored = |runtime: &VizierRuntime| -> Value {
        let conn = runtime.deps().sql.lock().unwrap();
        let data: String = conn
            .query_row("SELECT data FROM agent_config WHERE agent_id = 'agent-a'", (), |row| row.get(0))
            .unwrap();
        serde_json::from_str(&data).unwrap()
    };
    let mut old = stored(&runtime);
    old["shared_to"] = json!([bob.user_id]);
    {
        let conn = runtime.deps().sql.lock().unwrap();
        conn.execute(
            "UPDATE agent_config SET data = ?1 WHERE agent_id = 'agent-a'",
            vizier_core::sql_params![old.to_string()],
        )
        .unwrap();
    }

    let (status, body) = send(&router, "GET", "/api/v1/agents/agent-a/sharing", &token, None).await;
    assert_eq!(status, 200, "{body}");
    let shares = &body["data"]["shares"];
    assert_eq!(shares[0]["user_id"], json!(bob.user_id), "{body}");
    assert_eq!(shares[0]["preset"], "chat", "{body}");
    assert_eq!(body["data"]["shared_to"], json!([bob.user_id]), "{body}");

    // Bob sees the agent at the Chat level, as every share did before it carried grants.
    let (_, list) = send(&router, "GET", "/api/v1/agents", &bob_token, None).await;
    let level = list["data"].as_array().unwrap().iter().find(|a| a["agent_id"] == "agent-a").map(|a| a["access"]["level"].clone());
    assert_eq!(level, Some(json!("chat")), "{list}");

    // The next save rewrites the old entry in the current form beside the new one.
    let (status, body) = send(
        &router,
        "PATCH",
        "/api/v1/agents/agent-a/sharing",
        &token,
        Some(json!({ "set": [{ "user_id": carol.user_id, "preset": "collaborator" }] })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        stored(&runtime)["shared_to"],
        json!([
            { "user_id": bob.user_id, "grants": ["chat"] },
            { "user_id": carol.user_id, "grants": ["chat", "memory:read", "artifacts:read", "tasks:read"] },
        ])
    );
}
