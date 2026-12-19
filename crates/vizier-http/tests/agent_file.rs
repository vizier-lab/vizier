//! Importing an agent over the real router: the upload, who may send one, and what is refused.

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    access::perm,
    config::{VizierConfig, provider::ProviderId},
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig,
        provider::{ProviderCredentials, ProviderEntry},
    },
    storage::{agent::AgentStorage, provider::ProviderStorage, user::UserStorage},
};
use vizier_http::auth::AuthService;

const BOUNDARY: &str = "vizier-test-boundary";

fn agent(owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "Pele", "owner_id": owner, "system_prompt": "You are Pele.", "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

fn form(file: &[u8], choices: Option<&Value>) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"pele.vz\"\r\nContent-Type: application/zip\r\n\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n");
    if let Some(choices) = choices {
        body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"choices\"\r\n\r\n{choices}\r\n").as_bytes());
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn send(router: &axum::Router, uri: &str, token: &str, body: Option<Vec<u8>>) -> (u16, Vec<u8>) {
    let mut req = Request::builder().uri(uri).header("authorization", format!("Bearer {token}"));
    req = match body {
        Some(_) => req.method("POST").header("content-type", format!("multipart/form-data; boundary={BOUNDARY}")),
        None => req.method("GET"),
    };
    let res = router.clone().oneshot(req.body(body.map(Body::from).unwrap_or_else(Body::empty)).unwrap()).await.unwrap();
    let status = res.status().as_u16();
    (status, axum::body::to_bytes(res.into_body(), 64 << 20).await.unwrap().to_vec())
}

fn json_of(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or(Value::Null)
}

#[tokio::test]
async fn an_exported_agent_is_imported_over_http() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "import-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    // The model is never asked: the address only has to make dummyplug count as connected.
    storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials { base_url: Some("http://127.0.0.1:9/v1".into()), ..Default::default() },
        })
        .await
        .unwrap();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let router = vizier_http::router(&runtime, &http_cfg);

    let maker = storage.create_role("maker", vec![perm::CREATE.into()], false).await.unwrap();
    let member = storage.create_role("member", vec![], false).await.unwrap();
    let alice = storage.create_user("alice", "", &maker.role_id).await.unwrap();
    let carol = storage.create_user("carol", "", &member.role_id).await.unwrap();
    let alice_token = auth.generate_token(&alice.user_id, "alice", vec![]).unwrap();
    let carol_token = auth.generate_token(&carol.user_id, "carol", vec![]).unwrap();
    storage.create_agent("pele", &agent(&alice.user_id)).await.unwrap();

    let (status, file) = send(&router, "/api/v1/agents/pele/export?parts=memories", &alice_token, None).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&file));

    // Refused before the upload is read.
    let (status, _) = send(&router, "/api/v1/agents/import/inspect", &carol_token, Some(form(&file, None))).await;
    assert_eq!(status, 403);

    let (status, body) = send(&router, "/api/v1/agents/import/inspect", &alice_token, Some(form(b"not a zip at all", None))).await;
    let body = json_of(&body);
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["code"], "file_unreadable", "{body}");
    assert!(body["data"]["reason"].is_string(), "{body}");

    let (status, body) = send(&router, "/api/v1/agents/import/inspect", &alice_token, Some(form(&file, None))).await;
    let plan = json_of(&body);
    assert_eq!(status, 200, "{plan}");
    let plan = &plan["data"];
    assert_eq!(plan["agent"]["agent_id"], "pele-2", "a free ID beside the agent it came from: {plan}");
    assert_eq!(plan["model"]["state"], "met", "{plan}");

    let choices = json!({ "agent": plan["agent"], "parts": ["memories"] });
    let (status, body) = send(&router, "/api/v1/agents/import", &alice_token, Some(form(&file, Some(&choices)))).await;
    let saved = json_of(&body);
    assert_eq!(status, 200, "{saved}");
    let imported = storage.get_agent("pele-2").await.unwrap().expect("the import created pele-2");
    assert_eq!(imported.owner_id.as_deref(), Some(alice.user_id.as_str()));
    assert_eq!(imported.system_prompt.as_deref(), Some("You are Pele."));

    let mut taken = plan["agent"].clone();
    taken["agent_id"] = json!("pele");
    let (status, body) = send(&router, "/api/v1/agents/import", &alice_token, Some(form(&file, Some(&json!({ "agent": taken }))))).await;
    let body = json_of(&body);
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "id_taken", "{body}");

    let (status, body) = send(&router, "/api/v1/agents/import", &alice_token, Some(form(&file, None))).await;
    assert_eq!(status, 400, "{}", String::from_utf8_lossy(&body));
}
