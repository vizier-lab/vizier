//! Previews and caching over the real routers: what each address answers, for how long a
//! browser may keep it, and who may read it.

use std::io::Cursor;

use axum::{body::Body, http::Request};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use serde_json::json;
use vizier_core::{
    artifacts::SourceFile,
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, Requester, VizierChannelId, VizierSession},
    storage::{agent::AgentStorage, session_file::SessionFileStorage, upload::UploadStorage, user::UserStorage},
};
use vizier_http::embedded::Dispatcher;

const KEEP: &str = "private, max-age=31536000, immutable";
const ASK_AGAIN: &str = "private, no-cache";

struct Env {
    _dir: tempfile::TempDir,
    runtime: VizierRuntime,
    owner: String,
    stranger: String,
}

struct Reply {
    status: u16,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", |v| v.to_str().unwrap())
    }

    fn picture(&self) -> DynamicImage {
        image::load_from_memory(&self.body).unwrap()
    }

    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "test-secret".into();
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let deps = runtime.deps();
    let role = deps.storage.create_role("owner", vec![], true).await.unwrap();
    let plain = deps.storage.create_role("plain", vec![], false).await.unwrap();
    let owner = deps.storage.create_user("owner", "", &role.role_id).await.unwrap().user_id;
    let stranger = deps.storage.create_user("stranger", "", &plain.role_id).await.unwrap().user_id;
    let agent: AgentConfig = serde_json::from_value(json!({
        "name": "A", "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap();
    deps.storage.create_agent("agent-a", &agent).await.unwrap();
    Env { _dir: dir, runtime, owner, stranger }
}

impl Env {
    async fn upload(&self, name: &str, bytes: Vec<u8>) -> String {
        let record = self.runtime.deps().file_manager.upload(name, bytes).await.unwrap();
        self.runtime.deps().storage.set_upload_owner(&record.id, &self.owner).await.unwrap();
        format!("/api/v1/files/{}", record.id)
    }

    async fn artifact(&self, name: &str, mime: &str, bytes: &[u8]) -> String {
        let now = vizier_core::time::now();
        let actor = Requester::User(self.owner.clone());
        let artifacts = &self.runtime.deps().artifacts;
        let made = artifacts.import("agent-a", actor, name, mime, bytes, None, now, now).await.unwrap();
        format!("/api/v1/agents/agent-a/artifacts/{}/content", made.id)
    }

    async fn get_as(&self, user: &str, uri: &str, headers: &[(&str, &str)]) -> Reply {
        let mut request = Request::builder().uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = Dispatcher::new(&self.runtime, user.to_string())
            .dispatch(request.body(Body::empty()).unwrap())
            .await;
        let (parts, body) = response.into_parts();
        let body = axum::body::to_bytes(body, 64 << 20).await.unwrap().to_vec();
        Reply { status: parts.status.as_u16(), headers: parts.headers, body }
    }

    async fn get(&self, uri: &str) -> Reply {
        self.get_as(&self.owner, uri, &[]).await
    }
}

fn picture(width: u32, height: u32, colour: [u8; 3]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, Rgb(colour)))
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

#[tokio::test]
async fn an_image_comes_in_the_size_asked_for() {
    let env = env().await;
    let original = picture(3000, 1500, [200, 30, 30]);
    let addresses = [
        env.upload("photo.png", original.clone()).await,
        env.artifact("photo.png", "image/png", &original).await,
    ];
    for at in &addresses {
        for (size, width) in [("card", 480), ("screen", 2560)] {
            let small = env.get(&format!("{at}?size={size}")).await;
            assert_eq!(small.status, 200, "{at}");
            assert_eq!(small.picture().width(), width);
            assert_eq!(small.header("content-type"), "image/jpeg");
            assert_eq!(small.header("content-disposition"), "inline; filename*=UTF-8''photo.jpg");
            assert_eq!(small.header("x-content-type-options"), "nosniff");
            assert!(small.header("content-security-policy").starts_with("sandbox;"));
        }
        assert!(env.get(at).await.body == original, "the original is untouched");

        let part = env.get_as(&env.owner, &format!("{at}?size=card"), &[("range", "bytes=0-1")]).await;
        assert_eq!((part.status, part.body.as_slice()), (206, [0xff, 0xd8].as_slice()));
        let past = env.get_as(&env.owner, &format!("{at}?size=card"), &[("range", "bytes=99999999-")]).await;
        assert_eq!(past.status, 416);
    }
}

#[tokio::test]
async fn an_image_that_fits_is_the_original_at_any_size() {
    let env = env().await;
    let small = picture(60, 40, [1, 2, 3]);
    let at = env.upload("icon.png", small.clone()).await;
    for size in ["card", "screen"] {
        let reply = env.get(&format!("{at}?size={size}")).await;
        assert_eq!((reply.status, reply.header("content-type")), (200, "image/png"));
        assert!(reply.body == small);
    }
}

#[tokio::test]
async fn what_has_no_preview_says_so_and_is_not_kept() {
    let env = env().await;
    let addresses = [
        env.upload("notes.txt", b"words".to_vec()).await,
        env.upload("broken.png", picture(900, 900, [9, 9, 9])[..200].to_vec()).await,
        env.artifact("drawing.svg", "image/svg+xml", b"<svg/>").await,
    ];
    for at in &addresses {
        let refused = env.get(&format!("{at}?size=card")).await;
        assert_eq!(refused.status, 415, "{at}");
        assert_eq!(refused.json()["code"], "no_preview");
        assert_eq!(refused.header("cache-control"), "no-store");
        assert_eq!(env.get(&format!("{at}?size=huge")).await.status, 400);
        assert_eq!(env.get(at).await.status, 200, "the file itself is still there");
    }
    let gone = env.get("/api/v1/files/00000000-0000-0000-0000-000000000000?size=card").await;
    assert_eq!((gone.status, gone.header("cache-control")), (404, "no-store"));
}

#[tokio::test]
async fn an_upload_is_kept_for_good() {
    let env = env().await;
    let at = env.upload("photo.png", picture(900, 900, [5, 90, 5])).await;
    let mut tags = vec![];
    for uri in [at.clone(), format!("{at}?size=card"), format!("{at}?size=screen")] {
        let first = env.get(&uri).await;
        assert_eq!(first.header("cache-control"), KEEP);
        assert_eq!(first.header("vary"), "Authorization, Cookie", "who asks decides the answer");
        let tag = first.header("etag").to_string();
        for known in [tag.clone(), format!("W/{tag}"), format!("\"other\", {tag}"), "*".into()] {
            let again = env.get_as(&env.owner, &uri, &[("if-none-match", &known)]).await;
            assert_eq!((again.status, again.body.len()), (304, 0), "{known}");
            assert_eq!((again.header("etag"), again.header("cache-control")), (tag.as_str(), KEEP));
        }
        assert_eq!(env.get_as(&env.owner, &uri, &[("if-none-match", "\"other\"")]).await.status, 200);
        tags.push(tag);
    }
    tags.sort();
    tags.dedup();
    assert_eq!(tags.len(), 3, "each size has a tag of its own");
}

#[tokio::test]
async fn an_artifact_is_kept_only_under_its_current_version() {
    let env = env().await;
    let deps = env.runtime.deps();
    let at = env.artifact("plot.png", "image/png", &picture(900, 900, [250, 0, 0])).await;
    let keeps = async |uri: String| {
        let reply = env.get(&uri).await;
        assert_eq!((reply.status, reply.header("vary")), (200, "Authorization, Cookie"), "{uri}");
        reply.header("cache-control").to_string()
    };
    assert_eq!(keeps(format!("{at}?v=1")).await, KEEP);
    assert_eq!(keeps(format!("{at}?v=1&size=card")).await, KEEP);
    assert_eq!(keeps(at.clone()).await, ASK_AGAIN);
    assert_eq!(keeps(format!("{at}?v=2")).await, ASK_AGAIN);
    let old = env.get(&format!("{at}?size=card")).await;

    // Replaced from a file of the conversation.
    let session = VizierSession("agent-a".into(), VizierChannelId::from_web("owner", "vizier-webui"), Some("t".into()));
    let blue = picture(900, 900, [0, 0, 250]);
    let file = deps.file_manager.upload("new.png", blue.clone()).await.unwrap();
    deps.storage.add_session_file(&session, "new.png", "image/png", blue.len() as u64, &file.id).await.unwrap();
    let source = SourceFile { session, filename: "new.png".into() };
    let actor = Requester::User(env.owner.clone());
    deps.artifacts.replace("agent-a", actor, "plot.png", &source).await.unwrap();

    let known = old.header("etag").to_string();
    let new = env.get_as(&env.owner, &format!("{at}?size=card"), &[("if-none-match", &known)]).await;
    assert_eq!(new.status, 200, "the old picture is not taken for the new one");
    assert!(new.picture().to_rgb8().get_pixel(9, 9).0[2] > 200);
    assert_eq!(keeps(format!("{at}?v=1&size=card")).await, ASK_AGAIN);
    assert_eq!(keeps(format!("{at}?v=2&size=card")).await, KEEP);
    let kept = deps.blobs.list(&vizier_core::storage::blob::BlobKey::new("previews").unwrap()).await.unwrap();
    assert!(kept.iter().all(|m| m.key.as_str().contains("content.v2/")), "{kept:?}");
}

#[tokio::test]
async fn a_preview_is_as_private_as_its_artifact() {
    let env = env().await;
    let at = env.artifact("plot.png", "image/png", &picture(900, 900, [1, 1, 1])).await;
    let tag = env.get(&format!("{at}?size=card&v=1")).await.header("etag").to_string();
    for uri in [at.clone(), format!("{at}?size=card&v=1")] {
        let refused = env.get_as(&env.stranger, &uri, &[("if-none-match", &tag)]).await;
        assert!(matches!(refused.status, 403 | 404), "{}", refused.status);
        assert_eq!(refused.header("cache-control"), "no-store");
    }
}
