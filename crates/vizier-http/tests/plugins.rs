//! Plugins over HTTP: who may touch them, and one installed from a folder, set up, updated, put
//! back and removed. The plugin is this test binary, started again.

use std::{path::Path, time::Duration};

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    auth::AuthMethod,
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    storage::user::UserStorage,
};

#[path = "../../vizier-core/src/plugins/test_plugin.rs"]
mod test_plugin;

struct Env {
    router: Router,
    runtime: VizierRuntime,
    tokens: Vec<(&'static str, String)>,
    dir: tempfile::TempDir,
}

/// `petra` installs plugins, `sven` manages everything else in the settings, and `petra-key` is
/// an API key of hers; `voice-key` one that is only for live voice.
async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().join("workspace"));
    config.channels.http.as_mut().unwrap().jwt_secret = "plugins-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps().clone();
    let http = deps.config.channels.http.clone().unwrap();
    let auth = vizier_http::auth::AuthService::new(&http);
    let services = vizier_core::service::Services::new(deps.clone());
    let mut tokens = vec![];
    for (name, permissions) in [
        ("petra", vec!["settings:plugins", "settings:api_keys"]),
        ("sven", vec!["settings:integrations", "settings:secrets", "settings:providers", "settings:api_keys"]),
    ] {
        let permissions: Vec<String> = permissions.into_iter().map(String::from).collect();
        let role = deps.storage.create_role(name, permissions.clone(), false).await.unwrap();
        let user = deps.storage.create_user(name, "", &role.role_id).await.unwrap();
        tokens.push((name, format!("Bearer {}", auth.generate_token(&user.user_id, name, permissions).unwrap())));
        if name == "petra" {
            let who = services.resolve(&user.user_id, AuthMethod::Jwt).await.unwrap();
            for (key, scope) in [("petra-key", None), ("voice-key", Some(vec!["live_voice".to_string()]))] {
                let (_, made) = vizier_core::service::api_keys::create_scoped(&services, &who, key, None, scope).await.unwrap();
                tokens.push((key, format!("ApiKey {made}")));
            }
        }
    }
    Env { router: vizier_http::router(&runtime, &http), runtime, tokens, dir }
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

    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, mut reply) = self.call("petra", method, path, body).await;
        assert!((200..300).contains(&status), "{method} {path}: {status} {reply}");
        reply["data"].take()
    }

    async fn refused(&self, method: &str, path: &str, body: Option<Value>) -> (u16, String, Value) {
        let (status, mut reply) = self.call("petra", method, path, body).await;
        assert!(status >= 400, "{method} {path}: {status} {reply}");
        (status, reply["code"].as_str().unwrap_or_default().to_string(), reply["data"].take())
    }

    /// Ask for `path` until `done`.
    async fn until(&self, path: &str, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..300 {
            let seen = self.ok("GET", path, None).await;
            if done(&seen) {
                return seen;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("{path} never got there: {}", self.ok("GET", path, None).await);
    }

    async fn reviewed(&self, body: Value) -> Value {
        let install = self.ok("POST", "/plugins/installs", Some(body)).await;
        let path = format!("/plugins/installs/{}", install["id"].as_str().unwrap());
        self.until(&path, |install| install["state"] != "fetching").await
    }

    async fn approve(&self, install: &Value, settings: Value) -> Value {
        let path = format!("/plugins/installs/{}", install["id"].as_str().unwrap());
        let body = json!({ "fingerprint": install["fingerprint"], "settings": settings });
        self.ok("POST", &format!("{path}/approve"), Some(body)).await;
        self.until(&path, |install| ["ready", "failed"].contains(&install["state"].as_str().unwrap())).await
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(self.mark()).map_or(0, |text| text.lines().count())
    }

    fn mark(&self) -> std::path::PathBuf {
        self.dir.path().join("starts")
    }

    fn package(&self, version: &str, more: &str) -> Value {
        let folder = self.dir.path().join("package");
        test_plugin::package(&folder, "echo", version, more, &self.mark());
        source(&folder)
    }
}

fn source(folder: &Path) -> Value {
    json!({ "kind": "folder", "path": folder })
}

const MORE: &str = "tools: {}\nsettings:\n  - { key: tone, label: Tone, type: string, for: install, required: true }\n";

#[tokio::test(flavor = "multi_thread")]
async fn plugins_are_for_those_who_may_install_them() {
    let e = env().await;
    let install = json!({ "source": { "kind": "folder", "path": "/nowhere" } });
    for who in ["sven", "voice-key"] {
        for (method, path, body) in [
            ("GET", "/plugins", None),
            ("GET", "/plugins/x", None),
            ("PUT", "/plugins/x", Some(json!({ "enabled": true }))),
            ("DELETE", "/plugins/x", None),
            ("POST", "/plugins/x/restart", None),
            ("POST", "/plugins/x/go-back", None),
            ("GET", "/plugins/x/output", None),
            ("GET", "/plugins/installs", None),
            ("POST", "/plugins/installs", Some(install.clone())),
            ("GET", "/plugins/installs/x", None),
            ("POST", "/plugins/installs/x/approve", Some(json!({ "fingerprint": "x" }))),
            ("POST", "/plugins/installs/x/check", None),
            ("POST", "/plugins/installs/x/cancel", None),
            ("POST", "/plugins/installs/x/retry", None),
            ("GET", "/plugins/installs/x/output", None),
        ] {
            assert_eq!(e.call(who, method, path, body).await.0, 403, "{who} {method} {path}");
        }
    }
    assert_eq!(e.call("petra-key", "GET", "/plugins", None).await.0, 200);
    e.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn plugins_are_installed_set_up_updated_put_back_and_removed() {
    let e = env().await;
    let review = e.reviewed(json!({ "source": e.package("1.0.0", MORE) })).await;
    assert_eq!(review["state"], "review", "{review}");
    assert_eq!(review["review"]["version"], "1.0.0");
    assert_eq!(review["review"]["fields"][0]["key"], "tone");
    assert_eq!(e.ok("GET", "/plugins", None).await, json!([]));

    let approve = format!("/plugins/installs/{}/approve", review["id"].as_str().unwrap());
    let other = e.refused("POST", &approve, Some(json!({ "fingerprint": "other" }))).await;
    assert_eq!((other.0, other.1.as_str()), (409, "changed_since_review"));
    let wrong = json!({ "fingerprint": review["fingerprint"], "settings": { "nothing": 1 } });
    assert_eq!(e.refused("POST", &approve, Some(wrong)).await.0, 400);
    assert_eq!(e.starts(), 0, "nothing of it runs before it is approved");

    let ready = e.approve(&review, json!({ "tone": "calm" })).await;
    assert_eq!(ready["state"], "ready", "{ready}");
    let up = |seen: &Value| seen["plugin"]["health"]["state"] == "ready";
    let first = e.until("/plugins/echo", up).await;
    assert_eq!(first["settings"], json!({ "tone": "calm" }));
    assert_eq!(first["installed_by"], "petra");
    assert_eq!(first["previous"], Value::Null);
    e.until("/plugins/echo/output", |part| part["text"].as_str().unwrap().contains("the test plugin is up")).await;

    let starts = e.starts();
    e.ok("POST", "/plugins/echo/restart", None).await;
    for _ in 0..100 {
        if e.starts() > starts {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(e.starts() > starts, "it was started again");

    // The same files are no update, and other ones are one with what differs.
    let same = e.reviewed(json!({ "update": "echo" })).await;
    assert_eq!((same["state"].as_str(), same["problem"]["code"].as_str()), (Some("failed"), Some("up_to_date")));
    e.package("1.1.0", MORE);
    let update = e.reviewed(json!({ "update": "echo" })).await;
    assert_eq!((update["state"].as_str(), update["is_update"].as_bool()), (Some("review"), Some(true)), "{update}");
    assert!(update["review"]["changes"].is_object());
    assert_eq!(e.ok("GET", "/plugins/echo", None).await["current"]["version"], "1.0.0");
    assert_eq!(e.approve(&update, json!({ "tone": "calm" })).await["state"], "ready");
    let second = e.until("/plugins/echo", up).await;
    assert_eq!((&second["current"]["version"], &second["previous"]["version"]), (&json!("1.1.0"), &json!("1.0.0")));
    let back = e.ok("POST", "/plugins/echo/go-back", None).await;
    assert_eq!(back["current"]["version"], "1.0.0");

    // Policy makes it matter to agents, so that has to be confirmed.
    let required = json!({ "all": { "availability": "required" } });
    let (status, reply) = e.call("sven", "PUT", "/install-integrations/policies/addon/echo", Some(required)).await;
    assert_eq!(status, 200, "{reply}");
    let (status, code, data) = e.refused("PUT", "/plugins/echo", Some(json!({ "enabled": false }))).await;
    assert_eq!((status, code.as_str(), &data["lifts_policy"]), (409, "needs_confirming", &json!(true)));
    let off = e.ok("PUT", "/plugins/echo", Some(json!({ "enabled": false, "confirm": data["confirm"] }))).await;
    assert_eq!(off["plugin"]["health"]["state"], "off");

    e.ok("DELETE", "/plugins/echo", None).await;
    assert_eq!(e.call("petra", "GET", "/plugins/echo", None).await.0, 404);
    e.runtime.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn plugins_bring_their_icon() {
    let e = env().await;
    let folder = e.dir.path().join("package");
    let from = e.package("1.0.0", "tools: {}\nicon: icon.svg\n");
    std::fs::write(folder.join("icon.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    let review = e.reviewed(json!({ "source": from })).await;
    assert_eq!(e.approve(&review, json!({})).await["state"], "ready");
    let request = Request::builder().uri("/api/v1/integrations/kinds/echo/icon").body(Body::empty()).unwrap();
    let mut got = e.router.clone().oneshot(request).await.unwrap();
    for _ in 0..50 {
        if got.status() == 200 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let request = Request::builder().uri("/api/v1/integrations/kinds/echo/icon").body(Body::empty()).unwrap();
        got = e.router.clone().oneshot(request).await.unwrap();
    }
    assert_eq!(got.headers()["content-type"], "image/svg+xml");
    assert!(got.headers()["content-security-policy"].to_str().unwrap().contains("default-src 'none'"));
    let bytes = axum::body::to_bytes(got.into_body(), 1 << 20).await.unwrap();
    assert!(bytes.starts_with(b"<svg xmlns"));
    e.runtime.shutdown().await.unwrap();
}
