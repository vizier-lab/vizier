//! Uploads over the real routers: both bodies, the limit, and what is left behind when one
//! does not arrive whole.

use std::path::Path;

use axum::{body::{Body, Bytes}, http::Request};
use base64::Engine;
use futures::StreamExt;
use serde_json::{Value, json};
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    storage::user::UserStorage,
};
use vizier_http::embedded::Dispatcher;

const MB: usize = 1024 * 1024;

struct Env {
    dir: tempfile::TempDir,
    runtime: VizierRuntime,
    user: String,
}

async fn env(max_mb: u64) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().to_path_buf());
    config.channels.http.as_mut().unwrap().jwt_secret = "test-secret".into();
    config.uploads.max_mb = max_mb;
    let runtime = VizierRuntime::start(RuntimeOptions { config, ..Default::default() }).await.unwrap();
    let storage = &runtime.deps().storage;
    let role = storage.create_role("plain", vec![], false).await.unwrap();
    let user = storage.create_user("sam", "", &role.role_id).await.unwrap().user_id;
    Env { dir, runtime, user }
}

/// The parts of a form around one file.
fn around(field: &str, filename: Option<&str>) -> (String, String) {
    let name = filename.map(|name| format!("; filename=\"{name}\"")).unwrap_or_default();
    (
        format!("--cut\r\nContent-Disposition: form-data; name=\"{field}\"{name}\r\nContent-Type: application/octet-stream\r\n\r\n"),
        "\r\n--cut--\r\n".to_string(),
    )
}

fn form(field: &str, filename: Option<&str>, bytes: &[u8]) -> Vec<u8> {
    let (before, after) = around(field, filename);
    [before.as_bytes(), bytes, after.as_bytes()].concat()
}

fn post(kind: &str) -> axum::http::request::Builder {
    Request::builder().method("POST").uri("/api/v1/files/upload").header("content-type", kind)
}

const FORM: &str = "multipart/form-data; boundary=cut";

impl Env {
    async fn send(&self, request: Request<Body>) -> (u16, Value) {
        let response = Dispatcher::new(&self.runtime, self.user.clone()).dispatch(request).await;
        let status = response.status().as_u16();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    /// A form as a browser sends it, its length known.
    async fn form(&self, body: Vec<u8>) -> (u16, Value) {
        let request = post(FORM).header("content-length", body.len());
        self.send(request.body(Body::from(body)).unwrap()).await
    }

    async fn chunks(&self, chunks: Vec<std::io::Result<Bytes>>) -> (u16, Value) {
        let body = Body::from_stream(futures::stream::iter(chunks));
        self.send(post(FORM).body(body).unwrap()).await
    }

    async fn base64(&self, filename: &str, bytes: &[u8]) -> (u16, Value) {
        let file = base64::engine::general_purpose::STANDARD.encode(bytes);
        let body = json!({ "file": file, "filename": filename }).to_string();
        self.send(post("application/json").body(Body::from(body)).unwrap()).await
    }

    async fn stored(&self, answer: &Value) -> (String, Vec<u8>) {
        let id = answer["data"]["file_id"].as_str().unwrap();
        self.runtime.deps().file_manager.get(id).await.unwrap()
    }

    /// Everything under `uploads/`, half-written files included.
    fn left(&self) -> Vec<String> {
        fn walk(dir: &Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match entry.path() {
                    path if path.is_dir() => walk(&path, found),
                    path => found.push(path.display().to_string()),
                }
            }
        }
        let mut found = vec![];
        walk(&self.dir.path().join("uploads"), &mut found);
        found
    }
}

fn refused_as_too_large((status, body): (u16, Value)) {
    assert_eq!((status, body["code"].as_str()), (413, Some("file_too_large")), "{body}");
    assert!(body["message"].as_str().unwrap().contains("1 MB"), "{body}");
}

#[tokio::test]
async fn a_form_and_the_old_body_both_store_the_file() {
    let env = env(1).await;
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let (status, body) = env.form(form("file", Some("a b.bin"), &bytes)).await;
    assert_eq!((status, body["data"]["filename"].as_str()), (201, Some("a b.bin")), "{body}");
    assert_eq!(env.stored(&body).await, ("a b.bin".to_string(), bytes.clone()));

    let (status, body) = env.base64("old.bin", &bytes).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(env.stored(&body).await, ("old.bin".to_string(), bytes));
}

#[tokio::test]
async fn a_file_at_the_limit_is_kept_and_one_over_it_is_refused() {
    let env = env(1).await;
    assert_eq!(env.form(form("file", Some("a.bin"), &vec![1; MB])).await.0, 201);
    assert_eq!(env.base64("a.bin", &vec![1; MB]).await.0, 201);
    assert_eq!(env.left().len(), 2);

    // Just over, so only counting tells; and far over, which the declared length tells.
    refused_as_too_large(env.form(form("file", Some("a.bin"), &vec![1; MB + 1])).await);
    refused_as_too_large(env.form(form("file", Some("a.bin"), &vec![1; 3 * MB])).await);
    refused_as_too_large(env.base64("a.bin", &vec![1; MB + 1]).await);
    refused_as_too_large(env.base64("a.bin", &vec![1; 3 * MB]).await);
    assert_eq!(env.left().len(), 2);
}

#[tokio::test]
async fn a_declared_length_over_the_limit_is_refused_without_reading() {
    let env = env(1).await;
    let body = Body::from_stream(futures::stream::pending::<std::io::Result<Bytes>>());
    let request = post(FORM).header("content-length", 50 * MB).body(body).unwrap();
    refused_as_too_large(env.send(request).await);
}

#[tokio::test]
async fn a_body_of_unknown_length_stops_at_the_limit() {
    let env = env(1).await;
    let (before, _) = around("file", Some("endless.bin"));
    // It never ends: the answer comes because the count does.
    let endless = futures::stream::repeat_with(|| Ok::<_, std::io::Error>(Bytes::from(vec![0; 64 * 1024])));
    let body = futures::stream::iter([Ok(Bytes::from(before))]).chain(endless);
    let request = post(FORM).body(Body::from_stream(body)).unwrap();
    refused_as_too_large(env.send(request).await);
    let endless = futures::stream::repeat_with(|| Ok::<_, std::io::Error>(Bytes::from(vec![b'a'; 64 * 1024])));
    let request = post("application/json").body(Body::from_stream(endless)).unwrap();
    refused_as_too_large(env.send(request).await);
    assert!(env.left().is_empty(), "{:?}", env.left());
}

#[tokio::test]
async fn an_upload_that_breaks_off_leaves_nothing() {
    let env = env(0).await;
    let (before, _) = around("file", Some("half.bin"));
    let part = || Ok(Bytes::from(vec![0; 256 * 1024]));
    let gone = Err(std::io::Error::other("connection reset"));
    let (status, _) = env.chunks(vec![Ok(before.clone().into()), part(), part(), gone]).await;
    assert_eq!(status, 400);
    // The end of the form never came.
    let (status, _) = env.chunks(vec![Ok(before.into()), part()]).await;
    assert_eq!(status, 400);
    assert!(env.left().is_empty(), "{:?}", env.left());
}

#[tokio::test]
async fn a_request_dropped_midway_leaves_nothing() {
    let env = env(0).await;
    let (before, _) = around("file", Some("half.bin"));
    let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Bytes>>(1);
    let rx = futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|chunk| (chunk, rx)) });
    let request = post(FORM).body(Body::from_stream(rx)).unwrap();
    let sending = async {
        tx.send(Ok(before.into())).await.unwrap();
        for _ in 0..4 {
            tx.send(Ok(Bytes::from(vec![0; 256 * 1024]))).await.unwrap();
        }
        while env.left().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    // As a server does when the client hangs up: the handler goes, and then its body.
    tokio::select! {
        _ = env.send(request) => panic!("answered an unfinished upload"),
        _ = sending => {}
    }
    drop(tx);
    for _ in 0..400 {
        if env.left().is_empty() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("left behind: {:?}", env.left());
}

#[tokio::test]
async fn what_is_no_file_is_refused() {
    let env = env(25).await;
    for body in [
        form("other", Some("a.txt"), b"x"),
        form("file", None, b"x"),
        form("file", Some("a.txt"), b""),
        b"not a form".to_vec(),
    ] {
        assert_eq!(env.form(body).await.0, 400);
    }
    for body in [json!({ "file": "", "filename": "a" }), json!({ "file": "%%", "filename": "a" }), json!({})] {
        let request = post("application/json").body(Body::from(body.to_string())).unwrap();
        assert_eq!(env.send(request).await.0, 400, "{body}");
    }
    assert!(env.left().is_empty(), "{:?}", env.left());
}

#[tokio::test]
async fn ten_uploads_at_once_each_keep_their_own_bytes() {
    let env = env(25).await;
    let sent: Vec<Vec<u8>> = (0..10u8).map(|i| vec![i; MB + usize::from(i)]).collect();
    let answers = futures::future::join_all(sent.iter().enumerate().map(|(i, bytes)| {
        env.form(form("file", Some(&format!("{i}.bin")), bytes))
    }))
    .await;
    for (i, (status, body)) in answers.iter().enumerate() {
        assert_eq!(*status, 201, "{body}");
        assert_eq!(env.stored(body).await, (format!("{i}.bin"), sent[i].clone()));
    }
}

#[tokio::test]
async fn the_capabilities_name_the_limit() {
    for (max_mb, said) in [(25, json!(25 * MB)), (0, Value::Null)] {
        let env = env(max_mb).await;
        let request = Request::builder().uri("/api/v1/utils/capabilities").body(Body::empty()).unwrap();
        let (_, body) = env.send(request).await;
        assert_eq!(body["data"].get("max_upload_bytes"), Some(&said), "{body}");
    }
}
