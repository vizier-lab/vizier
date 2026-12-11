//! Conversations opened with an API key belong to the key's owner.
//!
//! `ana` and `bo` can both use one agent, and each has a key. Requests go through
//! `vizier_http::router`, so the sign-in that decides whose conversation it is is the shipped one.

use std::time::Duration;

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    auth::{AuthMethod, Principal},
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, SessionHistoryContent, VizierRequest, VizierSession},
    storage::{agent::AgentStorage, history::HistoryStorage, user::UserStorage},
    transport::Inbox,
};

const HISTORY: &str = "/agents/helper/channel/ci/topic/t1/history";

struct Env {
    router: Router,
    runtime: VizierRuntime,
    inbox: Inbox,
    ana_key: String,
    bo_key: String,
    ana_token: String,
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "key-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
        .await
        .unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();
    let services = vizier_core::service::Services::new(deps.clone());

    let role = deps
        .storage
        .create_role("member", vec!["agents:view_all".into(), "settings:api_keys".into()], false)
        .await
        .unwrap();
    let mut keys = vec![];
    let mut ids = vec![];
    for name in ["ana", "bo"] {
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        let who: Principal = services.resolve(&user.user_id, AuthMethod::Jwt).await.unwrap();
        let (_, key) = vizier_core::service::api_keys::create_scoped(&services, &who, "ci", None, None)
            .await
            .unwrap();
        keys.push(key);
        ids.push(user.user_id);
    }
    let agent: AgentConfig = serde_json::from_value(json!({
        "name": "Helper", "owner_id": ids[0], "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1s", "heartbeat_interval": "1m"
    }))
    .unwrap();
    deps.storage.create_agent("helper", &agent).await.unwrap();

    let ana_token = vizier_http::auth::AuthService::new(&http)
        .generate_token(&ids[0], "ana", role.permissions.clone())
        .unwrap();
    Env {
        router: vizier_http::router(&runtime, &http),
        inbox: deps.transport.register_agent("helper".into()).await,
        ana_key: format!("ApiKey {}", keys[0]),
        bo_key: format!("ApiKey {}", keys[1]),
        ana_token: format!("Bearer {ana_token}"),
        runtime,
        _dir: dir,
    }
}

impl Env {
    async fn call(&self, auth: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header("authorization", auth)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let reply = self.router.clone().oneshot(request).await.unwrap();
        let status = reply.status().as_u16();
        let bytes = axum::body::to_bytes(reply.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// Sends one chat message and gives back what reached the agent. Nothing answers it: the
    /// agent is this test.
    async fn say(&self, auth: &str, text: &str) -> (VizierSession, VizierRequest) {
        let body = json!({ "channel_id": "ci", "topic_id": "t1", "content": text });
        let (_, received) = tokio::join!(self.call(auth, "POST", "/agents/helper/chat", Some(body)), async {
            tokio::time::timeout(Duration::from_secs(5), self.inbox.recv_request())
                .await
                .expect("the message reaches the agent")
                .expect("the inbox is open")
        });
        (received.session, received.request)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_peoples_keys_never_share_a_conversation() {
    let e = env().await;

    let (anas, asked) = e.say(&e.ana_key, "ana's secret").await;
    e.runtime
        .deps()
        .storage
        .save_session_history(anas.clone(), SessionHistoryContent::Request(asked))
        .await
        .unwrap();

    let (status, own) = e.call(&e.ana_key, "GET", HISTORY, None).await;
    assert_eq!(status, 200);
    assert!(own.to_string().contains("ana's secret"), "a key reads its owner's conversation: {own}");

    let (_, others) = e.call(&e.bo_key, "GET", HISTORY, None).await;
    assert!(!others.to_string().contains("ana's secret"), "bo's key read ana's conversation: {others}");

    let (bos, _) = e.say(&e.bo_key, "hello").await;
    assert_ne!(anas, bos, "bo's key wrote into ana's conversation");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_and_its_owner_are_the_same_person() {
    let e = env().await;

    let (by_key, asked) = e.say(&e.ana_key, "hello").await;
    let (signed_in, _) = e.say(&e.ana_token, "hello").await;

    assert_eq!(asked.user, "ana", "the agent is told who is writing");
    assert_eq!(by_key, signed_in);
}
