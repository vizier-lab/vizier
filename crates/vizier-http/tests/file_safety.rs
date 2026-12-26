//! No stored file runs as Vizier: whatever a file is called or holds, opening its address on
//! the server's own origin never runs its scripts or lets the browser guess another type.

use axum::{body::Body, http::Request};
use serde_json::json;
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, Requester},
    storage::{agent::AgentStorage, user::UserStorage},
};
use vizier_http::embedded::Dispatcher;

const SCRIPT: &[u8] = b"<html><script>document.title = localStorage.length</script></html>";
const SANDBOX: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; media-src 'self'";

struct Env {
    _dir: tempfile::TempDir,
    runtime: VizierRuntime,
    owner: String,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "test-secret".into();
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps();
    let role = deps.storage.create_role("owner", vec![], true).await.unwrap();
    let owner = deps.storage.create_user("owner", "", &role.role_id).await.unwrap().user_id;
    let agent: AgentConfig = serde_json::from_value(json!({
        "name": "A", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap();
    deps.storage.create_agent("agent-a", &agent).await.unwrap();
    Env { _dir: dir, runtime, owner }
}

impl Env {
    /// The address of `name` stored as an upload, and as an artifact.
    async fn store(&self, name: &str, bytes: &[u8]) -> [String; 2] {
        let deps = self.runtime.deps();
        let upload = deps.file_manager.upload(name, bytes.to_vec()).await.unwrap();
        let mime = mime_guess::from_path(name).first_or_octet_stream().to_string();
        let now = vizier_core::time::now();
        let artifact = deps
            .artifacts
            .import("agent-a", Requester::User(self.owner.clone()), name, &mime, bytes, None, now, now)
            .await
            .unwrap();
        [
            format!("/api/v1/files/{}", upload.id),
            format!("/api/v1/agents/agent-a/artifacts/{}/content", artifact.id),
        ]
    }

    async fn get(&self, uri: &str, range: Option<&str>) -> axum::http::Response<Body> {
        let mut req = Request::builder().uri(uri);
        if let Some(range) = range {
            req = req.header("range", range);
        }
        Dispatcher::new(&self.runtime, self.owner.clone())
            .dispatch(req.body(Body::empty()).unwrap())
            .await
    }
}

fn header<'a>(res: &'a axum::http::Response<Body>, name: &str) -> &'a str {
    res.headers().get(name).map(|v| v.to_str().unwrap()).unwrap_or("")
}

/// Every address of `name`, whole and in part, carries the common headers; returns the
/// disposition and the document policy, which must agree everywhere.
async fn served(env: &Env, name: &str, bytes: &[u8]) -> (String, String) {
    let mut seen = Vec::new();
    for uri in env.store(name, bytes).await {
        for (range, status) in [(None, 200), (Some("bytes=0-3"), 206)] {
            let res = env.get(&uri, range).await;
            let at = format!("{name} at {uri} ({range:?})");
            assert_eq!(res.status().as_u16(), status, "{at}");
            assert_eq!(header(&res, "x-content-type-options"), "nosniff", "{at}");
            assert_eq!(header(&res, "referrer-policy"), "no-referrer", "{at}");
            let disposition = header(&res, "content-disposition");
            assert!(disposition.contains("filename*=UTF-8''"), "{at}: {disposition}");
            seen.push((
                disposition.split(';').next().unwrap().to_string(),
                header(&res, "content-security-policy").to_string(),
            ));
        }
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "{name}: {seen:?}");
    seen.pop().unwrap()
}

#[tokio::test]
async fn a_file_that_could_run_is_downloaded_and_sandboxed() {
    let env = env().await;
    for name in ["page.html", "page.htm", "drawing.svg", "page.xhtml", "feed.xml", "code.js", "notes.md", "rows.csv", "thing.unknownext", "noext"] {
        let (disposition, policy) = served(&env, name, SCRIPT).await;
        assert_eq!(disposition, "attachment", "{name}");
        assert_eq!(policy, SANDBOX, "{name}");
    }
}

#[tokio::test]
async fn what_the_browser_only_shows_stays_inline() {
    let env = env().await;
    for name in ["a.png", "a.jpg", "a.gif", "a.webp", "a.avif", "a.mp3", "a.wav", "a.mp4", "a.webm", "a.txt"] {
        let (disposition, policy) = served(&env, name, b"0123456789").await;
        assert_eq!(disposition, "inline", "{name}");
        assert_eq!(policy, SANDBOX, "{name}");
    }
    // A sandboxed document cannot load the browser's own PDF viewer.
    let (disposition, policy) = served(&env, "a.pdf", b"%PDF-1.4 0123").await;
    assert_eq!(disposition, "inline");
    assert!(!policy.contains("sandbox") && policy.contains("default-src 'none'"), "{policy}");
}

#[tokio::test]
async fn html_named_as_an_image_is_only_ever_an_image() {
    let env = env().await;
    for uri in env.store("x.png", SCRIPT).await {
        let res = env.get(&uri, None).await;
        assert_eq!(header(&res, "content-type"), "image/png");
        assert_eq!(header(&res, "x-content-type-options"), "nosniff");
    }
}

/// The network router, with no credential, answers an upload the same way.
#[tokio::test]
async fn an_upload_opened_without_signing_in_is_just_as_safe() {
    let env = env().await;
    let [upload, _] = env.store("page.html", SCRIPT).await;
    let http = env.runtime.deps().config.channels.http.clone().unwrap();
    let res = vizier_http::router(&env.runtime, &http)
        .oneshot(Request::builder().uri(&upload).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert!(header(&res, "content-disposition").starts_with("attachment"));
    assert_eq!(header(&res, "content-security-policy"), SANDBOX);
}
