//! What the whole install allows, over HTTP: the switches, the global MCP servers, the record of
//! changes, and what each person may see and do. The rules are in `vizier_core`; here it is the
//! routes, their codes and what they leave out.

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    auth::AuthMethod,
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::AgentConfig,
    storage::{agent::AgentStorage, user::UserStorage},
};

const URL: &str = "http://127.0.0.1:9/mcp?key=url-secret-41";
const HEADER: &str = "Bearer header-secret-42";

struct Env {
    router: Router,
    _runtime: VizierRuntime,
    tokens: Vec<(&'static str, String)>,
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

/// `ines` sets up integrations for everyone and owns no agent, `alice` owns `research` and
/// `writer`, `vera` sees every agent, and `alice-key` and `ines-key` are their API keys.
async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "install-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();
    let auth = vizier_http::auth::AuthService::new(&http);
    let services = vizier_core::service::Services::new(deps.clone());

    let mut tokens = vec![];
    let mut owner = String::new();
    for (name, key, permissions) in [
        ("ines", "ines-key", vec!["settings:integrations", "settings:api_keys"]),
        ("alice", "alice-key", vec!["agents:integrations", "agents:shell", "settings:api_keys"]),
        ("vera", "vera-key", vec!["agents:view_all", "settings:api_keys"]),
    ] {
        let permissions: Vec<String> = permissions.into_iter().map(String::from).collect();
        let role = deps.storage.create_role(name, permissions.clone(), false).await.unwrap();
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        let token = auth.generate_token(&user.user_id, name, permissions).unwrap();
        tokens.push((name, format!("Bearer {token}")));
        let who = services.resolve(&user.user_id, AuthMethod::Jwt).await.unwrap();
        let (_, made) = vizier_core::service::api_keys::create_scoped(&services, &who, key, None, None).await.unwrap();
        tokens.push((key, format!("ApiKey {made}")));
        if name == "alice" {
            owner = user.user_id;
        }
    }
    for id in ["research", "writer"] {
        deps.storage.create_agent(id, &agent(id, &owner)).await.unwrap();
    }
    Env { router: vizier_http::router(&runtime, &http), _runtime: runtime, tokens, _dir: dir }
}

impl Env {
    async fn call(&self, who: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let token = &self.tokens.iter().find(|(name, _)| *name == who).unwrap().1;
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header("authorization", token)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let reply = self.router.clone().oneshot(request).await.unwrap();
        let status = reply.status().as_u16();
        let bytes = axum::body::to_bytes(reply.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// The data of an answer that must succeed.
    async fn ok(&self, who: &str, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, mut reply) = self.call(who, method, path, body).await;
        assert!((200..300).contains(&status), "{method} {path}: {status} {reply}");
        reply["data"].take()
    }

    /// The status and the code of an answer that must not.
    async fn refused(&self, who: &str, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
        let (status, reply) = self.call(who, method, path, body).await;
        assert!(status >= 400, "{method} {path}: {status} {reply}");
        (status, reply["data"]["error"].as_str().unwrap_or_default().to_string())
    }

    async fn kind(&self, id: &str) -> Value {
        let kinds = self.ok("ines", "GET", "/install-integrations/kinds", None).await;
        kinds.as_array().unwrap().iter().find(|kind| kind["id"] == id).cloned().unwrap()
    }

    async fn turn(&self, id: &str, on: bool) -> Value {
        self.ok("ines", "PUT", &format!("/install-integrations/kinds/{id}"), Some(json!({ "on": on }))).await
    }

    async fn add_server(&self, name: &str) -> String {
        let body = json!({
            "name": name, "description": " Code ",
            "settings": { "transport": "http", "uri": URL, "headers": { "Authorization": HEADER } }
        });
        let made = self.ok("ines", "POST", "/install-integrations/servers", Some(body)).await;
        made["id"].as_str().unwrap().to_string()
    }
}

const AGENT: &str = "/agents/research/integrations";

#[tokio::test(flavor = "multi_thread")]
async fn install_integrations_are_set_by_those_who_may() {
    let e = env().await;
    let server = json!({ "name": "x", "settings": {} });
    let switch = json!({ "on": false });
    for who in ["alice", "alice-key", "vera"] {
        for (method, path, body) in [
            ("GET", "/install-integrations/kinds", None),
            ("PUT", "/install-integrations/kinds/http", Some(&switch)),
            ("PUT", "/install-integrations/kinds/nothing", Some(&switch)),
            ("GET", "/install-integrations/servers", None),
            ("POST", "/install-integrations/servers", Some(&server)),
            ("PUT", "/install-integrations/servers/x", Some(&server)),
            ("DELETE", "/install-integrations/servers/x", None),
            ("GET", "/install-integrations/events", None),
        ] {
            assert_eq!(e.call(who, method, path, body.cloned()).await.0, 403, "{who} {method} {path}");
        }
    }
    assert_eq!(e.call("ines-key", "GET", "/install-integrations/kinds", None).await.0, 200);
    assert_eq!(e.call("ines", "PUT", "/install-integrations/kinds/nothing", Some(switch)).await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn install_integrations_stop_a_kind_and_keep_its_setup() {
    let e = env().await;
    let body = json!({ "kind": "http", "name": "HTTP", "settings": {}, "enabled": true });
    let item = e.ok("alice", "POST", AGENT, Some(body.clone())).await;
    let one = format!("/integrations/{}", item["id"].as_str().unwrap());

    let before = e.kind("http").await;
    assert_eq!(before["on"], true);
    assert_eq!(before["agents"], json!([{ "agent_id": "research", "name": "research", "can_open": false }]));

    let off = e.turn("http", false).await;
    assert_eq!((&off["on"], &off["turned_off_by"]), (&json!(false), &json!("ines")));
    assert!(off["turned_off_at"].is_string(), "{off}");
    assert_eq!(off["agents"].as_array().unwrap().len(), 1, "who it stopped for is still shown");
    let status = e.ok("alice", "GET", AGENT, None).await["items"][0].take();
    assert_eq!((&status["status"]["state"], &status["enabled"]), (&json!("turned_off"), &json!(true)), "{status}");
    let offered = e.ok("alice", "GET", "/integrations/kinds", None).await;
    let http = offered.as_array().unwrap().iter().find(|k| k["id"] == "http").unwrap();
    assert_eq!(http["turned_off"], true);

    // Nothing can be added or extended; it can be switched off and taken away.
    let writer = "/agents/writer/integrations";
    assert_eq!(e.refused("alice", "POST", writer, Some(body)).await, (409, "turned_off".into()));
    assert_eq!(e.refused("alice", "PUT", &one, Some(json!({ "name": "Web" }))).await, (409, "turned_off".into()));
    e.ok("alice", "PUT", &one, Some(json!({ "enabled": false }))).await;
    assert_eq!(e.refused("alice", "PUT", &one, Some(json!({ "enabled": true }))).await, (409, "turned_off".into()));

    assert_eq!(e.turn("http", true).await["turned_off_by"], Value::Null);
    e.ok("alice", "PUT", &one, Some(json!({ "enabled": true }))).await;
    e.turn("http", true).await;

    let first = e.ok("ines", "GET", "/install-integrations/events?limit=1", None).await;
    assert_eq!(first["items"][0]["action"], "turned_on", "{first}");
    assert_eq!((&first["items"][0]["actor_name"], &first["items"][0]["subject_name"]), (&json!("ines"), &json!("HTTP")));
    let rest = format!("/install-integrations/events?before={}", first["next"]);
    let rest = e.ok("ines", "GET", &rest, None).await;
    assert_eq!(rest["items"].as_array().unwrap().len(), 1, "setting it to what it is records nothing: {rest}");
    assert_eq!(rest["items"][0]["action"], "turned_off");
}

#[tokio::test(flavor = "multi_thread")]
async fn install_integrations_share_a_server_without_its_settings() {
    let e = env().await;
    let id = e.add_server("github").await;
    let one = format!("/install-integrations/servers/{id}");
    let mine = format!("/agents/research/global-servers/{id}");

    let listed = e.ok("ines", "GET", "/install-integrations/servers", None).await;
    assert_eq!(listed[0]["description"], "Code", "trimmed");
    assert!(!listed.to_string().contains("header-secret-42"), "masked even for those who set it: {listed}");
    let taken = json!({ "name": "github", "settings": { "transport": "http", "uri": URL } });
    assert_eq!(e.refused("ines", "POST", "/install-integrations/servers", Some(taken)).await, (409, "name_in_use".into()));
    let bad = json!({ "name": "Not A Name", "settings": { "transport": "http", "uri": URL } });
    assert_eq!(e.call("ines", "POST", "/install-integrations/servers", Some(bad)).await.0, 422);
    let empty = json!({ "name": "empty", "settings": { "transport": "http" } });
    assert_eq!(e.call("ines", "POST", "/install-integrations/servers", Some(empty)).await.0, 422);

    let offered = e.ok("alice", "GET", "/agents/research/global-servers", None).await;
    assert_eq!((&offered["can_manage"], &offered["own_servers_on"]), (&json!(true), &json!(true)));
    assert_eq!(offered["items"][0]["connected"], false);
    let connect = Some(json!({ "connected": true }));
    assert_eq!(e.call("vera", "PUT", &mine, connect.clone()).await.0, 403, "seeing an agent is not managing it");
    assert_eq!(e.call("ines", "PUT", &mine, connect.clone()).await.0, 404, "an agent ines cannot open");
    let joined = e.ok("alice", "PUT", &mine, connect.clone()).await;
    assert_eq!(joined["connected"], true);
    let seen = e.ok("vera", "GET", "/agents/research/global-servers", None).await;
    assert_eq!((&seen["can_manage"], seen["items"].as_array().unwrap().len()), (&json!(false), 1));
    assert_eq!(e.ok("vera", "GET", "/agents/writer/global-servers", None).await["items"], json!([]), "not what it could have");

    // The agent's own log says so, and the server counts it.
    let events = e.ok("alice", "GET", "/agents/research/integrations/events", None).await;
    assert!(events.to_string().contains("\"connected\""), "{events}");
    let listed = e.ok("ines", "GET", "/install-integrations/servers", None).await;
    assert_eq!(listed[0]["agents"][0]["agent_id"], "research");

    // A masked secret sent back is kept, and only the names of changed fields are recorded.
    let mut settings = listed[0]["settings"].clone();
    settings["uri"] = json!("http://127.0.0.1:9/other");
    e.ok("ines", "PUT", &one, Some(json!({ "settings": settings, "enabled": false }))).await;
    let events = e.ok("ines", "GET", "/install-integrations/events", None).await.to_string();
    assert!(!events.contains("secret-4") && !events.contains("127.0.0.1"), "{events}");

    // Off: nobody can connect to it, and the one that is can leave.
    let other = format!("/agents/writer/global-servers/{id}");
    assert_eq!(e.refused("alice", "PUT", &other, connect).await, (409, "turned_off".into()));
    assert_eq!(e.ok("alice", "GET", "/agents/writer/global-servers", None).await["items"], json!([]));
    let state = e.ok("alice", "GET", "/agents/research/global-servers", None).await;
    assert_eq!(state["items"][0]["status"]["state"], "turned_off", "{state}");

    let (status, reply) = e.call("ines", "DELETE", &one, None).await;
    assert_eq!(status, 409, "{reply}");
    assert_eq!((&reply["data"]["error"], &reply["data"]["count"]), (&json!("attached"), &json!(1)), "{reply}");
    assert_eq!(e.ok("ines", "DELETE", &format!("{one}?confirm=true"), None).await["affected_agents"], 1);
    assert_eq!(e.ok("alice", "GET", "/agents/research/global-servers", None).await["items"], json!([]));
    assert_eq!(e.call("ines", "DELETE", &one, None).await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn install_integrations_keep_names_apart_on_each_agent() {
    let e = env().await;
    let own = json!({ "kind": "mcp", "name": "github", "settings": { "transport": "http", "uri": URL }, "enabled": false });
    e.ok("alice", "POST", AGENT, Some(own.clone())).await;
    let id = e.add_server("github").await;
    let connect = Some(json!({ "connected": true }));

    let research = e.ok("alice", "GET", "/agents/research/global-servers", None).await;
    assert_eq!(research["items"][0]["name_taken"], true);
    let mine = format!("/agents/research/global-servers/{id}");
    assert_eq!(e.refused("alice", "PUT", &mine, connect.clone()).await, (409, "name_in_use_on_agent".into()));

    // The other way round: connected first, then a server of its own by that name.
    e.ok("alice", "PUT", &format!("/agents/writer/global-servers/{id}"), connect.clone()).await;
    assert_eq!(e.call("alice", "POST", "/agents/writer/integrations", Some(own)).await.0, 409);

    // Renaming a global server onto a name a connected agent has.
    let second = e.add_server("linear").await;
    e.ok("alice", "PUT", &format!("/agents/research/global-servers/{second}"), connect).await;
    e.ok("ines", "DELETE", &format!("/install-integrations/servers/{id}?confirm=true"), None).await;
    let rename = Some(json!({ "name": "github" }));
    let path = format!("/install-integrations/servers/{second}");
    let (status, reply) = e.call("ines", "PUT", &path, rename).await;
    assert_eq!((status, &reply["data"]["error"]), (409, &json!("name_in_use_on_agents")), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn install_integrations_required_stay_whatever_an_owner_sends() {
    let e = env().await;
    let set_by_administrator = || (409, "set_by_administrator".to_string());
    let own = json!({ "kind": "brave_search", "name": "Brave", "settings": { "api_key": "own-key", "safesearch": false }, "enabled": true });
    let own = e.ok("alice", "POST", AGENT, Some(own)).await;
    let one = format!("/integrations/{}", own["id"].as_str().unwrap());
    let held = json!({ "safesearch": { "hold": "locked", "value": false } });
    let policy = json!({ "all": { "availability": "required", "settings": held } });
    // It can't be required while it needs a key that nobody shared.
    assert!(e.call("ines", "PUT", "/install-integrations/policies/addon/brave_search", Some(policy)).await.0 >= 400);
    let policy = json!({ "all": { "availability": "required" } });
    assert_eq!(e.call("alice", "PUT", "/install-integrations/policies/addon/http", Some(policy.clone())).await.0, 403);
    e.ok("ines", "PUT", "/install-integrations/policies/addon/http", Some(policy.clone())).await;
    let locked = json!({ "all": { "settings": held } });
    e.ok("ines", "PUT", "/install-integrations/policies/addon/brave_search", Some(locked)).await;

    let http = json!({ "kind": "http", "name": "HTTP", "settings": {}, "enabled": true });
    let refusals = [
        ("POST", format!("{AGENT}/policy/http"), json!({ "on": false })),
        ("PUT", one, json!({ "settings": { "safesearch": true } })),
    ];
    for (method, path, body) in refusals {
        assert_eq!(e.refused("alice", method, &path, Some(body.clone())).await, set_by_administrator(), "{method} {path} {body}");
    }
    // Setting up what is left to them is fine, once.
    e.ok("alice", "POST", AGENT, Some(http.clone())).await;
    assert_eq!(e.refused("alice", "POST", AGENT, Some(http)).await.0, 409);
    let off = Some(json!({ "on": false }));
    assert_eq!(e.refused("ines", "PUT", "/install-integrations/kinds/http", off).await, set_by_administrator());

    let wiki = e.add_server("wiki").await;
    e.ok("ines", "PUT", &format!("/install-integrations/policies/server/{wiki}"), Some(policy)).await;
    let listed = e.ok("ines", "GET", "/install-integrations/servers", None).await;
    assert_eq!(listed[0]["agents"].as_array().unwrap().len(), 2, "every agent has it: {listed}");
    let mine = format!("/agents/research/global-servers/{wiki}");
    assert_eq!(e.refused("alice", "PUT", &mine, Some(json!({ "connected": false }))).await, set_by_administrator());
    let server = |name: &str| json!({ "kind": "mcp", "name": name, "settings": { "transport": "http", "uri": URL }, "enabled": false });
    assert_eq!(e.refused("alice", "POST", AGENT, Some(server("wiki"))).await, set_by_administrator());
    let other = e.ok("alice", "POST", AGENT, Some(server("notes"))).await;
    let other = format!("/integrations/{}", other["id"].as_str().unwrap());
    assert_eq!(e.refused("alice", "PUT", &other, Some(json!({ "name": "wiki" }))).await, set_by_administrator());
}
