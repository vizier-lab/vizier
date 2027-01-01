//! Who may read an uploaded file, over the real router: its uploader, those who may open a
//! conversation it is in, and those who see the agent whose picture it is.
//!
//! `alice` owns `agent-a` and shares it with `bob` (chat only) and `eve` (chat only). `dan` has no
//! part in it, and `root` is the system role.

use axum::{Router, body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, SessionHistoryContent, VizierChannelId, VizierSession},
    storage::{agent::AgentStorage, history::HistoryStorage, session_file::SessionFileStorage, user::UserStorage},
};
use vizier_http::auth::AuthService;

struct Env {
    router: Router,
    runtime: VizierRuntime,
    auth: AuthService,
    ids: std::collections::HashMap<&'static str, String>,
    _dir: tempfile::TempDir,
}

const PEOPLE: [&str; 5] = ["alice", "bob", "eve", "dan", "root"];

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "files-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let system = storage.create_role("system", vec![], true).await.unwrap();
    let plain = storage.create_role("plain", vec![], false).await.unwrap();
    let mut ids = std::collections::HashMap::new();
    for name in PEOPLE {
        let role = if name == "root" { &system } else { &plain };
        ids.insert(name, storage.create_user(name, "", &role.role_id).await.unwrap().user_id);
    }
    let mut agent: AgentConfig = serde_json::from_value(json!({
        "name": "A", "owner_id": ids["alice"], "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap();
    agent.shared_to = serde_json::from_value(json!([
        { "user_id": ids["bob"], "grants": ["chat"] },
        { "user_id": ids["eve"], "grants": ["chat"] },
    ]))
    .unwrap();
    storage.create_agent("agent-a", &agent).await.unwrap();
    let router = vizier_http::router(&runtime, &http_cfg);
    Env { router, runtime, auth: AuthService::new(&http_cfg), ids, _dir: dir }
}

impl Env {
    fn token(&self, name: &str) -> String {
        self.auth.generate_token(&self.ids[name], name, vec![]).unwrap()
    }

    async fn send(&self, request: Request<Body>) -> (u16, Vec<u8>, axum::http::HeaderMap) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = axum::body::to_bytes(body, 1 << 20).await.unwrap().to_vec();
        (parts.status.as_u16(), body, parts.headers)
    }

    async fn json(&self, who: &str, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", format!("Bearer {}", self.token(who)))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (status, body, _) = self.send(request).await;
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    /// Upload as `who` through the API; the file's id.
    async fn upload(&self, who: &str) -> String {
        let (status, answer) =
            self.json(who, "POST", "/api/v1/files/upload", json!({ "file": "c2VjcmV0", "filename": "a.txt" })).await;
        assert_eq!(status, 201);
        answer["data"]["file_id"].as_str().unwrap().to_string()
    }

    /// An upload no person sent, as an agent's tool makes one.
    async fn made(&self) -> String {
        self.runtime.deps().file_manager.upload("a.txt", b"secret".to_vec()).await.unwrap().id
    }

    async fn status(&self, who: &str, id: &str) -> u16 {
        let request = Request::builder()
            .uri(format!("/api/v1/files/{id}"))
            .header("authorization", format!("Bearer {}", self.token(who)))
            .body(Body::empty())
            .unwrap();
        self.send(request).await.0
    }

    /// Who of everyone may read the file.
    async fn readers(&self, id: &str) -> Vec<&'static str> {
        let mut readers = vec![];
        for name in PEOPLE {
            match self.status(name, id).await {
                200 => readers.push(name),
                404 => {}
                other => panic!("{name}: {other}"),
            }
        }
        readers
    }

    async fn put_in(&self, channel: VizierChannelId, id: &str) {
        let session = VizierSession("agent-a".into(), channel, Some("t".into()));
        self.runtime.deps().storage.add_session_file(&session, "a.txt", "text/plain", 6, id).await.unwrap();
    }

    async fn attach(&self, who: &str, content: Value) -> (u16, Value) {
        let body = json!({
            "channel_id": "vizier-webui", "topic_id": "t", "content": "hi",
            "attachments": [{ "filename": "a.txt", "content": content }],
        });
        self.json(who, "POST", "/api/v1/agents/agent-a/chat", body).await
    }
}

#[tokio::test]
async fn an_upload_is_its_uploaders_alone_and_needs_a_session() {
    let env = env().await;
    let id = env.upload("bob").await;
    assert_eq!(env.readers(&id).await, ["bob"], "not even the system role reads a private file");

    let bare = |uri: String| Request::builder().uri(uri).body(Body::empty()).unwrap();
    let (status, body, _) = env.send(bare(format!("/api/v1/files/{id}"))).await;
    assert_eq!(status, 401);
    assert!(!String::from_utf8_lossy(&body).contains("secret"));

    // Someone else's file and none at all look the same.
    let gone = env.status("dan", "00000000-0000-0000-0000-000000000000").await;
    assert_eq!((env.status("dan", &id).await, gone), (404, 404));
}

#[tokio::test]
async fn the_files_cookie_opens_files_and_nothing_else() {
    let env = env().await;
    let id = env.upload("bob").await;
    let with = |uri: &str, token: &str| {
        Request::builder().uri(uri).header("cookie", format!("theme=dark; vizier_files={token}")).body(Body::empty()).unwrap()
    };
    let file = format!("/api/v1/files/{id}");

    let (status, body, headers) = env.send(with(&file, &env.token("bob"))).await;
    assert_eq!((status, body.as_slice()), (200, b"secret".as_slice()));
    assert_eq!(headers["vary"], "Authorization, Cookie", "a browser two people share keeps a copy for each");
    assert_eq!(env.send(with(&file, &env.token("dan"))).await.0, 404);
    assert_eq!(env.send(with(&file, "nonsense")).await.0, 401);
    for uri in ["/api/v1/auth/users/me", "/api/v1/agents", "/api/v1/agents/agent-a/artifacts"] {
        assert_eq!(env.send(with(uri, &env.token("bob"))).await.0, 401, "{uri}");
    }
}

/// A browser drops a cookie over 4096 bytes, and the token lists its person's permissions.
#[tokio::test]
async fn a_session_with_every_permission_fits_in_the_cookie() {
    let env = env().await;
    let root = env.runtime.deps().storage.get_user_by_id(&env.ids["root"]).await.unwrap().unwrap();
    let (_, answer) = env.json("root", "GET", "/api/v1/auth/roles/available-permissions", Value::Null).await;
    let all: Vec<String> = serde_json::from_value(answer["data"]["permissions"].clone()).unwrap();
    assert!(all.len() > 10);
    let token = env.auth.generate_token(&root.user_id, &"n".repeat(64), all).unwrap();
    assert!(token.len() < 3800, "{}", token.len());
}

#[tokio::test]
async fn a_file_follows_the_conversations_it_is_in() {
    let env = env().await;
    let cases: [(VizierChannelId, &[&str]); 6] = [
        (VizierChannelId::HTTP("bob".into(), "vizier-webui".into()), &["bob"]),
        // Someone who may not see the agent reads nothing of it, their name on it or not.
        (VizierChannelId::HTTP("dan".into(), "vizier-webui".into()), &[]),
        (VizierChannelId::DiscordChanel(7), &["alice", "root"]),
        (VizierChannelId::Consultation("agent-b".into()), &["alice", "root"]),
        (VizierChannelId::Task("daily".into(), vizier_core::time::now()), &["alice", "root"]),
        (VizierChannelId::System, &[]),
    ];
    for (channel, expected) in cases {
        let id = env.made().await;
        assert!(env.readers(&id).await.is_empty(), "a file nothing is known of is nobody's");
        env.put_in(channel.clone(), &id).await;
        assert_eq!(env.readers(&id).await, expected, "{channel:?}");
    }
}

#[tokio::test]
async fn knowing_an_id_does_not_let_anyone_take_the_file() {
    let env = env().await;
    let id = env.upload("bob").await;
    let url = format!("/api/v1/files/{id}");

    for content in [json!({ "local": url }), json!({ "local": id }), json!({ "local": format!("{}{url}", "/api/v1/files/") })] {
        let (status, answer) = env.attach("eve", content.clone()).await;
        assert_eq!(status, 400, "{content}: {answer}");
    }
    // Its address in a message, and as an attachment that is not one, links nothing.
    let eve = VizierSession("agent-a".into(), VizierChannelId::from_web("eve", "vizier-webui"), Some("t".into()));
    let said = SessionHistoryContent::AssistantMessage(format!("![x]({url})"));
    env.runtime.deps().storage.save_session_history(eve, said).await.unwrap();
    assert_eq!(env.readers(&id).await, ["bob"]);

    // Alice may edit the agent, but may not make bob's file its picture.
    let face = json!({ "style": null, "color": null, "seed": null, "avatar_url": url });
    let (status, _) = env.json("alice", "PUT", "/api/v1/agents/agent-a/profile", face).await;
    assert_eq!(status, 400);
    assert_eq!(env.readers(&id).await, ["bob"]);
}

#[tokio::test]
async fn a_picture_is_seen_by_everyone_who_sees_the_agent() {
    let env = env().await;
    let id = env.upload("alice").await;
    let face = json!({ "style": null, "color": null, "seed": null, "avatar_url": format!("/api/v1/files/{id}") });
    let (status, answer) = env.json("alice", "PUT", "/api/v1/agents/agent-a/profile", face).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(env.readers(&id).await, ["alice", "bob", "eve", "root"]);
}

/// The artifact keeps its own rule, and its source file keeps the conversation's.
#[tokio::test]
async fn an_artifact_does_not_open_the_file_it_was_made_from() {
    use vizier_core::{artifacts::SourceFile, schema::Requester};
    let env = env().await;
    let id = env.made().await;
    let channel = VizierChannelId::HTTP("bob".into(), "vizier-webui".into());
    env.put_in(channel.clone(), &id).await;
    let source = SourceFile {
        session: VizierSession("agent-a".into(), channel, Some("t".into())),
        filename: "a.txt".into(),
    };
    let artifact =
        env.runtime.deps().artifacts.promote("agent-a", Requester::User("bob".into()), &source, None).await.unwrap();
    let uri = format!("/api/v1/agents/agent-a/artifacts/{}/content", artifact.id);
    let read = |who: &str| {
        Request::builder().uri(&uri).header("authorization", format!("Bearer {}", env.token(who))).body(Body::empty()).unwrap()
    };
    assert_eq!(env.send(read("alice")).await.0, 200);
    assert_ne!(env.send(read("dan")).await.0, 200);
    assert_eq!(env.readers(&id).await, ["bob"]);
}

/// A face is for everyone signed in, and only while it is the person's photo.
#[tokio::test]
async fn a_profile_photo_is_seen_by_everyone_signed_in() {
    let env = env().await;
    let png = |side: u32| {
        let mut bytes = std::io::Cursor::new(vec![]);
        image::RgbImage::new(side, side).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes.into_inner())
    };
    let (status, sent) =
        env.json("bob", "POST", "/api/v1/files/upload", json!({ "file": png(128), "filename": "me.png" })).await;
    assert_eq!(status, 201);
    let upload = sent["data"]["file_id"].as_str().unwrap().to_string();

    let profile = "/api/v1/auth/users/me/profile";
    let change = json!({ "avatar": "photo", "photo_upload": upload });
    let (status, refused) = env.json("eve", "PUT", profile, change.clone()).await;
    assert_eq!((status, &refused["code"]), (422, &json!("photo_not_found")), "{refused}");

    let (status, saved) = env.json("bob", "PUT", profile, change).await;
    assert_eq!(status, 200, "{saved}");
    let photo = saved["data"]["photo"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert_ne!(photo, upload, "the photo is a picture of its own, without what the upload carried");
    assert_eq!(env.readers(&photo).await, PEOPLE);
    let bare = Request::builder().uri(format!("/api/v1/files/{photo}")).body(Body::empty()).unwrap();
    assert_eq!(env.send(bare).await.0, 401);

    let (_, seen) = env.json("dan", "GET", &format!("/api/v1/people?ids={},nobody", env.ids["bob"]), Value::Null).await;
    assert_eq!(seen["data"].as_array().unwrap().len(), 1, "{seen}");
    assert_eq!(seen["data"][0]["photo"], saved["data"]["photo"]);
    assert!(seen["data"][0].get("notes").is_none());

    let (status, _) = env.json("bob", "PUT", profile, json!({ "avatar": "drawn" })).await;
    assert_eq!(status, 200);
    assert!(env.readers(&photo).await.is_empty(), "a photo taken down is gone");
}
