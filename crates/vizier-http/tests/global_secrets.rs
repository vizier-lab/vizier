//! Secrets in connections, over HTTP: who may store the install's own, who may use one in a
//! connection or change one that does, and that no answer holds a value.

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

const VALUE: &str = "ghp_shared_0123456789";
const OWN: &str = "lin_own_0123456789";

struct Env {
    router: Router,
    runtime: VizierRuntime,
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

/// `root` may do everything. `ana` owns `atlas` and manages its connections and secrets, `bob`
/// owns `nova` and manages its connections only. `ivy` sets up connections for everyone, `sam` the
/// global secrets, and `both` does both. `ivy-key` and `sam-key` are API keys.
async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "secrets-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();
    let auth = vizier_http::auth::AuthService::new(&http);
    let services = vizier_core::service::Services::new(deps.clone());

    let mut tokens = vec![];
    for (name, permissions, key, owned) in [
        ("root", vec![], None, None),
        ("ana", vec!["agents:integrations", "agents:secrets"], None, Some("atlas")),
        ("bob", vec!["agents:integrations"], None, Some("nova")),
        ("ivy", vec!["settings:integrations", "settings:api_keys"], Some("ivy-key"), None),
        ("sam", vec!["settings:secrets", "settings:api_keys"], Some("sam-key"), None),
        ("both", vec!["settings:integrations", "settings:secrets"], None, None),
    ] {
        let permissions: Vec<String> = permissions.into_iter().map(String::from).collect();
        let role = deps.storage.create_role(&format!("{name}-role"), permissions.clone(), name == "root").await.unwrap();
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        tokens.push((name, format!("Bearer {}", auth.generate_token(&user.user_id, name, permissions).unwrap())));
        if let Some(key) = key {
            let who = services.resolve(&user.user_id, AuthMethod::Jwt).await.unwrap();
            let (_, made) =
                vizier_core::service::api_keys::create_scoped(&services, &who, key, None, None).await.unwrap();
            tokens.push((key, format!("ApiKey {made}")));
        }
        if let Some(id) = owned {
            deps.storage.create_agent(id, &agent(id, &user.user_id)).await.unwrap();
        }
    }
    Env { router: vizier_http::router(&runtime, &http), runtime, tokens, _dir: dir }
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
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(VALUE) && !text.contains(OWN), "{method} {path} answers a value: {text}");
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// The data of an answer that must succeed.
    async fn ok(&self, who: &str, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, mut reply) = self.call(who, method, path, body).await;
        assert!((200..300).contains(&status), "{who} {method} {path}: {status} {reply}");
        reply["data"].take()
    }

    async fn store(&self, who: &str, name: &str) -> (u16, Value) {
        self.call(who, "PUT", &format!("/global-secrets/{name}"), Some(json!({ "value": VALUE }))).await
    }
}

fn server(uri: &str, headers: Value) -> Value {
    json!({ "transport": "http", "uri": uri, "headers": headers })
}

const HERE: &str = "http://127.0.0.1:9/mcp";
const ELSEWHERE: &str = "http://127.0.0.1:10/mcp";

#[tokio::test(flavor = "multi_thread")]
async fn global_secrets_are_managed_by_those_who_may() {
    let e = env().await;
    for who in ["ana", "bob", "ivy", "ivy-key"] {
        for (method, path) in [
            ("GET", "/global-secrets"),
            ("PUT", "/global-secrets/T"),
            ("DELETE", "/global-secrets/T"),
            ("GET", "/global-secret-events"),
        ] {
            let body = (method == "PUT").then(|| json!({ "value": VALUE }));
            assert_eq!(e.call(who, method, path, body).await.0, 403, "{who} {method} {path}");
        }
    }
    assert_eq!(e.ok("sam", "GET", "/global-secrets", None).await["items"], json!([]), "nothing was stored");

    let (status, made) = e.store("sam", "GITHUB_TOKEN").await;
    assert_eq!((status, &made["data"]["status"]), (201, &json!("created")));
    let secret = &made["data"]["secret"];
    assert_eq!((&secret["updated_by_name"], &secret["used_by"]), (&json!("sam"), &json!([])), "{secret}");
    assert!(secret["masked"].as_str().unwrap().starts_with("••••"));
    assert_eq!(e.store("sam-key", "GITHUB_TOKEN").await.0, 200);
    assert_eq!(e.store("sam", "events").await.0, 201, "any name is free");
    assert_eq!(e.store("sam", "not%20a%20name").await.0, 422);
    assert_eq!(e.call("sam", "PUT", "/global-secrets/T", Some(json!({ "value": "" }))).await.0, 422);

    let page = e.ok("sam", "GET", "/global-secrets?limit=1&q=git", None).await;
    assert_eq!((&page["total"], &page["items"][0]["name"]), (&json!(1), &json!("GITHUB_TOKEN")));
    assert_eq!(e.ok("sam", "DELETE", "/global-secrets/GITHUB_TOKEN", None).await["deleted"], true);
    assert_eq!(e.call("sam", "DELETE", "/global-secrets/GITHUB_TOKEN", None).await.0, 404);

    let log = e.ok("sam", "GET", "/global-secret-events", None).await;
    let seen: Vec<_> = log["items"].as_array().unwrap().iter().map(|i| i["action"].as_str().unwrap()).collect();
    assert_eq!(seen, ["deleted", "created", "replaced", "created"], "{log}");
    assert_eq!(log["items"][0]["actor_name"], "sam");
    // Whoever only sets up connections isn't told the secrets' names.
    assert_eq!(e.ok("ivy", "GET", "/install-integrations/events", None).await["items"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn global_secrets_used_by_a_server_need_the_right_to_manage_them() {
    let e = env().await;
    assert_eq!(e.store("sam", "GITHUB_TOKEN").await.0, 201);
    let refers = |uri: &str| server(uri, json!({ "Authorization": "Bearer ${global:secret:GITHUB_TOKEN}" }));
    let new = |settings: Value| Some(json!({ "name": "github", "settings": settings }));
    let servers = "/install-integrations/servers";

    let (status, reply) = e.call("ivy", "POST", servers, new(refers(HERE))).await;
    assert_eq!(status, 403, "{reply}");
    assert!(reply.to_string().contains("settings:secrets"), "{reply}");
    assert_eq!(e.call("both", "POST", servers, new(server(HERE, json!({ "A": "${secret:MINE}" })))).await.0, 422);
    assert_eq!(e.ok("ivy", "GET", servers, None).await, json!([]), "nothing was stored");

    let made = e.ok("both", "POST", servers, new(refers(HERE))).await;
    assert_eq!(made["settings"]["headers"]["Authorization"], "Bearer ${global:secret:GITHUB_TOKEN}", "shown as stored");
    assert_eq!(made["missing_secrets"], json!([]));
    let one = format!("{servers}/{}", made["id"].as_str().unwrap());

    for moved in [refers(ELSEWHERE), server(HERE, json!({ "Authorization": "${global:secret:OTHER}" }))] {
        assert_eq!(e.call("ivy", "PUT", &one, Some(json!({ "settings": moved }))).await.0, 403);
    }
    assert_eq!(e.ok("ivy", "GET", servers, None).await[0]["settings"], refers(HERE), "nothing was stored");
    // What doesn't touch where it sends the secret is still theirs.
    for patch in [json!({ "enabled": false }), json!({ "enabled": true }), json!({ "description": "Code" })] {
        e.ok("ivy", "PUT", &one, Some(patch)).await;
    }

    // An agent's people connect it without learning about the secret.
    let connect = format!("/agents/atlas/global-servers/{}", made["id"].as_str().unwrap());
    e.ok("ana", "PUT", &connect, Some(json!({ "connected": true }))).await;
    let listed = e.ok("sam", "GET", "/global-secrets", None).await;
    let uses = &listed["items"][0]["used_by"];
    assert_eq!((&uses[0]["name"], &uses[0]["kind"], &uses[0]["agents"]), (&json!("github"), &json!("mcp"), &json!(1)));
    e.ok("sam", "DELETE", "/global-secrets/GITHUB_TOKEN", None).await;
    assert_eq!(e.ok("ivy", "GET", servers, None).await[0]["missing_secrets"], json!(["GITHUB_TOKEN"]));
    let seen = e.ok("ana", "GET", "/agents/atlas/global-servers", None).await;
    assert_eq!(seen["items"][0]["status"]["state"], "failed", "{seen}");
    assert!(!seen.to_string().contains("GITHUB_TOKEN"), "{seen}");

    // Taking the reference out hands nobody anything.
    e.ok("ivy", "PUT", &one, Some(json!({ "settings": server(ELSEWHERE, json!({ "Authorization": "typed" })) }))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_used_by_an_agents_connection_need_the_right_to_manage_them() {
    let e = env().await;
    let refers = |uri: &str| server(uri, json!({ "Authorization": "Bearer ${secret:TOKEN}" }));
    let new = |settings: Value| Some(json!({ "kind": "mcp", "name": "linear", "settings": settings, "enabled": true }));

    // Whoever manages the secrets may.
    e.ok("ana", "PUT", "/agents/atlas/secrets/TOKEN", Some(json!({ "value": OWN }))).await;
    let made = e.ok("ana", "POST", "/agents/atlas/integrations", new(refers(HERE))).await;
    assert_eq!(made["settings"], refers(HERE), "shown as stored");
    let listed = e.ok("ana", "GET", "/agents/atlas/secrets", None).await;
    let uses = &listed["items"][0]["used_by"];
    assert_eq!(uses[0]["name"], "linear", "{listed}");
    assert!(uses[0].get("agents").is_none());
    for (settings, why) in [
        (server("http://x/${secret:TOKEN}", json!({})), "not a secret field"),
        (server(HERE, json!({ "A": "${secret:}" })), "not a name"),
        (server(HERE, json!({ "A": "${global:secret:T}" })), "for global servers"),
    ] {
        let body = json!({ "kind": "mcp", "name": "other", "settings": settings, "enabled": true });
        assert_eq!(e.call("ana", "POST", "/agents/atlas/integrations", Some(body)).await.0, 422, "{why}");
    }

    // Bob may not, on an agent of his own that someone else set up so.
    let (status, reply) = e.call("bob", "POST", "/agents/nova/integrations", new(refers(HERE))).await;
    assert_eq!(status, 403, "{reply}");
    assert!(reply.to_string().contains("agents:secrets"), "{reply}");
    let made = e.ok("root", "POST", "/agents/nova/integrations", new(refers(HERE))).await;
    let one = format!("/integrations/{}", made["id"].as_str().unwrap());
    for moved in [
        refers(ELSEWHERE),
        json!({ "transport": "local", "command": "sh", "env": { "A": "${secret:TOKEN}" } }),
        server(HERE, json!({ "Authorization": "Bearer ${secret:TOKEN}", "X-Extra": "1" })),
        server(HERE, json!({ "Authorization": "Bearer ${secret:OTHER}" })),
    ] {
        assert_eq!(e.call("bob", "PUT", &one, Some(json!({ "settings": moved }))).await.0, 403, "{moved}");
    }
    let stored = e.ok("bob", "GET", "/agents/nova/integrations", None).await;
    assert_eq!(stored["items"][0]["settings"], refers(HERE), "nothing was stored");
    for patch in [json!({ "enabled": false }), json!({ "enabled": true }), json!({ "name": "tracker" })] {
        e.ok("bob", "PUT", &one, Some(patch)).await;
    }
    let typed = server(ELSEWHERE, json!({ "Authorization": "typed-0123456789" }));
    e.ok("bob", "PUT", &one, Some(json!({ "settings": typed }))).await;
    assert_eq!(e.call("bob", "PUT", &one, Some(json!({ "settings": refers(HERE) }))).await.0, 403, "nor put it back");
    e.ok("bob", "DELETE", &format!("{one}?confirm=true"), None).await;
    e.runtime.shutdown().await.unwrap();
}
