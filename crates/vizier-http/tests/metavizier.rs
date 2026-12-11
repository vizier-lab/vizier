//! What the Metavizier addon adds over HTTP: the agent changes record, and the role permission an
//! addon can require. Requests go through `vizier_http::router`, so the sign-in is the shipped one.

use axum::{Router, body::Body, http::Request};
use chrono::{Duration, Local};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    auth::AuthMethod,
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{
        AgentConfig,
        agent_change::{AgentChange, AgentChangeAction},
    },
    storage::{agent::AgentStorage, agent_change::AgentChangeStorage, user::UserStorage},
};

struct Env {
    router: Router,
    runtime: VizierRuntime,
    /// User ids and tokens, by name.
    people: Vec<(&'static str, String, String)>,
    scoped_key: String,
    _dir: tempfile::TempDir,
}

fn agent(name: &str, owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": name, "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

/// `alice` owns `research`, `carol` manages every agent, and `dave` has nothing.
async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "metavizier-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();
    let auth = vizier_http::auth::AuthService::new(&http);

    let mut people = vec![];
    for (name, permissions) in [
        ("alice", vec!["metavizier", "agents:integrations", "settings:api_keys"]),
        ("carol", vec!["metavizier", "agents:manage_all"]),
        ("dave", vec![]),
    ] {
        let permissions: Vec<String> = permissions.into_iter().map(String::from).collect();
        let role = deps.storage.create_role(name, permissions.clone(), false).await.unwrap();
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        let token = auth.generate_token(&user.user_id, name, permissions).unwrap();
        people.push((name, user.user_id, format!("Bearer {token}")));
    }
    deps.storage.create_agent("research", &agent("Research", &people[0].1)).await.unwrap();

    let services = vizier_core::service::Services::new(deps.clone());
    let alice = services.resolve(&people[0].1, AuthMethod::Jwt).await.unwrap();
    let scope = Some(vec![vizier_core::service::api_keys::CAPABILITY_LIVE_VOICE.to_string()]);
    let (_, key) =
        vizier_core::service::api_keys::create_scoped(&services, &alice, "voice", None, scope).await.unwrap();
    Env {
        router: vizier_http::router(&runtime, &http),
        runtime,
        people,
        scoped_key: format!("ApiKey {key}"),
        _dir: dir,
    }
}

impl Env {
    fn person(&self, name: &str) -> &(&'static str, String, String) {
        self.people.iter().find(|(known, ..)| *known == name).unwrap()
    }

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

    async fn as_person(&self, name: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        self.call(&self.person(name).2, method, path, body).await
    }

    /// `asked_by` had the agent `steward` change an agent of alice's, `minutes` ago.
    async fn change(&self, id: &str, asked_by: &str, agent_id: &str, action: AgentChangeAction, minutes: i64) {
        let change = AgentChange {
            id: id.into(),
            agent_id: agent_id.into(),
            agent_name: agent_id.to_uppercase(),
            owner_id: Some(self.person("alice").1.clone()),
            asked_by: self.person(asked_by).1.clone(),
            asked_by_name: asked_by.into(),
            via_agent_id: "steward".into(),
            via_agent_name: "Steward".into(),
            session: "steward/secret-conversation".into(),
            action,
            target: None,
            fields: vec!["model".into()],
            at: Local::now() - Duration::minutes(minutes),
        };
        self.runtime.deps().storage.record_agent_change(&change).await.unwrap();
    }

    /// The changes `name` sees at `path`, as the agents changed.
    async fn seen(&self, name: &str, path: &str) -> Vec<String> {
        let (status, page) = self.as_person(name, "GET", path, None).await;
        assert_eq!(status, 200, "{page}");
        let items = page["data"]["items"].as_array().unwrap();
        items.iter().map(|item| item["agent_id"].as_str().unwrap().to_string()).collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn people_read_the_changes_that_concern_them() {
    let e = env().await;
    e.change("1", "alice", "helper", AgentChangeAction::Created, 30).await;
    e.change("2", "carol", "research", AgentChangeAction::Edited, 20).await;
    e.change("3", "carol", "ledger", AgentChangeAction::Deleted, 10).await;

    for name in ["alice", "carol"] {
        assert_eq!(e.seen(name, "/agent-changes").await, ["ledger", "research", "helper"], "{name}");
    }
    assert!(e.seen("dave", "/agent-changes").await.is_empty());
    assert!(e.seen("dave", "/agent-changes?agent=research").await.is_empty(), "nor is it an error");
    assert_eq!(e.seen("alice", "/agent-changes?agent=research").await, ["research"]);

    let (_, page) = e.as_person("alice", "GET", "/agent-changes?limit=2", None).await;
    assert!(!page.to_string().contains("secret-conversation"), "{page}");
    let (ledger, research) = (&page["data"]["items"][0], &page["data"]["items"][1]);
    assert_eq!((&ledger["agent_exists"], &research["agent_exists"]), (&json!(false), &json!(true)));
    assert_eq!((&research["action"], &research["fields"]), (&json!("edited"), &json!(["model"])));
    assert_eq!((&research["asked_by_name"], &research["via_agent_name"]), (&json!("carol"), &json!("Steward")));

    let next = page["data"]["next"].as_str().expect("there is another page");
    let next = next.replace('+', "%2B").replace('|', "%7C");
    let (_, last) = e.as_person("alice", "GET", &format!("/agent-changes?limit=2&before={next}"), None).await;
    assert_eq!(last["data"]["items"][0]["agent_id"], "helper");
    assert_eq!(last["data"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(last["data"]["next"], Value::Null);

    assert_eq!(e.as_person("alice", "GET", "/agent-changes?before=nonsense", None).await.0, 422);
    assert_eq!(e.call("Bearer nobody", "GET", "/agent-changes", None).await.0, 401);
    let (status, _) = e.call(&e.scoped_key, "GET", "/agent-changes", None).await;
    assert!(matches!(status, 401 | 403), "a limited key reads nothing here: {status}");
}

/// Only the WebUI checked this before, so any other client could add a shell.
#[tokio::test(flavor = "multi_thread")]
async fn an_addon_asks_for_its_permission_whoever_the_client_is() {
    let e = env().await;
    let path = "/agents/research/integrations";
    let body = json!({ "kind": "shell", "name": "Shell", "settings": {}, "enabled": true });
    let (status, reply) = e.as_person("alice", "POST", path, Some(body)).await;
    assert_eq!(status, 403, "{reply}");
    assert!(reply["message"].as_str().is_some_and(|message| message.contains("agents:shell")), "{reply}");
    assert_eq!(reply["data"]["required"], json!(["agents:shell"]));

    // One that is already there can still be turned off, but not on again.
    vizier_core::integrations::service::seed_with_settings(e.runtime.deps(), "research", None, "shell", "Shell", json!({}))
        .await
        .unwrap();
    let (_, listed) = e.as_person("alice", "GET", path, None).await;
    let id = listed["data"]["items"][0]["id"].as_str().expect("the shell is listed");
    let path = format!("/integrations/{id}");
    for (enabled, expected) in [(false, 200), (true, 403)] {
        let (status, reply) = e.as_person("alice", "PUT", &path, Some(json!({ "enabled": enabled }))).await;
        assert_eq!(status, expected, "{reply}");
    }

    let (_, kinds) = e.as_person("alice", "GET", "/integrations/kinds", None).await;
    let kinds = kinds["data"].as_array().unwrap();
    let shell = kinds.iter().find(|kind| kind["id"] == "shell").expect("the shell kind");
    assert_eq!(shell["required_permission"], "agents:shell");
    // Only there when the workspace is built with the addon.
    if let Some(metavizier) = kinds.iter().find(|kind| kind["id"] == "metavizier") {
        assert_eq!(metavizier["required_permission"], "metavizier");
        assert!(metavizier["warning"].as_str().is_some_and(|warning| !warning.is_empty()));
    }
}
