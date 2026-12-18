#![cfg(feature = "addon-google-workspace")]
//! The output scan: a failing tool call, a refused push and a stopped pass never leak a token,
//! the client secret, the authorization code, the PKCE verifier or a message body into logs,
//! notifications or API responses.

use std::{
    io::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use tracing_subscriber::fmt::format::FmtSpan;
use vizier_core::{
    addons::google_workspace::{STUB_ENV, client::GoogleClient, gmail},
    config::VizierConfig,
    integrations::{
        access::Caller,
        service::{Actor, NewIntegration},
        kinds::google_workspace::{SCOPE_PUBSUB, SCOPE_GMAIL_COMPOSE, SCOPE_GMAIL_READONLY},
    },
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, AttentionReason, OverlapPolicy, Requester, Trigger},
    server_role::{ServerRole, ServerRoleSet},
    service::oauth as oauth_service,
    storage::{
        agent::AgentStorage, integration::IntegrationStorage, trigger::TriggerStorage,
        user::UserStorage,
    },
};
use vizier_http::auth::AuthService;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const ACCESS: &str = "ACCESS-TOKEN-LEAK-81f0";
const REFRESH: &str = "REFRESH-TOKEN-LEAK-81f0";
const CLIENT_SECRET: &str = "CLIENT-SECRET-LEAK-81f0";
const CODE: &str = "CODE-LEAK-81f0";
const VERIFIER: &str = "VERIFIER-LEAK-81f0";
const BODY_TEXT: &str = "MESSAGE-BODY-LEAK-81f0";
const PUSH_TOKEN: &str = "PUSH-JWT-LEAK-81f0";
const ACCOUNT: &str = "person@example.com";

#[derive(Clone, Default)]
struct Stub {
    token_mode: Arc<Mutex<String>>,
    fail_gmail: Arc<AtomicBool>,
    fail_history: Arc<AtomicBool>,
}

async fn token(State(stub): State<Stub>) -> Response {
    let mode = stub.token_mode.lock().unwrap().clone();
    if mode == "invalid_client" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_client", "error_description": CLIENT_SECRET})),
        )
            .into_response();
    }
    if mode == "invalid_grant" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_grant", "error_description": REFRESH})),
        )
            .into_response();
    }
    Json(json!({
        "access_token": ACCESS,
        "refresh_token": REFRESH,
        "expires_in": 3600,
        "token_type": "Bearer",
        "scope": format!("openid https://www.googleapis.com/auth/userinfo.email {SCOPE_GMAIL_READONLY} {SCOPE_GMAIL_COMPOSE} {SCOPE_PUBSUB}")
    }))
    .into_response()
}

async fn userinfo() -> Json<Value> {
    Json(json!({"email": ACCOUNT}))
}

async fn profile() -> Json<Value> {
    Json(json!({"emailAddress": ACCOUNT, "historyId": "100"}))
}

async fn history(State(stub): State<Stub>) -> Response {
    if stub.fail_history.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({"history": [], "historyId": "100"})).into_response()
}

async fn messages(State(stub): State<Stub>) -> Response {
    if stub.fail_gmail.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({"messages": []})).into_response()
}

async fn certs() -> Json<Value> {
    Json(json!({"keys": []}))
}

async fn watch() -> Json<Value> {
    let expires = vizier_core::time::now().timestamp_millis() + 7 * 24 * 60 * 60 * 1000;
    Json(json!({"historyId": "100", "expiration": expires.to_string()}))
}

async fn stop() -> Json<Value> {
    Json(json!({}))
}

async fn stub() -> (String, Stub) {
    let stub = Stub::default();
    let app = Router::new()
        .route("/oauth2/v3/certs", get(certs))
        .route("/token", post(token))
        .route("/userinfo", get(userinfo))
        .route("/gmail/v1/users/me/profile", get(profile))
        .route("/gmail/v1/users/me/history", get(history))
        .route("/gmail/v1/users/me/messages", get(messages))
        .route("/gmail/v1/users/me/messages/{id}", get(messages))
        .route("/gmail/v1/users/me/watch", post(watch))
        .route("/gmail/v1/users/me/stop", post(stop))
        .with_state(stub.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, stub)
}

fn trigger(id: &str, kind: &str, settings: Value) -> Trigger {
    Trigger {
        id: id.into(),
        agent_id: "agent-a".into(),
        slug: "mail".into(),
        kind: kind.into(),
        title: "Mail".into(),
        instruction: "Summarise it".into(),
        settings,
        requester: Requester::User("alice".into()),
        delivers_to: None,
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
    }
}

async fn http_call(router: &Router, method: &str, path: &str, auth: Option<&str>, body: Option<Value>) -> (u16, Vec<u8>) {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let mut req = Request::builder().method(method).uri(format!("/api/v1{path}"));
    if let Some(auth) = auth {
        req = req.header("authorization", auth);
    }
    let bytes = match body {
        Some(body) => {
            req = req.header("content-type", "application/json");
            body.to_string().into_bytes()
        }
        None => Vec::new(),
    };
    let res = router.clone().oneshot(req.body(Body::from(bytes)).unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let out = axum::body::to_bytes(res.into_body(), 4 << 20).await.unwrap().to_vec();
    (status, out)
}

#[tokio::test(flavor = "multi_thread")]
async fn no_secret_or_body_text_reaches_a_log_a_notification_or_an_api_response() {
    let captured = Captured::default();
    let writer = captured.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_span_events(FmtSpan::FULL)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .try_init()
        .expect("the only subscriber of this binary");

    let (base, stub) = stub().await;
    unsafe { std::env::set_var(STUB_ENV, &base); }
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.base_url = Some("http://127.0.0.1:9999".into());
    config.catalogue.refresh = false;
    config.channels.http.as_mut().unwrap().jwt_secret = "scan-secret".into();
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        roles: ServerRoleSet::only(ServerRole::Worker),
        ..Default::default()
    })
    .await
    .unwrap();
    let deps = runtime.deps().clone();
    let http_cfg = deps.config.channels.http.clone().unwrap();
    let storage = deps.storage.clone();
    let role = storage
        .create_role(
            "managers",
            vec!["agents:public_webhooks".into(), "agents:integrations".into()],
            false,
        )
        .await
        .unwrap();
    let alice = storage.create_user("alice", "", &role.role_id).await.unwrap();
    let cfg: AgentConfig = serde_json::from_value(json!({
        "name": "Plug", "owner_id": alice.user_id, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap();
    storage.create_agent("agent-a", &cfg).await.unwrap();

    let actor = Actor::Person(Caller { user_id: &alice.user_id, is_system: false, permissions: &role.permissions });
    let agent = storage.get_agent("agent-a").await.unwrap().unwrap();
    let created = vizier_core::integrations::service::create(
        &deps,
        &actor,
        "agent-a",
        &agent,
        NewIntegration {
            kind: "google_workspace".into(),
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid",
                "client_secret": CLIENT_SECRET,
                "gmail": true,
                "calendar": false,
                "drive": false,
                "pubsub_pull": true,
                "granted_scopes": [
                    "openid",
                    "https://www.googleapis.com/auth/userinfo.email",
                    SCOPE_GMAIL_READONLY,
                    SCOPE_GMAIL_COMPOSE,
                    SCOPE_PUBSUB
                ]
            }),
            enabled: true,
        },
    )
    .await
    .unwrap();
    let integration_id = created.id.clone();

    // A failed OAuth exchange with a bad client: one attention notice and no provider text.
    *stub.token_mode.lock().unwrap() = "invalid_client".into();
    let caller = Caller { user_id: &alice.user_id, is_system: false, permissions: &role.permissions };
    let started = oauth_service::start(
        &deps,
        caller,
        "agent-a",
        &integration_id,
        Some("server"),
        Some("http://127.0.0.1:9999"),
    )
    .await
    .unwrap();
    let state = url::Url::parse(&started.authorize_url)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .unwrap();
    let outcome = oauth_service::complete(&deps, Some(&state), Some(CODE), None).await;
    assert!(matches!(outcome, oauth_service::OAuthOutcome::Retry));
    let stored = storage.get_integration(&integration_id).await.unwrap().unwrap();
    assert_eq!(stored.attention.as_deref(), Some("client_rejected"));

    // A failing tool call: fixed error text, no token or body in the result.
    storage.set_integration_attention(&integration_id, None).await.unwrap();
    deps.token_cache.put(&integration_id, ACCESS, vizier_core::time::now() + chrono::Duration::seconds(300));
    stub.fail_gmail.store(true, Ordering::SeqCst);
    let client = GoogleClient::new(deps.clone(), stored.clone());
    let failed = gmail::search(&client, "from:acme", Some(5), false).await;
    let tool_response = match failed {
        Ok(_) => panic!("the stub refuses the search"),
        Err(error) => error.to_string(),
    };
    assert!(tool_response.contains("Google could not be reached"), "{tool_response}");
    stub.fail_gmail.store(false, Ordering::SeqCst);

    // A refused push at the public hook route.
    let push_trigger = trigger(
        "trg_gmail",
        "google_workspace_gmail",
        json!({
            "label_ids": ["INBOX"],
            "delivery": "push",
            "pubsub_topic": "projects/p/topics/gmail",
            "subscription": "projects/p/subscriptions/gmail",
            "push_service_account": "gmail-api-push@system.gserviceaccount.com",
            "push_audience": "https://vizier.test/api/v1/hooks/trg_gmail",
            "poll_interval_secs": 60
        }),
    );
    storage.create_trigger(&push_trigger).await.unwrap();
    let router = vizier_http::router(&runtime, &http_cfg);
    let (status, refused_body) = http_call(
        &router,
        "POST",
        "/hooks/trg_gmail",
        Some(&format!("Bearer {PUSH_TOKEN}")),
        Some(json!({"message": {"data": "e30", "messageId": "1"}, "body": BODY_TEXT})),
    )
    .await;
    assert_eq!(status, 404);

    // A failed pass whose refresh is refused: attention, trigger notice, trigger API response.
    let mut poll_trigger = trigger(
        "trg_poll",
        "google_workspace_gmail",
        json!({
            "label_ids": ["INBOX"],
            "delivery": "poll",
            "poll_interval_secs": 60
        }),
    );
    poll_trigger.slug = "pollmail".into();
    storage.create_trigger(&poll_trigger).await.unwrap();
    storage
        .save_source_state(
            "trg_poll",
            &vizier_core::schema::trigger::SourceRecord {
                state: Some(json!({"history_id": "100"})),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    storage.set_integration_attention(&integration_id, None).await.unwrap();
    deps.token_cache.drop(&integration_id);
    *stub.token_mode.lock().unwrap() = "invalid_grant".into();
    let _ = vizier_core::addons::google_workspace::trigger::source::poll_pass(&deps, &poll_trigger).await;

    let auth = AuthService::new(&http_cfg);
    let token = auth
        .generate_token(&alice.user_id, &alice.username, role.permissions.clone())
        .unwrap();
    let (status, listed) = http_call(
        &router,
        "GET",
        "/agents/agent-a/triggers",
        Some(&format!("Bearer {token}")),
        None,
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&listed));

    // Reconnect: a successful callback records the connected notice.
    *stub.token_mode.lock().unwrap() = "ok".into();
    let caller = Caller { user_id: &alice.user_id, is_system: false, permissions: &role.permissions };
    let started = oauth_service::start(
        &deps,
        caller,
        "agent-a",
        &integration_id,
        Some("server"),
        Some("http://127.0.0.1:9999"),
    )
    .await
    .unwrap();
    let state = url::Url::parse(&started.authorize_url)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .unwrap();
    let outcome = oauth_service::complete(&deps, Some(&state), Some(CODE), None).await;
    assert!(matches!(outcome, oauth_service::OAuthOutcome::Done { .. }));

    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let logs = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(!logs.is_empty());
    runtime.shutdown().await.unwrap();

    // The three notifications: needs attention, connected, and the trigger that needs a person.
    let notifications: Vec<(String, String)> = {
        let conn = deps.sql.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT agent_id, summary FROM notification ORDER BY id")
            .unwrap();
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect();
        rows
    };
    let summaries: Vec<String> = notifications.iter().map(|(_, s)| s.clone()).collect();
    assert!(
        notifications.iter().any(|(agent, s)| agent == "agent-a"
            && s.contains("Google Workspace")
            && s.contains(AttentionReason::ClientRejected.message())),
        "{summaries:?}"
    );
    assert!(
        notifications.iter().any(|(agent, s)| agent == "agent-a"
            && s.contains("Google Workspace is connected.")),
        "{summaries:?}"
    );
    assert!(
        notifications.iter().any(|(agent, s)| agent == "agent-a"
            && s.contains("Google Workspace")
            && s.contains("stopped")
            && s.contains(AttentionReason::InvalidGrant.message())),
        "{summaries:?}"
    );
    // The public list response carries the fixed error, not a token or a body.
    let listed_text = String::from_utf8_lossy(&listed).into_owned();
    assert!(listed_text.contains("The Google connection needs attention"), "{listed_text}");

    let mut everything = String::new();
    everything.push_str(&logs);
    everything.push_str(&listed_text);
    everything.push_str(&String::from_utf8_lossy(&refused_body));
    everything.push_str(&tool_response);
    for (_, summary) in &notifications {
        everything.push_str(summary);
    }
    assert!(!everything.contains(BODY_TEXT), "message body leaked");
    for secret in [ACCESS, REFRESH, CLIENT_SECRET, CODE, VERIFIER, PUSH_TOKEN] {
        assert!(!everything.contains(secret), "secret leaked: {secret}");
    }
    unsafe { std::env::remove_var(STUB_ENV); }
}
