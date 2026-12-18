//! Triggers over the real router: permissions on the
//! management routes, the secret shown once, and the public webhook address.
//!
//! `alice` owns `agent-a` and may manage its triggers and open public webhooks; `bob` may only see
//! the agent; `root` is the system role. Requests go through `vizier_http::router`.

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::AgentConfig,
    storage::{agent::AgentStorage, trigger::TriggerStorage, user::UserStorage},
};
use vizier_http::auth::AuthService;

struct Env {
    router: Router,
    runtime: VizierRuntime,
    alice: String,
    bob: String,
    _dir: tempfile::TempDir,
}

fn agent(owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "A", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "triggers-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);
    let manager = storage
        .create_role(
            "manager",
            vec![
                "agents:public_webhooks".into(),
            ],
            false,
        )
        .await
        .unwrap();
    let viewer = storage.create_role("viewer", vec![], false).await.unwrap();
    let alice = storage.create_user("alice", "", &manager.role_id).await.unwrap();
    let bob = storage.create_user("bob", "", &viewer.role_id).await.unwrap();
    // bob is a Chat sharee: he sees the agent and none of its triggers.
    let mut config = agent(&alice.user_id);
    config.shared_to = vec![vizier_core::schema::Share::new(bob.user_id.clone(), vizier_core::schema::Preset::Chat)];
    storage.create_agent("agent-a", &config).await.unwrap();
    let token = |user: &vizier_core::storage::user::User, perms: Vec<String>| {
        auth.generate_token(&user.user_id, &user.username, perms).unwrap()
    };
    Env {
        router: vizier_http::router(&runtime, &http_cfg),
        alice: token(&alice, manager.permissions.clone()),
        bob: token(&bob, viewer.permissions.clone()),
        runtime,
        _dir: dir,
    }
}

async fn call(router: &Router, method: &str, path: &str, auth: Option<&str>, body: Option<Value>) -> (u16, Value) {
    let mut req = Request::builder().method(method).uri(format!("/api/v1{path}"));
    if let Some(auth) = auth {
        req = req.header("authorization", auth.to_string());
    }
    let body = match body {
        Some(b) => {
            req = req.header("content-type", "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let res = router.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), 4 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn webhook_body() -> Value {
    json!({
        "slug": "ci", "kind": "webhook", "title": "CI", "instruction": "Tell me about failures",
        "settings": { "filter": ["body.ref=refs/heads/master"] },
    })
}

#[tokio::test]
async fn a_webhook_is_created_by_a_permitted_person_and_its_secret_is_shown_once() {
    let env = env().await;
    let bob = format!("Bearer {}", env.bob);
    let alice = format!("Bearer {}", env.alice);

    let (status, _) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&bob), Some(webhook_body())).await;
    assert_eq!(status, 403, "seeing the agent grants no trigger permission");

    let (status, created) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(webhook_body())).await;
    assert_eq!(status, 201, "{created}");
    let secret = created["data"]["secret"].as_str().expect("the secret, once").to_string();
    let address = created["data"]["trigger"]["address_path"].as_str().unwrap().to_string();

    let (status, read) = call(&env.router, "GET", "/agents/agent-a/triggers/ci", Some(&alice), None).await;
    assert_eq!(status, 200);
    assert!(!read.to_string().contains(&secret), "a read never carries the secret");
    let (status, _) = call(&env.router, "GET", "/agents/agent-a/triggers/ci", Some(&bob), None).await;
    assert_eq!(status, 403);

    // The address: the right secret is accepted, anything else is the same 404.
    let id = address.trim_start_matches("/api/v1/hooks/");
    let push = |auth: Option<String>, body: Value| {
        let router = env.router.clone();
        let path = format!("/hooks/{id}");
        async move { call(&router, "POST", &path, auth.as_deref(), Some(body)).await }
    };
    let (status, accepted) = push(Some(format!("Bearer {secret}")), json!({ "ref": "refs/heads/master" })).await;
    assert_eq!(status, 202, "{accepted}");
    assert_eq!(accepted["data"]["outcome"], json!("accepted"));
    let (status, ignored) = push(Some(format!("Bearer {secret}")), json!({ "ref": "refs/heads/x" })).await;
    assert_eq!((status, ignored["data"]["outcome"].clone()), (202, json!("ignored")));
    let (wrong, wrong_body) = push(Some("Bearer nope".into()), json!({})).await;
    let (unknown, unknown_body) = call(&env.router, "POST", "/hooks/trg_nothere", None, Some(json!({}))).await;
    assert_eq!((wrong, &wrong_body), (unknown, &unknown_body), "a wrong secret looks like an unknown trigger");
    assert_eq!(wrong, 404);

    // The secret may also ride in the address.
    let (status, _) = call(&env.router, "POST", &format!("/hooks/{id}/{secret}"), None, Some(json!({ "ref": "refs/heads/master" }))).await;
    assert_eq!(status, 202);

    let trigger = env.runtime.deps().storage.get_trigger("agent-a", "ci").await.unwrap().unwrap();
    let events = env.runtime.deps().storage.list_trigger_events(&trigger.id, None, 10).await.unwrap();
    assert_eq!(events.len(), 3);
}

#[tokio::test]
async fn a_deactivated_trigger_answers_like_an_unknown_one() {
    let env = env().await;
    let alice = format!("Bearer {}", env.alice);
    let (_, created) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(webhook_body())).await;
    let secret = created["data"]["secret"].as_str().unwrap().to_string();
    let id = created["data"]["trigger"]["id"].as_str().unwrap().to_string();
    let (status, _) = call(&env.router, "PUT", "/agents/agent-a/triggers/ci", Some(&alice), Some(json!({ "is_active": false }))).await;
    assert_eq!(status, 200);
    let (status, _) = call(&env.router, "POST", &format!("/hooks/{id}"), Some(&format!("Bearer {secret}")), Some(json!({}))).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn the_twenty_first_trigger_is_refused_and_settings_are_validated() {
    let env = env().await;
    let alice = format!("Bearer {}", env.alice);
    let mut reserved = webhook_body();
    reserved["slug"] = json!("new");
    let (status, _) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(reserved)).await;
    assert_eq!(status, 400, "`new` is the create page's address");
    let mut bad = webhook_body();
    bad["settings"]["filter"] = json!(["nonsense"]);
    let (status, _) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(bad)).await;
    assert_eq!(status, 400);
    for n in 0..20 {
        let mut body = webhook_body();
        body["slug"] = json!(format!("t{n}"));
        let (status, out) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(body)).await;
        assert_eq!(status, 201, "{out}");
    }
    let mut body = webhook_body();
    body["slug"] = json!("one-too-many");
    let (status, _) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(body)).await;
    assert_eq!(status, 409);
}

/// FR-022: a body too large to read says so only to the trigger's sender.
#[tokio::test]
async fn an_oversized_body_is_refused_as_too_large_only_after_the_secret() {
    let env = env().await;
    let alice = format!("Bearer {}", env.alice);
    let (_, created) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(webhook_body())).await;
    let secret = created["data"]["secret"].as_str().unwrap().to_string();
    let id = created["data"]["trigger"]["id"].as_str().unwrap().to_string();
    for size in [300 * 1024, 600 * 1024] {
        let body = json!({ "text": "x".repeat(size) });
        let path = format!("/hooks/{id}");
        let (wrong, _) = call(&env.router, "POST", &path, Some("Bearer nope"), Some(body.clone())).await;
        assert_eq!(wrong, 404, "{size}");
        let (right, _) = call(&env.router, "POST", &path, Some(&format!("Bearer {secret}")), Some(body)).await;
        assert_eq!(right, 413, "{size}");
    }
}

/// FR-042: triage is saved only with a model, and the events are readable by those who may view.
#[tokio::test]
async fn triage_needs_a_model_and_events_are_for_those_who_may_view() {
    let env = env().await;
    let alice = format!("Bearer {}", env.alice);
    let bob = format!("Bearer {}", env.bob);
    let mut body = webhook_body();
    body["triage"] = json!({ "criteria": "only master", "calls_per_hour": 10 });
    let (status, out) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(body)).await;
    assert_eq!(status, 400, "{out}");

    let (status, created) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(webhook_body())).await;
    assert_eq!(status, 201, "{created}");

    let update = json!({ "triage": { "criteria": "only master", "calls_per_hour": 10 } });
    let (status, _) = call(&env.router, "PUT", "/agents/agent-a/triggers/ci", Some(&alice), Some(update)).await;
    assert_eq!(status, 400, "nor can an edit add triage without a model");

    let secret = created["data"]["secret"].as_str().unwrap();
    let id = created["data"]["trigger"]["id"].as_str().unwrap();
    call(&env.router, "POST", &format!("/hooks/{id}"), Some(&format!("Bearer {secret}")), Some(json!({ "ref": "x" }))).await;
    let path = "/agents/agent-a/triggers/ci/events";
    let (status, events) = call(&env.router, "GET", path, Some(&alice), None).await;
    assert_eq!(status, 200, "{events}");
    assert!(events.to_string().contains("ignored"), "{events}");
    let (status, _) = call(&env.router, "GET", path, Some(&bob), None).await;
    assert_eq!(status, 403);
}

/// What the Triggers page reads: each trigger's latest run and runs this hour, and the agent's
/// triggers in numbers, for those who may view them only.
#[tokio::test]
async fn the_list_says_what_ran_lately_and_what_waits_for_a_person() {
    use vizier_core::schema::{EventStatus, WhenFull};
    use vizier_core::storage::trigger::NewEvent;
    use vizier_core::schema::trigger::SourceRecord;
    let env = env().await;
    let alice = format!("Bearer {}", env.alice);
    let bob = format!("Bearer {}", env.bob);
    let summary = "/agents/agent-a/trigger-summary";
    let (status, empty) = call(&env.router, "GET", summary, Some(&alice), None).await;
    assert_eq!(status, 200, "{empty}");
    assert_eq!(empty["data"], json!({ "total": 0, "active": 0, "needs_person": 0 }));
    let (status, _) = call(&env.router, "GET", summary, Some(&bob), None).await;
    assert_eq!(status, 403);

    let (_, created) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(webhook_body())).await;
    assert_eq!(created["data"]["trigger"]["latest_run"], Value::Null, "{created}");
    assert_eq!(created["data"]["trigger"]["runs_last_hour"], json!(0));
    assert_eq!(created["data"]["trigger"]["needs_person"], json!(false));
    let monitor = json!({
        "slug": "disk", "kind": "monitor", "title": "Disk", "instruction": "Warn me",
        "settings": { "script": "None" },
    });
    let (status, out) = call(&env.router, "POST", "/agents/agent-a/triggers", Some(&alice), Some(monitor)).await;
    assert_eq!(status, 201, "{out}");

    // One run of the webhook, and a monitor whose checks have stopped.
    let storage = env.runtime.deps().storage.clone();
    let ci = storage.get_trigger("agent-a", "ci").await.unwrap().unwrap();
    let now = vizier_core::time::now();
    storage
        .admit_event(NewEvent {
            trigger_id: ci.id.clone(),
            agent_id: ci.agent_id.clone(),
            received_at: now,
            payload: Some(json!({})),
            delivery_id: None,
            status: EventStatus::Waiting,
            reason: None,
            when_full: WhenFull::DropOldest,
            source_state: None,
        })
        .await
        .unwrap();
    let run = storage.start_trigger_run(&ci, now, "key".into()).await.unwrap().expect("a run").run;
    let disk = storage.get_trigger("agent-a", "disk").await.unwrap().unwrap();
    let stopped = SourceRecord { failures: 10, failed_at: Some(now), ..Default::default() };
    storage.save_source_state(&disk.id, &stopped).await.unwrap();

    let (_, listed) = call(&env.router, "GET", "/agents/agent-a/triggers", Some(&alice), None).await;
    let items = listed["data"].as_array().expect("a list");
    let by = |slug: &str| items.iter().find(|t| t["slug"] == json!(slug)).unwrap().clone();
    assert_eq!(by("ci")["latest_run"]["id"], json!(run.id), "{listed}");
    assert_eq!(by("ci")["runs_last_hour"], json!(1));
    assert_eq!(by("ci")["needs_person"], json!(false));
    assert_eq!(by("disk")["needs_person"], json!(true));
    let (_, counted) = call(&env.router, "GET", summary, Some(&alice), None).await;
    assert_eq!(counted["data"], json!({ "total": 2, "active": 1, "needs_person": 1 }));

    // Saving the monitor starts its checks again, so it no longer waits for anyone.
    let update = json!({ "title": "Disk space" });
    let (_, updated) = call(&env.router, "PUT", "/agents/agent-a/triggers/disk", Some(&alice), Some(update)).await;
    assert_eq!(updated["data"]["needs_person"], json!(false), "{updated}");
    let (_, counted) = call(&env.router, "GET", summary, Some(&alice), None).await;
    assert_eq!(counted["data"], json!({ "total": 2, "active": 2, "needs_person": 0 }));
}

#[cfg(feature = "addon-google-workspace")]
mod google_push {
    use std::{
        collections::BTreeMap,
        sync::Mutex,
    };

    use axum::{
        Json, Router,
        routing::{get, post},
    };
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde_json::{Value, json};
    use vizier_core::{
        addons::google_workspace::STUB_ENV,
        config::VizierConfig,
        runtime::{RuntimeOptions, VizierRuntime},
        schema::{Integration, IntegrationFamily, OverlapPolicy, Requester, Trigger},
        server_role::{ServerRole, ServerRoleSet},
        storage::{
            agent::AgentStorage, integration::IntegrationStorage, trigger::TriggerStorage,
            user::UserStorage,
        },
    };

    use super::agent;

    static LOCK: Mutex<()> = Mutex::new(());

    const KID: &str = "test-key-1";
    const N: &str = "sZknVgufZIq2hyVFzQyuBOPNYBu4Zs-qUEBD4agfx5MJ_vXKrmN8-u9VpbCpiPw_b5evpzaH_IVfcGzgZB5CZRiSbt5BNkqnAKj0tWfAq8vX_u6GmcsMGDG4DGrXF4v264CklbqZbUn1ImgbpsrcxtCbEE3y9Y2wDmcinld32HywgHtY9bzPAyJTDhf-5GtwdNjzEJR6zjvaZqDRoZPaiG0J7Pd4GVllnilChHpoFqgBY0yGnY9SGOIsF_ftDPeUJrLILTs0HuhEdNIj2I1Ur0tq3SdeAFBgToLZbDTTqf0FRegC-UlRmlQLBtjo6Z0P3NHTXoRS4HGdJ2rPW-WBxQ";
    const E: &str = "AQAB";
    const AUDIENCE: &str = "https://vizier.test/api/v1/hooks/trg_g1";
    const SERVICE_ACCOUNT: &str = "gmail-api-push@system.gserviceaccount.com";
    const ACCOUNT: &str = "person@example.com";

    fn pem(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../vizier-core/tests/fixtures")
                .join(name),
        )
        .unwrap()
    }

    async fn certs() -> Json<Value> {
        Json(json!({"keys": [{
            "kty": "RSA", "kid": KID, "use": "sig", "alg": "RS256",
            "n": N, "e": E
        }]}))
    }

    async fn token() -> Json<Value> {
        Json(json!({
            "access_token": "stub-access-token",
            "refresh_token": "refresh-secret",
            "expires_in": 3600,
            "token_type": "Bearer",
            "scope": "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose https://www.googleapis.com/auth/pubsub"
        }))
    }

    async fn userinfo() -> Json<Value> {
        Json(json!({"email": ACCOUNT}))
    }

    async fn gmail_profile() -> Json<Value> {
        Json(json!({"emailAddress": ACCOUNT, "historyId": "100"}))
    }

    async fn gmail_history() -> Json<Value> {
        Json(json!({"history": [], "historyId": "100"}))
    }

    async fn gmail_watch() -> Json<Value> {
        let expires = vizier_core::time::now().timestamp_millis() + 7 * 24 * 60 * 60 * 1000;
        Json(json!({"historyId": "100", "expiration": expires.to_string()}))
    }

    async fn gmail_stop() -> Json<Value> {
        Json(json!({}))
    }

    async fn google_stub() -> String {
        let app = Router::new()
            .route("/oauth2/v3/certs", get(certs))
            .route("/token", post(token))
            .route("/userinfo", get(userinfo))
            .route("/gmail/v1/users/me/profile", get(gmail_profile))
            .route("/gmail/v1/users/me/history", get(gmail_history))
            .route("/gmail/v1/users/me/watch", post(gmail_watch))
            .route("/gmail/v1/users/me/stop", post(gmail_stop));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    struct Env {
        router: Router,
        runtime: VizierRuntime,
        trigger_id: String,
        _dir: tempfile::TempDir,
    }

    async fn env() -> Env {
        let base = google_stub().await;
        unsafe { std::env::set_var(STUB_ENV, &base); }
        let dir = tempfile::tempdir().unwrap();
        let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
        config.base_url = Some("http://127.0.0.1:9999".into());
        config.catalogue.refresh = false;
        config.channels.http.as_mut().unwrap().jwt_secret = "google-push-secret".into();
        let runtime = VizierRuntime::start(RuntimeOptions {
            config,
            roles: ServerRoleSet::only(ServerRole::Worker),
            ..Default::default()
        })
        .await
        .unwrap();
        let deps = runtime.deps().clone();
        let http_cfg = deps.config.channels.http.clone().unwrap();
        let role = deps.storage.create_role("viewers", vec![], false).await.unwrap();
        let _owner = deps.storage.create_user("owner", "x", &role.role_id).await.unwrap();
        let agent_config = agent("owner");
        deps.storage.create_agent("agent-a", &agent_config).await.unwrap();
        let integration = Integration {
            id: "g1".into(),
            kind: "google_workspace".into(),
            family: IntegrationFamily::Addon,
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid",
                "client_secret": "client-secret-value",
                "refresh_token": "refresh-secret-value",
                "account": ACCOUNT,
                "gmail": true,
                "calendar": false,
                "drive": false,
                "pubsub_pull": true,
                "granted_scopes": [
                    "openid",
                    "https://www.googleapis.com/auth/userinfo.email",
                    "https://www.googleapis.com/auth/gmail.readonly",
                    "https://www.googleapis.com/auth/gmail.compose",
                    "https://www.googleapis.com/auth/pubsub"
                ]
            }),
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: vizier_core::time::now(),
            updated_at: vizier_core::time::now(),
        };
        deps.storage.save_integration(&integration, Some("agent-a"), &[]).await.unwrap();
        let trigger = Trigger {
            id: "trg_g1".into(),
            agent_id: "agent-a".into(),
            slug: "mail".into(),
            kind: "google_workspace_gmail".into(),
            title: "Mail".into(),
            instruction: "Summarise it".into(),
            settings: json!({
                "label_ids": ["INBOX"],
                "delivery": "push",
                "pubsub_topic": "projects/p/topics/gmail",
                "subscription": "projects/p/subscriptions/gmail",
                "push_service_account": SERVICE_ACCOUNT,
                "push_audience": AUDIENCE,
                "poll_interval_secs": 60
            }),
            requester: Requester::User("owner".into()),
            delivers_to: Some("owner".into()),
            is_active: true,
            awaiting_approval: false,
            needs_attention: None,
            secret_held: false,
            overlap: OverlapPolicy::Wait,
            hourly_limit: Some(20),
            cooldown_secs: 0,
            triage: None,
            summary_hours: None,
            last_summary_at: None,
            created_at: vizier_core::time::now(),
            last_fired_at: None,
        };
        deps.storage.create_trigger(&trigger).await.unwrap();
        let router = vizier_http::router(&runtime, &http_cfg);
        Env { router, runtime, trigger_id: trigger.id, _dir: dir }
    }

    fn claims(iat: i64, exp: i64, aud: &str, iss: &str, email: &str) -> Value {
        json!({
            "iss": iss,
            "aud": aud,
            "email": email,
            "email_verified": true,
            "iat": iat,
            "exp": exp,
            "sub": "1234567890"
        })
    }

    fn sign_with(claims: &Value, key: &str) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(KID.into());
        encode(&header, claims, &EncodingKey::from_rsa_pem(&pem(key)).unwrap()).unwrap()
    }

    fn fresh_token() -> String {
        let now = vizier_core::time::now().timestamp();
        sign_with(
            &claims(now, now + 3600, AUDIENCE, "https://accounts.google.com", SERVICE_ACCOUNT),
            "google_test_key.pem",
        )
    }

    fn push_body() -> Value {
        let notification = json!({"emailAddress": ACCOUNT, "historyId": "101"}).to_string();
        json!({
            "message": {
                "data": STANDARD.encode(notification.as_bytes()),
                "messageId": "1353",
                "publishTime": "2026-12-12T08:31:02.114Z"
            },
            "subscription": "projects/p/subscriptions/gmail"
        })
    }

    type FullResponse = (u16, BTreeMap<String, String>, Vec<u8>, Value);

    async fn send(
        router: &Router,
        path: &str,
        auth: Option<&str>,
        body: Option<Value>,
    ) -> FullResponse {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;
        let mut req = Request::builder().method("POST").uri(format!("/api/v1{path}"));
        if let Some(auth) = auth {
            req = req.header("authorization", auth.to_string());
        }
        let body_bytes = match body {
            Some(body) => {
                req = req.header("content-type", "application/json");
                body.to_string().into_bytes()
            }
            None => Vec::new(),
        };
        let res = router
            .clone()
            .oneshot(req.body(Body::from(body_bytes)).unwrap())
            .await
            .unwrap();
        let status = res.status().as_u16();
        let headers: BTreeMap<String, String> = res
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_string(), v.to_str().ok()?.to_string())))
            .collect();
        let bytes = axum::body::to_bytes(res.into_body(), 4 << 20).await.unwrap().to_vec();
        let parsed = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, headers, bytes, parsed)
    }

    async fn push(env: &Env, token: &str) -> FullResponse {
        send(
            &env.router,
            &format!("/hooks/{}", env.trigger_id),
            Some(&format!("Bearer {token}")),
            Some(push_body()),
        )
        .await
    }

    async fn unknown_hook(env: &Env) -> FullResponse {
        send(&env.router, "/hooks/trg_nothere", None, Some(push_body())).await
    }

    async fn events(env: &Env) -> usize {
        env.runtime
            .deps()
            .storage
            .list_trigger_events(&env.trigger_id, None, 100)
            .await
            .unwrap()
            .len()
    }

    #[tokio::test]
    async fn every_bad_claim_is_the_identical_404_as_an_unknown_hook_and_records_nothing() {
        let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let env = env().await;
        // Warm the key cache: with no cached keys the first push fails closed.
        let (first, _, _, _) = push(&env, &fresh_token()).await;
        assert_eq!(first, 404);
        let (second, _, _, body) = push(&env, &fresh_token()).await;
        assert_eq!(second, 202, "{body}");
        assert_eq!(body["data"]["outcome"], json!("ignored"));
        let before = events(&env).await;
        assert_eq!(before, 1);

        let now = vizier_core::time::now().timestamp();
        let wrong_audience = sign_with(
            &claims(now, now + 3600, "https://other.test/api/v1/hooks/x", "https://accounts.google.com", SERVICE_ACCOUNT),
            "google_test_key.pem",
        );
        let wrong_issuer = sign_with(
            &claims(now, now + 3600, AUDIENCE, "https://evil.example", SERVICE_ACCOUNT),
            "google_test_key.pem",
        );
        let wrong_key = sign_with(
            &claims(now, now + 3600, AUDIENCE, "https://accounts.google.com", SERVICE_ACCOUNT),
            "google_test_key_2.pem",
        );
        let wrong_account = sign_with(
            &claims(now, now + 3600, AUDIENCE, "https://accounts.google.com", "other@system.gserviceaccount.com"),
            "google_test_key.pem",
        );
        let unknown = unknown_hook(&env).await;
        assert_eq!(unknown.0, 404);
        for (name, token) in [
            ("audience", wrong_audience),
            ("issuer", wrong_issuer),
            ("signature", wrong_key),
            ("service account", wrong_account),
        ] {
            let response = push(&env, &token).await;
            assert_eq!(response.0, 404, "{name}");
            assert_eq!(response.1, unknown.1, "{name}: headers");
            assert_eq!(response.2, unknown.2, "{name}: body");
            assert_eq!(events(&env).await, before, "{name}: no delivery row");
        }
        unsafe { std::env::remove_var(STUB_ENV); }
    }

    #[tokio::test]
    async fn no_cached_keys_rejects_once_then_accepts_and_expired_or_stale_tokens_are_404() {
        let _guard = LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let env = env().await;
        // Worker role runs no source, so nothing has fetched the keys at boot.
        let (status, _, _, _) = push(&env, &fresh_token()).await;
        assert_eq!(status, 404);
        let (status, _, _, body) = push(&env, &fresh_token()).await;
        assert_eq!(status, 202, "{body}");

        let now = vizier_core::time::now().timestamp();
        let expired = sign_with(
            &claims(now - 7200, now - 3600, AUDIENCE, "https://accounts.google.com", SERVICE_ACCOUNT),
            "google_test_key.pem",
        );
        let stale = sign_with(
            &claims(now - 61 * 60, now + 3600, AUDIENCE, "https://accounts.google.com", SERVICE_ACCOUNT),
            "google_test_key.pem",
        );
        let fresh_iat = sign_with(
            &claims(now - 59 * 60, now + 3600, AUDIENCE, "https://accounts.google.com", SERVICE_ACCOUNT),
            "google_test_key.pem",
        );
        let unknown = unknown_hook(&env).await;
        let before = events(&env).await;
        let (status, headers, bytes, _) = push(&env, &expired).await;
        assert_eq!(status, 404);
        assert_eq!(headers, unknown.1);
        assert_eq!(bytes, unknown.2);
        let (status, _, _, _) = push(&env, &stale).await;
        assert_eq!(status, 404, "61 minutes old iat refused");
        assert_eq!(events(&env).await, before);
        let (status, _, _, body) = push(&env, &fresh_iat).await;
        assert_eq!(status, 202, "59 minutes old iat accepted: {body}");
        unsafe { std::env::remove_var(STUB_ENV); }
    }
}
