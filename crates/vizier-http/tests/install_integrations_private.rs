//! Nobody without `settings:integrations` learns where a global MCP server is or what it was set
//! up with: not from a route, and not from the log, which people with a shell on the machine may
//! read. Its own test binary, because the subscriber it records with is the process's.

use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    storage::user::UserStorage,
};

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

const PRIVATE: [&str; 6] =
    ["127.0.0.1:9/private", "url-secret-41", "header-secret-42", "no-such-program-43", "argument-44", "variable-45"];

async fn call(router: &Router, token: &str, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
    let request = Request::builder()
        .method(method)
        .uri(format!("/api/v1{path}"))
        .header("authorization", token)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let reply = router.clone().oneshot(request).await.unwrap();
    let status = reply.status().as_u16();
    let bytes = axum::body::to_bytes(reply.into_body(), 1 << 20).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn assert_private(what: &str, text: &str) {
    for secret in PRIVATE {
        let line = text.lines().find(|line| line.contains(secret));
        assert!(line.is_none(), "{what} gives away {secret}: {}", line.unwrap_or_default());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn install_integrations_keep_a_servers_setup_to_those_who_set_it_up() {
    let captured = Captured::default();
    let writer = captured.clone();
    tracing_subscriber::fmt()
        // What the `vizier` binary logs unless told otherwise.
        .with_env_filter("vizier=debug")
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .try_init()
        .expect("the only subscriber of this binary");

    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "private-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();
    let auth = vizier_http::auth::AuthService::new(&http);
    let router = vizier_http::router(&runtime, &http);
    let mut people = vec![];
    for (name, permissions) in [
        ("ines", vec!["settings:integrations".to_string(), "settings:providers".into()]),
        ("alice", vec!["agents:integrations".to_string(), "agents:create".into()]),
    ] {
        let role = deps.storage.create_role(name, permissions.clone(), false).await.unwrap();
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        let token = auth.generate_token(&user.user_id, name, permissions).unwrap();
        people.push(format!("Bearer {token}"));
    }
    let (ines, alice) = (&people[0], &people[1]);

    // The model is not there either: the turn fails, after its servers were tried.
    let model = json!({ "base_url": "http://127.0.0.1:9/v1" });
    let (status, reply) = call(&router, ines, "PUT", "/providers/dummyplug", Some(model)).await;
    assert!(status < 300, "{status} {reply}");
    let agent = json!({ "agent_id": "research", "name": "Research", "provider": "dummyplug", "model": "dummyplug" });
    let (status, reply) = call(&router, alice, "POST", "/agents", Some(agent)).await;
    assert!(status < 300, "{status} {reply}");

    let remote = json!({
        "transport": "http", "uri": "http://127.0.0.1:9/private?key=url-secret-41",
        "headers": { "Authorization": "Bearer header-secret-42" }
    });
    let local = json!({
        "transport": "local", "command": "no-such-program-43", "args": ["argument-44"],
        "env": { "KEY": "variable-45" }
    });
    let mut servers = vec![];
    for (name, settings) in [("remote", remote), ("local", local)] {
        let body = json!({ "name": name, "description": "For everyone", "settings": settings });
        let (status, reply) = call(&router, ines, "POST", "/install-integrations/servers", Some(body)).await;
        assert_eq!(status, 201, "{reply}");
        let id = serde_json::from_str::<Value>(&reply).unwrap()["data"]["id"].as_str().unwrap().to_string();
        let path = format!("/agents/research/global-servers/{id}");
        let (status, reply) = call(&router, alice, "PUT", &path, Some(json!({ "connected": true }))).await;
        assert_eq!(status, 200, "{reply}");
        assert_private("connecting", &reply);
        servers.push(id);
    }

    let ask = json!({ "channel_id": "main", "topic_id": "t", "content": "hello" });
    let (_, reply) = call(&router, alice, "POST", "/agents/research/chat", Some(ask)).await;
    assert_private("a failed turn", &reply);

    // Both say they are down, each with its reason.
    let mut list = String::new();
    for _ in 0..120 {
        list = call(&router, alice, "GET", "/agents/research/global-servers", None).await.1;
        if list.contains("it cannot be reached") && list.contains("it could not be started") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert!(list.contains("it cannot be reached") && list.contains("it could not be started"), "{list}");

    let routes = [
        "/agents/research/global-servers",
        "/agents/research/integrations",
        "/agents/research/integrations/events",
        "/agents/research/tools",
        "/agents/research",
        "/integrations/kinds",
        "/install-integrations/servers",
        "/install-integrations/events",
        "/notifications",
        "/inbox",
    ];
    for path in routes.map(String::from).into_iter().chain(servers.iter().map(|id| format!("/integrations/{id}"))) {
        assert_private(&path, &call(&router, alice, "GET", &path, None).await.1);
    }
    for id in &servers {
        let path = format!("/install-integrations/servers/{id}");
        let off = Some(json!({ "enabled": false }));
        assert_eq!(call(&router, ines, "PUT", &path, off).await.0, 200);
    }
    runtime.shutdown().await.unwrap();

    let logs = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(logs.contains("it cannot be reached") && logs.contains("it could not be started"), "{logs}");
    assert_private("the log", &logs);
}
