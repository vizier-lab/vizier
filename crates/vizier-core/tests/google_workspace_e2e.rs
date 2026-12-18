#![cfg(feature = "addon-google-workspace")]
//! Google Workspace end to end: a stub Google, a real runtime, an account connected through the
//! generic OAuth flow and kept across a restart.

use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::State,
    response::IntoResponse,
    routing::{get, post},
};
use serde_json::json;

use vizier_core::{
    addons::google_workspace,
    config::{VizierConfig, provider::ProviderId},
    dependencies::VizierDependencies,
    integrations::{
        self, IntegrationTools,
        access::Caller,
        kind::AgentToolContext,
        service::{Actor, NewIntegration},
    },
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentCommand, AgentCommandResult, AgentConfig, Integration, IntegrationStatus,
        OverlapPolicy, Requester, SessionHistoryContent, Trigger, TriggerRunState,
        VizierChannelId, VizierRequest, VizierRequestContent, VizierResponseContent, VizierSession,
        provider::{ProviderCredentials, ProviderEntry},
    },
    service::oauth as oauth_service,
    storage::{
        agent::AgentStorage, history::HistoryStorage, integration::IntegrationStorage,
        provider::ProviderStorage, trigger::TriggerStorage, user::UserStorage,
    },
    triggers,
};

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Dummyplug {
    child: Child,
    port: u16,
}

impl Dummyplug {
    fn start() -> Option<Self> {
        Self::start_on(0)
    }

    fn start_on(port: u16) -> Option<Self> {
        let server = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../dummyplug/src/server.mjs");
        let missing = if !server.exists() {
            Some(format!("{} not found", server.display()))
        } else if Command::new("node").arg("--version").output().is_err() {
            Some("node not found".to_string())
        } else {
            None
        };
        if let Some(why) = missing {
            assert!(std::env::var("CI").is_err(), "dummyplug harness can't run: {why}");
            eprintln!("skipping the google harness: {why}");
            return None;
        }
        let mut child = Command::new("node")
            .arg(&server)
            .env("DUMMYPLUG_HOST", "127.0.0.1")
            .env("DUMMYPLUG_PORT", port.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the dummyplug server");
        let port = listening_port(&mut child);
        Some(Self { child, port })
    }

    async fn ready(&self) {
        let url = format!("http://127.0.0.1:{}/healthz", self.port);
        for _ in 0..100 {
            if reqwest::get(&url).await.is_ok_and(|r| r.status().is_success()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("dummyplug did not become healthy at {url}");
    }
}

impl Drop for Dummyplug {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn listening_port(child: &mut Child) -> u16 {
    let stdout = child.stdout.take().expect("dummyplug stdout is piped");
    let mut line = String::new();
    let mut reader = BufReader::new(stdout);
    reader.read_line(&mut line).expect("read dummyplug's first line");
    std::thread::spawn(move || {
        let mut sink = String::new();
        while reader.read_line(&mut sink).is_ok_and(|n| n > 0) {
            sink.clear();
        }
    });
    line.trim()
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("dummyplug did not start listening: {line:?}"))
}

#[derive(Clone, Default)]
struct Stub;

async fn token(State(_stub): State<Stub>) -> impl IntoResponse {
    Json(json!({
        "access_token": "stub-access-token",
        "refresh_token": "refresh-stub-secret",
        "expires_in": 3600,
        "scope": "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose",
        "token_type": "Bearer"
    }))
}

async fn userinfo() -> impl IntoResponse {
    Json(json!({"email": "person@example.com"}))
}

async fn gmail_messages() -> impl IntoResponse {
    Json(json!({"messages": [{"id": "m1", "threadId": "t1"}]}))
}

async fn gmail_message() -> impl IntoResponse {
    Json(json!({
        "id": "m1",
        "threadId": "t1",
        "labelIds": ["INBOX"],
        "snippet": "Supplier says hello",
        "internalDate": "1797064260000",
        "payload": {
            "mimeType": "multipart/mixed",
            "headers": [
                {"name": "From", "value": "Supplier <sales@acme.test>"},
                {"name": "To", "value": "person@example.com"},
                {"name": "Subject", "value": "Invoice 4471"},
                {"name": "Date", "value": "Sat, 12 Dec 2026 08:31:00 +0000"}
            ],
            "parts": [
                {"mimeType": "text/plain", "body": {"data": "U3VwcGxpZXIgc2F5cyBoZWxsbw"}},
                {"mimeType": "application/pdf", "filename": "invoice.pdf",
                 "body": {"size": 12, "attachmentId": "att-1"}}
            ]
        }
    }))
}

async fn stub() -> String {
    let app = Router::new()
        .route("/token", post(token))
        .route("/userinfo", get(userinfo))
        .route("/gmail/v1/users/me/messages", get(gmail_messages))
        .route("/gmail/v1/users/me/messages/{id}", get(gmail_message))
        .with_state(Stub);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

fn agent_config(owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": "Plug", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30m"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1h", "heartbeat_interval": "30m"
    }))
    .unwrap()
}

fn config(dir: &tempfile::TempDir) -> VizierConfig {
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.base_url = Some("http://127.0.0.1:9999".into());
    config.catalogue.refresh = false;
    config
}

fn tool_ctx(deps: &VizierDependencies) -> AgentToolContext {
    AgentToolContext {
        agent_id: "g-agent".into(),
        storage: deps.storage.clone(),
        health: Default::default(),
        file_manager: deps.file_manager.clone(),
        deps: deps.clone(),
    }
}

fn status_of(deps: &VizierDependencies, integration: &Integration) -> IntegrationStatus {
    let kinds = &deps.integration_kinds;
    let ctx = tool_ctx(deps);
    let snapshot = IntegrationTools::build(kinds, std::slice::from_ref(integration), &ctx, None);
    let kind = kinds.get(&integration.kind).unwrap();
    integrations::agent_status(kind.as_ref(), integration, &snapshot, &deps.integration_health)
}

async fn connect(deps: &VizierDependencies, agent_id: &str, integration_id: &str) -> String {
    let caller = Caller { user_id: "owner", is_system: true, permissions: &[] };
    let started = oauth_service::start(
        deps,
        caller,
        agent_id,
        integration_id,
        Some("server"),
        Some("http://127.0.0.1:9999"),
    )
    .await
    .unwrap();
    let url = url::Url::parse(&started.authorize_url).unwrap();
    let state = url
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .unwrap();
    let outcome = oauth_service::complete(deps, Some(&state), Some("code"), None).await;
    assert_eq!(outcome, oauth_service::OAuthOutcome::Done { agent_id: agent_id.into() });
    state
}

#[tokio::test(flavor = "multi_thread")]
async fn the_dummyplug_harness_starts() {
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    assert!(listener.local_addr().unwrap().port() > 0);
    assert!(dummyplug.port > 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn connecting_once_survives_a_restart_and_the_refresh_token_is_not_plaintext() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let base = stub().await;
    unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir);
    let workspace = config.workspace.clone();

    let integration_id;
    {
        let runtime = VizierRuntime::start(RuntimeOptions {
            config: config.clone(),
            roles: vizier_core::server_role::ServerRoleSet::only(
                vizier_core::server_role::ServerRole::Worker,
            ),
            ..Default::default()
        })
        .await
        .unwrap();
        let deps = runtime.deps().clone();
        deps.storage
            .create_agent("g-agent", &agent_config("owner"))
            .await
            .unwrap();
        let actor = Actor::Person(Caller { user_id: "owner", is_system: true, permissions: &[] });
        let agent = deps.storage.get_agent("g-agent").await.unwrap().unwrap();
        let created = integrations::service::create(
            &deps,
            &actor,
            "g-agent",
            &agent,
            NewIntegration {
                kind: "google_workspace".into(),
                name: "Google Workspace".into(),
                settings: json!({
                    "client_id": "cid.apps.googleusercontent.com",
                    "client_secret": "client-secret-stub",
                    "gmail": true,
                    "calendar": false,
                    "drive": false
                }),
                enabled: true,
            },
        )
        .await
        .unwrap();
        integration_id = created.id.clone();
        connect(&deps, "g-agent", &integration_id).await;
        let stored = deps.storage.get_integration(&integration_id).await.unwrap().unwrap();
        assert_eq!(stored.settings["account"], "person@example.com");
        assert_eq!(stored.settings["refresh_token"], "refresh-stub-secret");
        assert!(stored.attention.is_none());
        assert_eq!(status_of(&deps, &stored), IntegrationStatus::Running { tools: None });
        let raw: String = {
            let conn = deps.sql.lock().unwrap();
            conn.query_row(
                "SELECT settings FROM integration WHERE id = ?1",
                vizier_core::storage::sql::params![integration_id.as_str()],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert!(raw.contains("enc:v1:"), "{raw}");
        assert!(!raw.contains("refresh-stub-secret"), "{raw}");
        runtime.shutdown().await.unwrap();
    }

    // A second start on the same directory keeps the grant and needs no new consent.
    let mut config = config;
    config.workspace = workspace;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
        .await
        .unwrap();
    let deps = runtime.deps().clone();
    let stored = deps.storage.get_integration(&integration_id).await.unwrap().unwrap();
    assert_eq!(stored.settings["account"], "person@example.com");
    assert_eq!(stored.settings["refresh_token"], "refresh-stub-secret");
    assert_eq!(status_of(&deps, &stored), IntegrationStatus::Running { tools: None });
    let kind = deps.integration_kinds.get("google_workspace").unwrap();
    assert!(kind.connected(&stored.settings));
    let tools = kind.contribute(&stored, &tool_ctx(&deps)).native.tools;
    assert_eq!(tools.len(), 5);
    runtime.shutdown().await.unwrap();
    unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
}


async fn ask(runtime: &VizierRuntime, session: &VizierSession, text: &str) -> String {
    let transport = runtime.transport();
    let (tx, rx) = transport.reply_channel().await.unwrap();
    let request = VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "owner".into(),
        content: VizierRequestContent::Prompt(text.into()),
        metadata: json!({}),
        ..Default::default()
    };
    transport
        .send_request(session.clone(), request, Some(tx))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(60), async {
        while let Ok(response) = rx.recv_async().await {
            if let VizierResponseContent::Message { content, .. } = response.content {
                return content;
            }
        }
        panic!("no reply");
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_turn_searches_and_reads_mail_fenced_without_attachment_bytes() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let base = stub().await;
    unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir);
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
        .await
        .unwrap();
    let deps = runtime.deps().clone();
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(format!("http://127.0.0.1:{}/v1", dummyplug.port)),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let role = deps
        .storage
        .create_role("viewers", vec!["agents:view_all".into()], false)
        .await
        .unwrap();
    let owner = deps.storage.create_user("owner", "x", &role.role_id).await.unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config(&owner.user_id),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(Duration::from_secs(60), created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    let actor = Actor::Person(Caller { user_id: "owner", is_system: true, permissions: &[] });
    let agent = deps.storage.get_agent("plug").await.unwrap().unwrap();
    let created = integrations::service::create(
        &deps,
        &actor,
        "plug",
        &agent,
        NewIntegration {
            kind: "google_workspace".into(),
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid.apps.googleusercontent.com",
                "client_secret": "client-secret-stub",
                "gmail": true,
                "calendar": false,
                "drive": false
            }),
            enabled: true,
        },
    )
    .await
    .unwrap();
    connect(&deps, "plug", &created.id).await;

    let session = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("owner".into(), "t1".into()),
        None,
    );
    let list_request = json!({
        "tool": "list_tool_functions",
        "arguments": {"category": "google_workspace"}
    })
    .to_string();
    let mut listed = String::new();
    for _ in 0..20 {
        listed = ask(&runtime, &session, &list_request).await;
        if listed.contains("google_workspace_gmail_search") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    for name in [
        "google_workspace_gmail_search",
        "google_workspace_gmail_read_message",
        "google_workspace_gmail_read_thread",
        "google_workspace_gmail_create_draft",
        "google_workspace_gmail_reply_draft",
    ] {
        assert!(listed.contains(name), "google_workspace lists {name}: {listed}");
    }
    assert!(!listed.contains("google_workspace_gmail_send"), "{listed}");

    let python = |code: &str| {
        json!({
            "tool": "execute_python",
            "arguments": {"intent": "gmail", "code": code}
        })
        .to_string()
    };
    let mut search = String::new();
    for _ in 0..20 {
        search = ask(
            &runtime,
            &session,
            &python("google_workspace_gmail_search(query='from:acme')"),
        )
        .await;
        if !search.contains("is not defined") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(!search.contains("is not defined"), "{search}");
    assert!(search.contains("~~~~untrusted-"), "{search}");
    assert!(search.contains("Invoice 4471"), "{search}");

    let read = ask(
        &runtime,
        &session,
        &python("google_workspace_gmail_read_message(message_id='m1')"),
    )
    .await;
    assert!(read.contains("~~~~untrusted-"), "{read}");
    assert!(read.contains("Supplier says hello"), "{read}");
    assert!(read.contains("invoice.pdf"), "{read}");
    assert!(!read.contains("ATTACHMENT-SECRET-BYTES"), "{read}");

    let history = deps
        .storage
        .list_session_history(session.clone(), None, None, None)
        .await
        .unwrap();
    let transcript = serde_json::to_string(&history).unwrap();
    assert!(transcript.contains("~~~~untrusted-"), "fenced in transcript");
    assert!(transcript.contains("Supplier says hello"), "read result in transcript");
    assert!(!transcript.contains("ATTACHMENT-SECRET-BYTES"));
    assert!(history
        .iter()
        .any(|entry| matches!(entry.content, SessionHistoryContent::ToolResult { .. })));
    runtime.shutdown().await.unwrap();
    unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
}

#[derive(Clone)]
struct MailStub {
    state: std::sync::Arc<std::sync::Mutex<MailStubState>>,
}

struct MailStubState {
    current: u64,
    messages: Vec<MailStubMessage>,
    watch_calls: Vec<serde_json::Value>,
}

#[derive(Clone)]
struct MailStubMessage {
    seq: u64,
    id: String,
    subject: String,
    body: String,
}

impl MailStub {
    fn append(&self, id: &str, subject: &str, body: &str) -> u64 {
        let mut state = self.state.lock().unwrap();
        state.current += 1;
        let seq = state.current;
        state.messages.push(MailStubMessage {
            seq,
            id: id.into(),
            subject: subject.into(),
            body: body.into(),
        });
        seq
    }
}

async fn mail_token() -> impl IntoResponse {
    Json(json!({
        "access_token": "stub-access-token",
        "refresh_token": "refresh-stub-secret",
        "expires_in": 3600,
        "scope": "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.compose",
        "token_type": "Bearer"
    }))
}

async fn mail_profile(State(stub): State<MailStub>) -> impl IntoResponse {
    let state = stub.state.lock().unwrap();
    Json(json!({
        "emailAddress": "person@example.com",
        "historyId": state.current.to_string()
    }))
}

async fn mail_history(
    State(stub): State<MailStub>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let state = stub.state.lock().unwrap();
    let start = params
        .get("startHistoryId")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    if params.get("startHistoryId").map(String::as_str) == Some("stale") {
        return (axum::http::StatusCode::NOT_FOUND, Json(json!({}))).into_response();
    }
    let records: Vec<serde_json::Value> = state
        .messages
        .iter()
        .filter(|message| message.seq > start)
        .map(|message| {
            json!({
                "id": message.seq.to_string(),
                "messagesAdded": [{
                    "message": {
                        "id": message.id,
                        "threadId": format!("t-{}", message.id),
                        "labelIds": ["INBOX"]
                    }
                }]
            })
        })
        .collect();
    Json(json!({
        "history": records,
        "historyId": state.current.to_string()
    }))
    .into_response()
}

async fn mail_message(
    State(stub): State<MailStub>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    let state = stub.state.lock().unwrap();
    let Some(message) = state.messages.iter().find(|message| message.id == id) else {
        return (axum::http::StatusCode::NOT_FOUND, Json(json!({}))).into_response();
    };
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(message.body.as_bytes());
    let attachment = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(b"ATTACHMENT-SECRET-BYTES");
    Json(json!({
        "id": message.id,
        "threadId": format!("t-{}", message.id),
        "historyId": message.seq.to_string(),
        "labelIds": ["INBOX"],
        "snippet": format!("snippet for {}", message.subject),
        "internalDate": "1797064260000",
        "payload": {
            "mimeType": "multipart/mixed",
            "headers": [
                {"name": "From", "value": "Supplier <sales@acme.test>"},
                {"name": "To", "value": "person@example.com"},
                {"name": "Subject", "value": message.subject},
                {"name": "Date", "value": "Sat, 12 Dec 2026 08:31:00 +0000"}
            ],
            "parts": [
                {"mimeType": "text/plain", "body": {"data": encoded}},
                {"mimeType": "application/pdf", "filename": "invoice.pdf",
                 "body": {"size": 48213, "data": attachment, "attachmentId": "att-1"}}
            ]
        }
    }))
    .into_response()
}

async fn mail_certs() -> impl IntoResponse {
    Json(json!({"keys": [{
        "kty": "RSA", "kid": "test-key-1", "use": "sig", "alg": "RS256",
        "n": "sZknVgufZIq2hyVFzQyuBOPNYBu4Zs-qUEBD4agfx5MJ_vXKrmN8-u9VpbCpiPw_b5evpzaH_IVfcGzgZB5CZRiSbt5BNkqnAKj0tWfAq8vX_u6GmcsMGDG4DGrXF4v264CklbqZbUn1ImgbpsrcxtCbEE3y9Y2wDmcinld32HywgHtY9bzPAyJTDhf-5GtwdNjzEJR6zjvaZqDRoZPaiG0J7Pd4GVllnilChHpoFqgBY0yGnY9SGOIsF_ftDPeUJrLILTs0HuhEdNIj2I1Ur0tq3SdeAFBgToLZbDTTqf0FRegC-UlRmlQLBtjo6Z0P3NHTXoRS4HGdJ2rPW-WBxQ",
        "e": "AQAB"
    }]}))
}

async fn mail_watch(
    State(stub): State<MailStub>,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    let mut state = stub.state.lock().unwrap();
    state.watch_calls.push(body);
    let expires = vizier_core::time::now().timestamp_millis() + 7 * 24 * 60 * 60 * 1000;
    Json(json!({"historyId": state.current.to_string(), "expiration": expires.to_string()}))
}

async fn mail_stop() -> impl IntoResponse {
    Json(json!({}))
}

async fn mail_stub() -> (String, MailStub) {
    let stub = MailStub {
        state: std::sync::Arc::new(std::sync::Mutex::new(MailStubState {
            current: 100,
            messages: vec![],
            watch_calls: vec![],
        })),
    };
    let app = Router::new()
        .route("/oauth2/v3/certs", get(mail_certs))
        .route("/token", post(mail_token))
        .route("/userinfo", get(userinfo))
        .route("/gmail/v1/users/me/profile", get(mail_profile))
        .route("/gmail/v1/users/me/history", get(mail_history))
        .route("/gmail/v1/users/me/messages/{id}", get(mail_message))
        .route("/gmail/v1/users/me/watch", post(mail_watch))
        .route("/gmail/v1/users/me/stop", post(mail_stop))
        .with_state(stub.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, stub)
}

async fn wait_for_runs(deps: &VizierDependencies, trigger_id: &str, expected: usize) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    loop {
        let runs = deps.storage.list_trigger_runs(trigger_id, None, 10).await.unwrap();
        if runs.len() >= expected
            && runs.iter().all(|run| run.state != TriggerRunState::Running)
        {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "expected {expected} finished run(s), saw {runs:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_message_starts_one_fenced_run_and_a_restart_does_not_repeat_it() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let (base, stub) = mail_stub().await;
    unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir);
    let workspace = config.workspace.clone();
    let trigger_id = "trg_gmail".to_string();

    {
        let runtime = VizierRuntime::start(RuntimeOptions {
            config: config.clone(),
            roles: vizier_core::server_role::ServerRoleSet::only(
                vizier_core::server_role::ServerRole::Worker,
            ),
            ..Default::default()
        })
        .await
        .unwrap();
        let deps = runtime.deps().clone();
        deps.storage
            .upsert_provider(&ProviderEntry {
                id: ProviderId::DUMMYPLUG,
                credentials: ProviderCredentials {
                    base_url: Some(format!("http://127.0.0.1:{}/v1", dummyplug.port)),
                    ..Default::default()
                },
            })
            .await
            .unwrap();
        let role = deps
            .storage
            .create_role("viewers", vec!["agents:view_all".into()], false)
            .await
            .unwrap();
        let owner = deps.storage.create_user("owner", "x", &role.role_id).await.unwrap();
        let (resp, created) = tokio::sync::oneshot::channel();
        runtime
            .transport()
            .send_agent_command(AgentCommand::Create {
                agent_id: "plug".into(),
                config: agent_config(&owner.user_id),
                resp,
            })
            .await
            .unwrap();
        match tokio::time::timeout(Duration::from_secs(60), created).await.unwrap().unwrap() {
            AgentCommandResult::Ok(_) => {}
            AgentCommandResult::Error(e) => panic!("create failed: {e}"),
        }
        let actor = Actor::Person(Caller { user_id: "owner", is_system: true, permissions: &[] });
        let agent = deps.storage.get_agent("plug").await.unwrap().unwrap();
        let created = integrations::service::create(
            &deps,
            &actor,
            "plug",
            &agent,
            NewIntegration {
                kind: "google_workspace".into(),
                name: "Google Workspace".into(),
                settings: json!({
                    "client_id": "cid.apps.googleusercontent.com",
                    "client_secret": "client-secret-stub",
                    "gmail": true,
                    "calendar": false,
                    "drive": false
                }),
                enabled: true,
            },
        )
        .await
        .unwrap();
        connect(&deps, "plug", &created.id).await;

        let trigger = Trigger {
            id: trigger_id.clone(),
            agent_id: "plug".into(),
            slug: "mail".into(),
            kind: "google_workspace_gmail".into(),
            title: "Mail".into(),
            instruction: "Summarise it".into(),
            settings: json!({
                "label_ids": ["INBOX"],
                "include_body": true,
                "delivery": "poll",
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

        google_workspace::trigger::source::poll_pass(&deps, &trigger).await.unwrap();
        assert!(deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap().is_empty());

        stub.append("m1", "Invoice 4471", "Please find the invoice");
        google_workspace::trigger::source::poll_pass(&deps, &trigger).await.unwrap();
        wait_for_runs(&deps, &trigger_id, 1).await;
        let runs = deps.storage.list_trigger_runs(&trigger_id, None, 10).await.unwrap();
        assert_eq!(runs.len(), 1);
        let events = deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap();
        assert_eq!(events.len(), 1);
        let payload = events[0].payload.as_ref().unwrap();
        assert_eq!(payload["message_id"], "m1");
        assert_eq!(payload["from"], "Supplier <sales@acme.test>");
        assert_eq!(payload["to"], "person@example.com");
        assert_eq!(payload["subject"], "Invoice 4471");
        assert_eq!(payload["attachments"], json!([{"name": "invoice.pdf", "size": 48213}]));
        assert!(!payload.to_string().contains("ATTACHMENT-SECRET-BYTES"));
        let history = deps
            .storage
            .list_session_history(triggers::run_session(&runs[0]), None, None, None)
            .await
            .unwrap();
        let transcript = serde_json::to_string(&history).unwrap();
        assert!(transcript.contains("~~~~untrusted-"), "fenced run request");
        assert!(transcript.contains("Invoice 4471"), "header subject in the fenced payload");
        assert!(transcript.contains("sales@acme.test"), "header from in the fenced payload");
        assert!(!transcript.contains("ATTACHMENT-SECRET-BYTES"));
        runtime.shutdown().await.unwrap();
    }

    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        roles: vizier_core::server_role::ServerRoleSet::only(
            vizier_core::server_role::ServerRole::Worker,
        ),
        ..Default::default()
    })
    .await
    .unwrap();
    let deps = runtime.deps().clone();
    let trigger = deps.storage.get_trigger_by_id(&trigger_id).await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    // A pass after the restart sees the stored cursor and fires nothing again.
    google_workspace::trigger::source::poll_pass(&deps, &trigger).await.unwrap();
    assert_eq!(deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap().len(), 1);
    assert_eq!(deps.storage.list_trigger_runs(&trigger_id, None, 10).await.unwrap().len(), 1);

    stub.append("m2", "Second mail", "A second body");
    google_workspace::trigger::source::poll_pass(&deps, &trigger).await.unwrap();
    wait_for_runs(&deps, &trigger_id, 2).await;
    let runs = deps.storage.list_trigger_runs(&trigger_id, None, 10).await.unwrap();
    assert_eq!(runs.len(), 2);
    let events = deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events.iter().filter(|event| event.payload.as_ref().is_some_and(|p| p["message_id"] == "m1")).count(), 1);
    assert_eq!(events.iter().filter(|event| event.payload.as_ref().is_some_and(|p| p["message_id"] == "m2")).count(), 1);
    runtime.shutdown().await.unwrap();
    unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
}

fn signed_push(message_id: &str, audience: &str) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    let pem = std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/google_test_key.pem"),
    )
    .unwrap();
    let now = vizier_core::time::now().timestamp();
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("test-key-1".into());
    let jwt = encode(
        &header,
        &json!({
            "iss": "https://accounts.google.com",
            "aud": audience,
            "email": "gmail-api-push@system.gserviceaccount.com",
            "email_verified": true,
            "iat": now,
            "exp": now + 3600
        }),
        &EncodingKey::from_rsa_pem(&pem).unwrap(),
    )
    .unwrap();
    let notification = json!({"emailAddress": "person@example.com", "historyId": "101"}).to_string();
    serde_json::to_vec(&json!({
        "message": {
            "data": STANDARD.encode(notification.as_bytes()),
            "messageId": message_id,
            "publishTime": "2026-12-12T08:31:02.114Z"
        },
        "subscription": "projects/p/subscriptions/gmail"
    }))
    .map(|body| {
        let header = format!("Bearer {jwt}");
        let body = STANDARD.encode(body);
        format!("{header}\n{body}")
    })
    .unwrap()
}

fn push_request(packed: String, base_url: &str) -> vizier_core::triggers::PushRequest {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let (auth, body) = packed.split_once('\n').unwrap();
    vizier_core::triggers::PushRequest {
        headers: vec![
            ("authorization".into(), auth.to_string()),
            ("content-type".into(), "application/json".into()),
        ],
        body: STANDARD.decode(body).unwrap(),
        path_secret: None,
        received_at: vizier_core::time::now(),
        base_url: Some(base_url.to_string()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_push_runs_within_a_second_replays_duplicate_and_races_a_poll_once() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let (base, stub) = mail_stub().await;
    unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir);
    let base_url = config.base_url.clone().unwrap();
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
        .await
        .unwrap();
    let deps = runtime.deps().clone();
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(format!("http://127.0.0.1:{}/v1", dummyplug.port)),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let role = deps
        .storage
        .create_role("viewers", vec!["agents:view_all".into()], false)
        .await
        .unwrap();
    let owner = deps.storage.create_user("owner", "x", &role.role_id).await.unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config(&owner.user_id),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(Duration::from_secs(60), created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    let actor = Actor::Person(Caller { user_id: "owner", is_system: true, permissions: &[] });
    let agent = deps.storage.get_agent("plug").await.unwrap().unwrap();
    let created = integrations::service::create(
        &deps,
        &actor,
        "plug",
        &agent,
        NewIntegration {
            kind: "google_workspace".into(),
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid.apps.googleusercontent.com",
                "client_secret": "client-secret-stub",
                "gmail": true,
                "calendar": false,
                "drive": false
            }),
            enabled: true,
        },
    )
    .await
    .unwrap();
    connect(&deps, "plug", &created.id).await;
    let trigger_id = "trg_gmail".to_string();
    let trigger = Trigger {
        id: trigger_id.clone(),
        agent_id: "plug".into(),
        slug: "mail".into(),
        kind: "google_workspace_gmail".into(),
        title: "Mail".into(),
        instruction: "Summarise it".into(),
        settings: json!({
            "label_ids": ["INBOX"],
            "delivery": "push",
            "pubsub_topic": "projects/p/topics/gmail",
            "subscription": "projects/p/subscriptions/gmail",
            "push_service_account": "gmail-api-push@system.gserviceaccount.com",
            "push_audience": format!("{base_url}/api/v1/hooks/{trigger_id}"),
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

    // Register the watch so the cursor starts at the current history position.
    google_workspace::trigger::source::watch_pass(&deps, &trigger).await.unwrap();
    assert_eq!(stub.state.lock().unwrap().watch_calls.len(), 1);
    stub.append("m1", "Invoice 4471", "Please find the invoice");

    let kind = deps.triggers.kinds.get("google_workspace_gmail").unwrap();
    let audience = format!("{base_url}/api/v1/hooks/{trigger_id}");
    let packed = signed_push("1353", &audience);
    let started = std::time::Instant::now();
    let intake = kind
        .receive_in(&deps, &trigger, &push_request(packed.clone(), &base_url))
        .await
        .unwrap();
    assert!(matches!(intake, vizier_core::triggers::Intake::Ignore { delivery_id: Some(ref id), .. } if id == "1353"), "{intake:?}");
    let admission = triggers::accept(&deps, &trigger, intake, None).await.unwrap().unwrap();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    loop {
        let runs = deps.storage.list_trigger_runs(&trigger_id, None, 10).await.unwrap();
        if !runs.is_empty() {
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "push started a run in {:?}",
                started.elapsed()
            );
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{admission:?}: push did not start a run within one second");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    wait_for_runs(&deps, &trigger_id, 1).await;
    let first_events = deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap();
    assert_eq!(first_events.len(), 2, "one ignored notification row and one fired message");
    assert!(first_events.iter().any(|event| event.status == vizier_core::schema::EventStatus::Ignored
        && event.reason.as_deref() == Some("pubsub notification")));
    assert!(first_events.iter().any(|event| event.payload.as_ref().is_some_and(|p| p["message_id"] == "m1")));
    assert_eq!(deps.storage.list_trigger_runs(&trigger_id, None, 10).await.unwrap().len(), 1);

    // The same Pub/Sub notification replayed is a duplicate, with no second event or run.
    let replay = kind
        .receive_in(&deps, &trigger, &push_request(packed, &base_url))
        .await
        .unwrap();
    let replayed = triggers::accept(&deps, &trigger, replay, None).await.unwrap().unwrap();
    assert_eq!(replayed.outcome, vizier_core::schema::AdmitOutcome::Duplicate);
    assert_eq!(deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap().len(), 2);

    // Polling the same message from the previous cursor dedups on the Gmail delivery id.
    deps.storage
        .save_source_state(
            &trigger_id,
            &vizier_core::schema::trigger::SourceRecord {
                state: Some(json!({ "history_id": "100" })),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    google_workspace::trigger::source::poll_pass(&deps, &trigger).await.unwrap();
    assert_eq!(deps.storage.list_trigger_events(&trigger_id, None, 10).await.unwrap().len(), 2);
    assert_eq!(deps.storage.list_trigger_runs(&trigger_id, None, 10).await.unwrap().len(), 1);
    runtime.shutdown().await.unwrap();
    unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
}

const GMAIL_READ_SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
const GMAIL_COMPOSE_SCOPE: &str = "https://www.googleapis.com/auth/gmail.compose";
const CALENDAR_READ_SCOPE: &str = "https://www.googleapis.com/auth/calendar.readonly";
const DRIVE_READ_SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";
const DOCUMENTS_READ_SCOPE: &str = "https://www.googleapis.com/auth/documents.readonly";
const SPREADSHEETS_READ_SCOPE: &str = "https://www.googleapis.com/auth/spreadsheets.readonly";

#[derive(Clone)]
struct EscalationStub {
    scope: std::sync::Arc<std::sync::Mutex<String>>,
    calendar_queries: std::sync::Arc<std::sync::Mutex<Vec<Vec<(String, String)>>>>,
}

async fn escalation_token(
    State(stub): State<EscalationStub>,
) -> impl IntoResponse {
    let scope = stub.scope.lock().unwrap().clone();
    Json(json!({
        "access_token": "stub-access-token",
        "refresh_token": "refresh-stub-secret",
        "expires_in": 3600,
        "scope": scope,
        "token_type": "Bearer"
    }))
}

async fn escalation_calendar_events(
    State(stub): State<EscalationStub>,
    axum::extract::Path(calendar_id): axum::extract::Path<String>,
    axum::extract::Query(query): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let mut pairs: Vec<(String, String)> = query.into_iter().collect();
    pairs.push(("calendarId".into(), calendar_id));
    pairs.sort();
    stub.calendar_queries.lock().unwrap().push(pairs);
    Json(json!({
        "items": [{
            "id": "ev1",
            "summary": "Design review",
            "start": {"dateTime": "2026-12-18T09:00:00+07:00"},
            "end": {"dateTime": "2026-12-18T10:00:00+07:00"},
            "location": "Room A",
            "attendees": [{"email": "a@example.com", "responseStatus": "accepted"}],
            "organizer": {"email": "person@example.com"},
            "htmlLink": "https://calendar.google.com/event?eid=1"
        }]
    }))
}

async fn escalation_free_busy(
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    let items = body["items"].as_array().cloned().unwrap_or_default();
    let mut calendars = serde_json::Map::new();
    for item in items {
        let id = item["id"].as_str().unwrap_or_default().to_string();
        calendars.insert(
            id,
            json!({"busy": [{"start": "2026-12-18T09:00:00+07:00", "end": "2026-12-18T10:00:00+07:00"}]}),
        );
    }
    Json(json!({"calendars": calendars}))
}

async fn escalation_stub(initial_scope: &str) -> (String, EscalationStub) {
    let stub = EscalationStub {
        scope: std::sync::Arc::new(std::sync::Mutex::new(initial_scope.to_string())),
        calendar_queries: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
    };
    let app = Router::new()
        .route("/token", post(escalation_token))
        .route("/userinfo", get(userinfo))
        .route(
            "/calendar/v3/calendars/{id}/events",
            get(escalation_calendar_events),
        )
        .route("/calendar/v3/freeBusy", post(escalation_free_busy))
        .with_state(stub.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, stub)
}

fn scope_list(authorize_url: &str) -> Vec<String> {
    let url = url::Url::parse(authorize_url).unwrap();
    url.query_pairs()
        .find(|(key, _)| key == "scope")
        .map(|(_, value)| value.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

async fn connect_with_scope(
    deps: &VizierDependencies,
    agent_id: &str,
    integration_id: &str,
) -> Vec<String> {
    let caller = Caller { user_id: "owner", is_system: true, permissions: &[] };
    let started = oauth_service::start(
        deps,
        caller,
        agent_id,
        integration_id,
        Some("server"),
        Some("http://127.0.0.1:9999"),
    )
    .await
    .unwrap();
    let scopes = scope_list(&started.authorize_url);
    let url = url::Url::parse(&started.authorize_url).unwrap();
    let state = url
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned())
        .unwrap();
    let outcome = oauth_service::complete(deps, Some(&state), Some("code"), None).await;
    assert_eq!(outcome, oauth_service::OAuthOutcome::Done { agent_id: agent_id.into() });
    scopes
}

#[tokio::test(flavor = "multi_thread")]
async fn scope_escalation_needs_consent_then_adds_only_the_calendar_scope() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Some(dummyplug) = Dummyplug::start() else { return };
    dummyplug.ready().await;
    let initial_scope = format!("{GMAIL_READ_SCOPE} {GMAIL_COMPOSE_SCOPE}");
    let (base, stub) = escalation_stub(&initial_scope).await;
    unsafe { std::env::set_var(google_workspace::STUB_ENV, &base); }
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir);
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() })
        .await
        .unwrap();
    let deps = runtime.deps().clone();
    deps.storage
        .upsert_provider(&ProviderEntry {
            id: ProviderId::DUMMYPLUG,
            credentials: ProviderCredentials {
                base_url: Some(format!("http://127.0.0.1:{}/v1", dummyplug.port)),
                ..Default::default()
            },
        })
        .await
        .unwrap();
    let role = deps
        .storage
        .create_role("viewers", vec!["agents:view_all".into()], false)
        .await
        .unwrap();
    let owner = deps.storage.create_user("owner", "x", &role.role_id).await.unwrap();
    let (resp, created) = tokio::sync::oneshot::channel();
    runtime
        .transport()
        .send_agent_command(AgentCommand::Create {
            agent_id: "plug".into(),
            config: agent_config(&owner.user_id),
            resp,
        })
        .await
        .unwrap();
    match tokio::time::timeout(Duration::from_secs(60), created).await.unwrap().unwrap() {
        AgentCommandResult::Ok(_) => {}
        AgentCommandResult::Error(e) => panic!("create failed: {e}"),
    }
    let actor = Actor::Person(Caller { user_id: "owner", is_system: true, permissions: &[] });
    let agent = deps.storage.get_agent("plug").await.unwrap().unwrap();
    let created = integrations::service::create(
        &deps,
        &actor,
        "plug",
        &agent,
        NewIntegration {
            kind: "google_workspace".into(),
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid.apps.googleusercontent.com",
                "client_secret": "client-secret-stub",
                "gmail": true,
                "calendar": false,
                "drive": false
            }),
            enabled: true,
        },
    )
    .await
    .unwrap();
    let initial_scopes = connect_with_scope(&deps, "plug", &created.id).await;
    assert!(initial_scopes.contains(&GMAIL_READ_SCOPE.to_string()));
    assert!(!initial_scopes.contains(&CALENDAR_READ_SCOPE.to_string()));
    let stored = deps.storage.get_integration(&created.id).await.unwrap().unwrap();
    assert!(stored.attention.is_none());
    let kind = deps.integration_kinds.get("google_workspace").unwrap();
    let before_tools = kind.contribute(&stored, &tool_ctx(&deps)).native.tools;
    assert_eq!(before_tools.len(), 5, "{:?}", before_tools.keys().collect::<Vec<_>>());
    assert!(before_tools.keys().all(|name| !name.contains("calendar")));

    // Switch Calendar on without a new consent: the mark appears, Gmail tools stay, no calendar.
    let mut escalated_settings = stored.settings.clone();
    escalated_settings["calendar"] = json!(true);
    let can_view = |_: &AgentConfig| true;
    integrations::service::update(
        &deps,
        &actor,
        &created.id,
        integrations::service::IntegrationPatch {
            settings: Some(escalated_settings),
            ..Default::default()
        },
        &can_view,
    )
    .await
    .unwrap();
    let escalated = deps.storage.get_integration(&created.id).await.unwrap().unwrap();
    assert_eq!(escalated.attention.as_deref(), Some("consent_required"));
    let escalated_tools = kind.contribute(&escalated, &tool_ctx(&deps)).native.tools;
    assert_eq!(escalated_tools.len(), 5, "{:?}", escalated_tools.keys().collect::<Vec<_>>());
    assert!(escalated_tools.keys().all(|name| !name.contains("calendar")));
    for gmail in [
        "google_workspace_gmail_search",
        "google_workspace_gmail_read_message",
        "google_workspace_gmail_read_thread",
        "google_workspace_gmail_create_draft",
        "google_workspace_gmail_reply_draft",
    ] {
        assert!(escalated_tools.contains_key(gmail), "{gmail} stays: {:?}", escalated_tools.keys().collect::<Vec<_>>());
    }

    // Reconnect: the stub now grants the calendar scope too.
    stub.scope
        .lock()
        .unwrap()
        .clone_from(&format!("{GMAIL_READ_SCOPE} {GMAIL_COMPOSE_SCOPE} {CALENDAR_READ_SCOPE}"));
    let reconnect_scopes = connect_with_scope(&deps, "plug", &created.id).await;
    let added: Vec<String> = reconnect_scopes
        .iter()
        .filter(|scope| !initial_scopes.contains(scope))
        .cloned()
        .collect();
    assert_eq!(added, vec![CALENDAR_READ_SCOPE.to_string()]);
    for absent in [DRIVE_READ_SCOPE, DOCUMENTS_READ_SCOPE, SPREADSHEETS_READ_SCOPE] {
        assert!(!reconnect_scopes.contains(&absent.to_string()), "{absent}");
    }
    let reconnected = deps.storage.get_integration(&created.id).await.unwrap().unwrap();
    assert!(reconnected.attention.is_none());
    assert_eq!(
        reconnected.settings["granted_scopes"],
        json!([GMAIL_READ_SCOPE, GMAIL_COMPOSE_SCOPE, CALENDAR_READ_SCOPE])
    );
    let tools = kind.contribute(&reconnected, &tool_ctx(&deps)).native.tools;
    assert_eq!(tools.len(), 7, "{:?}", tools.keys().collect::<Vec<_>>());
    for name in [
        "google_workspace_calendar_list_events",
        "google_workspace_calendar_free_busy",
        "google_workspace_gmail_search",
    ] {
        assert!(tools.contains_key(name), "{name} missing: {:?}", tools.keys().collect::<Vec<_>>());
    }
    assert!(tools.keys().all(|name| !name.contains("drive")));

    // The newly granted calendar tool works through an agent turn.
    let session = VizierSession(
        "plug".into(),
        VizierChannelId::HTTP("owner".into(), "t1".into()),
        None,
    );
    let list_request = json!({
        "tool": "list_tool_functions",
        "arguments": {"category": "google_workspace"}
    })
    .to_string();
    let mut listed = String::new();
    for _ in 0..20 {
        listed = ask(&runtime, &session, &list_request).await;
        if listed.contains("google_workspace_calendar_list_events") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(listed.contains("google_workspace_calendar_list_events"), "{listed}");
    assert!(listed.contains("google_workspace_calendar_free_busy"), "{listed}");
    assert!(listed.contains("google_workspace_gmail_search"), "{listed}");
    assert!(!listed.contains("google_workspace_drive"), "{listed}");

    let python = |code: &str| {
        json!({
            "tool": "execute_python",
            "arguments": {"intent": "calendar", "code": code}
        })
        .to_string()
    };
    let mut reply = String::new();
    for _ in 0..20 {
        reply = ask(
            &runtime,
            &session,
            &python("google_workspace_calendar_list_events(time_min='2026-12-18T00:00:00+07:00', time_max='2026-12-19T00:00:00+07:00')"),
        )
        .await;
        if !reply.contains("is not defined") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(!reply.contains("is not defined"), "{reply}");
    assert!(reply.contains("Design review"), "{reply}");
    assert!(reply.contains("~~~~untrusted-"), "{reply}");
    assert!(reply.contains("a@example.com"), "{reply}");
    let queries = stub.calendar_queries.lock().unwrap().clone();
    assert!(!queries.is_empty(), "the calendar tool called the stub");
    let query: std::collections::HashMap<_, _> = queries[0].iter().cloned().collect();
    assert_eq!(query.get("singleEvents").map(String::as_str), Some("true"));
    assert_eq!(query.get("maxResults").map(String::as_str), Some("50"));
    assert_eq!(query.get("calendarId").map(String::as_str), Some("primary"));
    runtime.shutdown().await.unwrap();
    unsafe { std::env::remove_var(google_workspace::STUB_ENV); }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_service_switch_gates_its_tools_and_authorize_url_scopes() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let config = config(&dir);
    let deps = VizierDependencies::new(config).await.unwrap();
    deps.storage
        .create_agent("gate", &agent_config("owner"))
        .await
        .unwrap();
    let actor = Actor::Person(Caller { user_id: "owner", is_system: true, permissions: &[] });
    let agent = deps.storage.get_agent("gate").await.unwrap().unwrap();
    let created = integrations::service::create(
        &deps,
        &actor,
        "gate",
        &agent,
        NewIntegration {
            kind: "google_workspace".into(),
            name: "Google Workspace".into(),
            settings: json!({
                "client_id": "cid.apps.googleusercontent.com",
                "client_secret": "client-secret-stub",
                "gmail": true,
                "calendar": true,
                "drive": false
            }),
            enabled: true,
        },
    )
    .await
    .unwrap();
    let caller = Caller { user_id: "owner", is_system: true, permissions: &[] };
    let kind = deps.integration_kinds.get("google_workspace").unwrap();

    // Drive off: no Drive tools and none of the three Drive read scopes in the engine's URL.
    let url = oauth_service::start(
        &deps,
        caller,
        "gate",
        &created.id,
        Some("server"),
        Some("http://127.0.0.1:9999"),
    )
    .await
    .unwrap()
    .authorize_url;
    let scopes = scope_list(&url);
    assert!(scopes.contains(&CALENDAR_READ_SCOPE.to_string()), "{scopes:?}");
    for absent in [DRIVE_READ_SCOPE, DOCUMENTS_READ_SCOPE, SPREADSHEETS_READ_SCOPE] {
        assert!(!scopes.contains(&absent.to_string()), "{absent} in {scopes:?}");
    }
    let stored = deps.storage.get_integration(&created.id).await.unwrap().unwrap();
    let tools = kind.contribute(&stored, &tool_ctx(&deps)).native.tools;
    assert_eq!(tools.len(), 7, "{:?}", tools.keys().collect::<Vec<_>>());
    assert!(tools.keys().all(|name| !name.contains("drive")), "{:?}", tools.keys().collect::<Vec<_>>());
    assert!(tools.contains_key("google_workspace_calendar_list_events"));
    assert!(tools.contains_key("google_workspace_calendar_free_busy"));

    // Calendar off, Drive on: no calendar tools and no calendar scope.
    let mut switched = stored.settings.clone();
    switched["calendar"] = json!(false);
    switched["drive"] = json!(true);
    let can_view = |_: &AgentConfig| true;
    integrations::service::update(
        &deps,
        &actor,
        &created.id,
        integrations::service::IntegrationPatch {
            settings: Some(switched),
            ..Default::default()
        },
        &can_view,
    )
    .await
    .unwrap();
    let url = oauth_service::start(
        &deps,
        caller,
        "gate",
        &created.id,
        Some("server"),
        Some("http://127.0.0.1:9999"),
    )
    .await
    .unwrap()
    .authorize_url;
    let scopes = scope_list(&url);
    assert!(!scopes.contains(&CALENDAR_READ_SCOPE.to_string()), "{scopes:?}");
    for present in [DRIVE_READ_SCOPE, DOCUMENTS_READ_SCOPE, SPREADSHEETS_READ_SCOPE] {
        assert!(scopes.contains(&present.to_string()), "{present} missing from {scopes:?}");
    }
    let stored = deps.storage.get_integration(&created.id).await.unwrap().unwrap();
    let tools = kind.contribute(&stored, &tool_ctx(&deps)).native.tools;
    assert_eq!(tools.len(), 7, "{:?}", tools.keys().collect::<Vec<_>>());
    assert!(tools.keys().all(|name| !name.contains("calendar")), "{:?}", tools.keys().collect::<Vec<_>>());
    assert!(tools.contains_key("google_workspace_drive_search"));
    assert!(tools.contains_key("google_workspace_drive_read"));
}
