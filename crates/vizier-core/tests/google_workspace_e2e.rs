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
        SessionHistoryContent, VizierChannelId, VizierRequest, VizierRequestContent,
        VizierResponseContent, VizierSession,
        provider::{ProviderCredentials, ProviderEntry},
    },
    service::oauth as oauth_service,
    storage::{
        agent::AgentStorage, history::HistoryStorage, integration::IntegrationStorage,
        provider::ProviderStorage, user::UserStorage,
    },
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
        let runtime = VizierRuntime::start(RuntimeOptions { config: config.clone(), ..Default::default() })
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
