//! Client mode against a real server edition: the engine's own web access serves the real
//! router on 127.0.0.1, and the `Remote` backend talks to it as an app on another machine would.
//! Version and certificate cases use a tiny stub that answers the capability read, with
//! `tests/certs/` for TLS.

mod common;

use std::{
    collections::HashMap,
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use vizier_app::{
    accounts::AccountStatus,
    backend::{
        Backend,
        remote::{self, Probe, REQUIRED_API, Remote},
        tls::Trust,
    },
    desktop::save_file,
    engine::{Engine, SettingsPatch},
    ipc::asset,
    sessions::{Sessions, TokenStore},
    settings::{DesktopSettings, Updates, WebAccess},
    uploads::{Begin, Uploads},
};

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A server edition on a free port, with `olive` as its owner (password `owner-pass-1`).
struct Server {
    _ws: tempfile::TempDir,
    _cfg: tempfile::TempDir,
    engine: Engine,
    port: u16,
    base: String,
}

impl Server {
    async fn web_access(&self, enabled: bool) {
        self.engine
            .settings_set(SettingsPatch {
                close_to_tray: true,
                web_access: WebAccess { enabled, allow_network: false, port: self.port },
                updates: Updates { check_on_start: false },
                base_url: None,
            })
            .await
            .expect("web access changed");
        for _ in 0..50 {
            if reqwest::get(format!("{}/api/v1/ping", self.base)).await.is_ok() == enabled {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("web access did not turn {}", if enabled { "on" } else { "off" });
    }
}

async fn server() -> Server {
    server_with(None).await
}

async fn server_with(max_upload_mb: Option<u64>) -> Server {
    let ws = tempfile::tempdir().unwrap();
    let cfg = tempfile::tempdir().unwrap();
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
    settings.max_upload_mb = max_upload_mb;
    let engine = Engine::new(cfg.path().to_path_buf(), settings);
    engine.start().await;
    engine.setup_owner("olive", Some("owner-pass-1")).await.unwrap();
    let port = free_port();
    engine
        .settings_set(SettingsPatch {
            close_to_tray: true,
            web_access: WebAccess { enabled: true, allow_network: false, port },
            updates: Updates { check_on_start: false },
            base_url: None,
        })
        .await
        .expect("web access on");
    let base = format!("http://127.0.0.1:{port}");
    for _ in 0..50 {
        if reqwest::get(format!("{base}/api/v1/ping")).await.is_ok() {
            return Server { _ws: ws, _cfg: cfg, engine, port, base };
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("web access did not start");
}

fn trust() -> Trust {
    Trust::new(None).unwrap()
}

async fn signed_in(server: &Server) -> (Remote, Arc<AtomicUsize>) {
    let (token, me) = remote::sign_in(&server.base, &trust(), "olive", "owner-pass-1").await.expect("signs in");
    assert_eq!(me.username, "olive");
    let signed_out = Arc::new(AtomicUsize::new(0));
    let count = signed_out.clone();
    let remote = Remote::new(
        server.base.clone(),
        token,
        trust(),
        Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    (remote, signed_out)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_is_probed_signed_into_and_used_as_its_person() {
    let server = server().await;
    let address = server.base.trim_start_matches("http://").to_owned();

    // An address typed without a scheme, on this machine, is plain HTTP and not "insecure".
    let probe = remote::probe(&format!("{address}/api/v1"), None).await;
    let Probe::Ok { base_url, api_version, insecure_http, .. } = &probe else { panic!("{probe:?}") };
    assert_eq!(base_url, &server.base);
    assert_eq!(*api_version, REQUIRED_API);
    assert!(!insecure_http);

    // The server's own refusal comes back as it is.
    let wrong = remote::sign_in(&server.base, &trust(), "olive", "nope").await.unwrap_err();
    assert_eq!(wrong.code, "invalid_credentials");
    assert!(!wrong.message.is_empty());

    let (remote, signed_out) = signed_in(&server).await;
    let me = remote.api("GET", "/auth/users/me", None, vec![]).await.unwrap();
    assert_eq!(me.status, 200, "{me:?}");
    assert_eq!(me.body["data"]["username"], "olive");

    // A write goes through with its body and type.
    let body = json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" });
    let created = remote
        .api("POST", "/agents", Some("application/json"), body.to_string().into_bytes())
        .await
        .unwrap();
    assert!(created.status < 300, "{created:?}");
    let agents = remote.api("GET", "/agents", None, vec![]).await.unwrap();
    assert!(agents.body.to_string().contains("\"plug\""), "{agents:?}");

    // An asset read keeps its status and the headers the window needs.
    let asset = remote.get("/api/v1/status", None, &[], &["content-type"]).await.unwrap();
    assert_eq!(asset.status, 200);
    assert!(asset.headers.iter().any(|(n, _)| n == "content-type"));

    // A file asked for with a POST is written as it came; a refusal comes back, and saves nothing.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Plug.Vizierfile");
    let saved = vizier_app::desktop::save_posted(&remote, "/agents/plug/export", "{}".into(), &file).await.unwrap();
    assert!(saved.is_none(), "{saved:?}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("name: Plug"));
    let refused = dir.path().join("refused.Vizierfile");
    let body = json!({ "schedules": ["lost"] }).to_string();
    let reply = vizier_app::desktop::save_posted(&remote, "/agents/plug/export", body, &refused).await.unwrap().unwrap();
    assert_eq!(reply.status, 409, "{reply:?}");
    assert!(!refused.exists());

    assert_eq!(signed_out.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ended_session_signs_the_account_out() {
    let server = server().await;
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    let remote = Remote::new(
        server.base.clone(),
        "not-a-session".into(),
        trust(),
        Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    let reply = remote.api("GET", "/auth/users/me", None, vec![]).await.unwrap();
    assert_eq!(reply.status, 401);
    assert_eq!(count.load(Ordering::SeqCst), 1);
    let refused = remote.open_inbox(None, Box::new(|_| {})).await.err().expect("refused");
    assert_eq!(refused.status, 401);
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_inbox_streams_over_a_socket() {
    let server = server().await;
    let (remote, _) = signed_in(&server).await;
    let (tx, rx) = flume::unbounded::<Value>();
    let stream = remote
        .open_inbox(None, Box::new(move |frame| {
            let _ = tx.send(frame);
        }))
        .await
        .expect("inbox opens");
    let hello = tokio::time::timeout(Duration::from_secs(10), rx.recv_async()).await.expect("a frame").unwrap();
    assert!(hello.is_object(), "{hello}");
    stream.close();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_turn_runs_through_a_server_topic() {
    let Some(plug) = common::Dummyplug::start() else { return };
    plug.ready().await;
    let server = server().await;
    let (remote, _) = signed_in(&server).await;
    let provider = json!({ "base_url": format!("http://127.0.0.1:{}/v1", plug.port) }).to_string();
    let saved = remote.api("PUT", "/providers/dummyplug", Some("application/json"), provider.into_bytes()).await.unwrap();
    assert!(saved.status < 300, "{saved:?}");
    let agent = json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" }).to_string();
    let created = remote.api("POST", "/agents", Some("application/json"), agent.into_bytes()).await.unwrap();
    assert!(created.status < 300, "{created:?}");

    let (tx, rx) = flume::unbounded::<Value>();
    let topic = remote
        .open_topic("plug", "app", "t1", Box::new(move |frame| {
            let _ = tx.send(frame);
        }))
        .await
        .expect("topic opens");
    topic
        .send(json!({ "timestamp": chrono::Utc::now(), "user": "olive", "content": { "chat": "tools" }, "metadata": {} }))
        .await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let mut seen = vec![];
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_secs(1), rx.recv_async()).await {
            Ok(Ok(frame)) => {
                if frame.to_string().contains("execute_python") {
                    topic.close();
                    return;
                }
                seen.push(frame);
            }
            _ => continue,
        }
    }
    panic!("no `tools` reply over the server topic: {seen:?}");
}

#[test]
fn browser_profiles_are_named_per_server_and_person() {
    let a = remote::profile_key("https://team.example.com", "u1");
    assert_eq!(a, remote::profile_key("https://team.example.com", "u1"), "stable");
    assert_eq!(a.len(), 12);
    assert_ne!(a, remote::profile_key("https://team.example.com", "u2"), "another person");
    assert_ne!(a, remote::profile_key("https://home.lan:8080", "u1"), "another server");
}

// ---------------------------------------------------------------- the account lifecycle

#[derive(Default)]
struct Tokens(std::sync::Mutex<HashMap<String, String>>);

impl TokenStore for Tokens {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(id).cloned())
    }
    fn set(&self, id: &str, token: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(id.into(), token.into());
        Ok(())
    }
    fn delete(&self, id: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(id);
        Ok(())
    }
}

/// The same store, held by the app and by the test.
struct Shared(Arc<Tokens>);

impl TokenStore for Shared {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        self.0.get(id)
    }
    fn set(&self, id: &str, token: &str) -> Result<(), String> {
        self.0.set(id, token)
    }
    fn delete(&self, id: &str) -> Result<(), String> {
        self.0.delete(id)
    }
}

/// The app's accounts, with no This computer: an engine that never starts.
fn app() -> (Arc<Sessions>, tempfile::TempDir) {
    app_with(Arc::new(Tokens::default()))
}

fn app_with(tokens: Arc<Tokens>) -> (Arc<Sessions>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = DesktopSettings::defaults(dir.path());
    settings.workspace = dir.path().join("never-created");
    let engine = Engine::new(dir.path().to_path_buf(), settings);
    (Sessions::new(dir.path().to_path_buf(), engine, Box::new(Shared(tokens))), dir)
}

async fn until(what: &str, secs: u64, mut ok: impl FnMut() -> bool) {
    for _ in 0..secs * 10 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what} within {secs} s");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_the_server_refuses_signs_the_account_out_and_signing_in_again_restores_it() {
    let server = server().await;
    let tokens = Arc::new(Tokens::default());
    let (sessions, _dir) = app_with(tokens.clone());
    let account = sessions.add(&server.base, "olive", "owner-pass-1", None, false).await.expect("added");
    assert_eq!(account.status, AccountStatus::Ready);

    // The session ends on the server's side (expired, revoked): the next request is refused.
    tokens.set(&account.id, "a-session-that-ended").unwrap();
    // As at the next start: the stored session is checked first.
    sessions.activate().await;
    assert_eq!(sessions.account_view(&account.id).unwrap().status, AccountStatus::SignedOut);
    assert_eq!(tokens.get(&account.id).unwrap(), None, "the dead session is forgotten");

    let back = sessions.sign_in(&account.id, "owner-pass-1", None).await.expect("signs in again");
    assert_eq!(back.status, AccountStatus::Ready);
    let me = sessions.backend().api("GET", "/auth/users/me", None, vec![]).await.unwrap();
    assert_eq!(me.status, 200);
}

/// Quickstart §7: an install that only ever used a server never makes a workspace for This
/// computer, and nothing would start its engine.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_only_install_never_sets_up_this_computer() {
    let server = server().await;
    let (sessions, dir) = app();
    assert_eq!(sessions.active_id(), None, "a fresh install starts at the first-run choice");

    let account = sessions.add(&server.base, "olive", "owner-pass-1", None, false).await.expect("added");
    sessions.activate().await;
    let agents = sessions.backend().api("GET", "/agents", None, vec![]).await.unwrap();
    assert_eq!(agents.status, 200);

    assert_eq!(sessions.active_id().as_deref(), Some(account.id.as_str()));
    assert!(!sessions.has_local(), "only an explicit setup adds This computer");
    let workspace = dir.path().join("never-created");
    assert!(!workspace.exists(), "no workspace folder");
    assert!(!workspace.join("vizier.lock").exists(), "no workspace lock");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_goes_away_is_reconnected_when_it_comes_back() {
    let server = server().await;
    let (sessions, _dir) = app();
    let account = sessions.add(&server.base, "olive", "owner-pass-1", None, false).await.expect("added");

    server.web_access(false).await;
    let down = sessions.backend().api("GET", "/agents", None, vec![]).await;
    assert_eq!(down.unwrap_err().code, "unreachable");
    assert_eq!(sessions.account_view(&account.id).unwrap().status, AccountStatus::Unreachable);

    server.web_access(true).await;
    let id = account.id.clone();
    until("reconnected", 30, || sessions.account_view(&id).is_some_and(|a| a.status == AccountStatus::Ready)).await;
    let back = sessions.backend().api("GET", "/agents", None, vec![]).await.unwrap();
    assert_eq!(back.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_web_access_off_ends_what_is_already_connected() {
    let server = server().await;
    let (remote, _) = signed_in(&server).await;
    let (tx, rx) = flume::unbounded::<Value>();
    let _stream = remote
        .open_inbox(None, Box::new(move |frame| {
            let _ = tx.send(frame);
        }))
        .await
        .expect("inbox opens");
    let next = async || tokio::time::timeout(Duration::from_secs(5), rx.recv_async()).await.expect("a frame in time").unwrap();
    assert_eq!(next().await["type"], "hello");
    assert_eq!(remote.api("GET", "/agents", None, vec![]).await.unwrap().status, 200);

    // Saving another setting leaves the connections alone.
    server.web_access(true).await;
    assert!(rx.try_recv().is_err(), "the socket stays open");

    server.web_access(false).await;
    let refused = remote.api("GET", "/agents", None, vec![]).await;
    assert_eq!(refused.expect_err("the kept connection is gone too").code, "unreachable");
    assert_eq!(next().await["__stream_closed"], true);

    // The port is free again at once.
    server.web_access(true).await;
    assert_eq!(remote.api("GET", "/agents", None, vec![]).await.unwrap().status, 200);
}

// ---------------------------------------------------------------- stub servers

/// Answers every request with `capabilities` as the capability read would, over `tls` when given.
async fn stub(capabilities: Value, tls: Option<&str>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let body = json!({ "status": 200, "message": "ok", "data": capabilities }).to_string();
    let response = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let acceptor = tls.map(|name| {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/certs");
        let cert = CertificateDer::from_pem_file(dir.join(format!("{name}.crt"))).unwrap();
        let key = PrivateKeyDer::from_pem_file(dir.join(format!("{name}.key"))).unwrap();
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap();
        tokio_rustls::TlsAcceptor::from(Arc::new(config))
    });
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let (response, acceptor) = (response.clone(), acceptor.clone());
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                match acceptor {
                    Some(acceptor) => {
                        let Ok(mut socket) = acceptor.accept(socket).await else { return };
                        let _ = socket.read(&mut buf).await;
                        let _ = socket.write_all(response.as_bytes()).await;
                        let _ = socket.shutdown().await;
                    }
                    None => {
                        let mut socket = socket;
                        let _ = socket.read(&mut buf).await;
                        let _ = socket.write_all(response.as_bytes()).await;
                    }
                }
            });
        }
    });
    format!("127.0.0.1:{port}")
}

fn caps(api: Option<Value>) -> Value {
    let mut caps = json!({ "version": "9.9.9", "features": [], "flavour": "default", "apps": false });
    if let Some(api) = api {
        caps["api_version"] = api;
    }
    caps
}

#[tokio::test]
async fn a_newer_minor_is_accepted_and_anything_else_refused() {
    let newer = stub(caps(Some(json!({ "major": REQUIRED_API.major, "minor": REQUIRED_API.minor + 5 }))), None).await;
    assert!(remote::probe(&newer, None).await.is_ok());

    for api in [
        Some(json!({ "major": REQUIRED_API.major + 1, "minor": 0 })),
        Some(json!({ "major": REQUIRED_API.major.saturating_sub(1), "minor": 99 })),
        None,
    ] {
        let at = stub(caps(api.clone()), None).await;
        let probe = remote::probe(&at, None).await;
        assert_eq!(probe.code(), Some("incompatible_server"), "{api:?}: {probe:?}");
        let json = serde_json::to_value(&probe).unwrap();
        assert_eq!(json["server_version"], "9.9.9");
        assert!(json["message"].as_str().unwrap().contains("9.9.9"));
    }
    if let Some(minor) = REQUIRED_API.minor.checked_sub(1) {
        let older = stub(caps(Some(json!({ "major": REQUIRED_API.major, "minor": minor }))), None).await;
        assert_eq!(remote::probe(&older, None).await.code(), Some("incompatible_server"));
    }
}

#[tokio::test]
async fn nothing_there_and_not_vizier_are_told_apart() {
    let nothing = format!("127.0.0.1:{}", free_port());
    assert_eq!(remote::probe(&nothing, None).await.code(), Some("unreachable"));
    let other = stub(json!(null), None).await;
    assert_eq!(remote::probe(&other, None).await.code(), Some("not_vizier"));
}

fn sha(name: &str) -> String {
    use rustls::pki_types::{CertificateDer, pem::PemObject};
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/certs/{name}.crt"));
    vizier_app::backend::tls::fingerprint(&CertificateDer::from_pem_file(path).unwrap())
}

#[tokio::test]
async fn a_self_signed_certificate_is_asked_about_then_pinned_and_a_changed_one_refused() {
    let ok = caps(Some(serde_json::to_value(REQUIRED_API).unwrap()));
    let a = stub(ok.clone(), Some("a")).await;
    let https = |at: &str| format!("https://{at}");

    let first = serde_json::to_value(remote::probe(&https(&a), None).await).unwrap();
    assert_eq!(first["code"], "certificate_untrusted", "{first}");
    assert_eq!(first["certificate"]["sha256"], sha("a"));
    assert_eq!(first["certificate"]["subject"], "localhost");
    assert_eq!(first["certificate"]["self_signed"], true);

    assert!(remote::probe(&https(&a), Some(sha("a"))).await.is_ok(), "a trusted certificate connects");

    let b = stub(ok, Some("b")).await;
    let changed = serde_json::to_value(remote::probe(&https(&b), Some(sha("a"))).await).unwrap();
    assert_eq!(changed["code"], "certificate_changed", "{changed}");
    assert_eq!(changed["old_sha256"], sha("a"));
    assert_eq!(changed["certificate"]["sha256"], sha("b"));
}

// ---------------------------------------------------------------- files sent in parts

const PART: usize = 4 * 1024 * 1024;

fn sending(filename: &str, size: usize) -> Begin {
    Begin {
        path: "/files/upload".into(),
        fields: vec![],
        field: "file".into(),
        filename: filename.into(),
        mime: "application/octet-stream".into(),
        size: size as u64,
    }
}

/// The files stored in a workspace, wherever its object store keeps them.
fn stored_files(workspace: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = vec![];
    let mut folders = vec![workspace.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.components().any(|c| c.as_os_str() == "uploads" || c.as_os_str() == "objects") {
                found.push(path);
            }
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_sent_in_parts_arrives_whole_on_either_kind_of_account() {
    let server = server().await;
    let (remote, _) = signed_in(&server).await;
    let backends: [Arc<dyn Backend>; 2] = [Arc::new(server.engine.clone()), Arc::new(remote)];
    let bytes: Vec<u8> = (0..PART * 2 + 12_345).map(|i| (i % 251) as u8).collect();
    for backend in backends {
        let uploads = Uploads::default();
        let id = uploads.begin(backend.clone(), sending("two \"parts\".bin", bytes.len())).unwrap();
        for part in bytes.chunks(PART) {
            uploads.part(id, part.to_vec()).await.unwrap();
        }
        let reply = uploads.finish(id).await.unwrap();
        assert_eq!(reply.status, 201, "{reply:?}");
        assert!(uploads.is_empty());

        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("saved.bin");
        let url = reply.body["data"]["url"].as_str().unwrap();
        save_file(&*backend, url, &dest).await.unwrap();
        assert!(std::fs::read(&dest).unwrap() == bytes);
        // Seen once, it is there without asking again; a part of it is still a part.
        let seen = asset(&*backend, "GET", url, None).await.unwrap();
        let again = asset(&*backend, "GET", url, None).await.unwrap();
        assert!(seen.status == 200 && seen.body == bytes && again.body == bytes && again.headers == seen.headers);
        let rest = asset(&*backend, "GET", url, Some("bytes=100-")).await.unwrap();
        assert_eq!((rest.status, rest.body.len()), (206, 8 * 1024 * 1024));

        // A file that isn't there leaves the one already saved alone, and nothing beside it.
        save_file(&*backend, "/files/none", &dest).await.unwrap_err();
        assert!(std::fs::read(&dest).unwrap() == bytes);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_over_the_limit_is_refused_before_it_is_all_sent() {
    let server = server_with(Some(1)).await;
    let (remote, _) = signed_in(&server).await;
    let backends: [Arc<dyn Backend>; 2] = [Arc::new(server.engine.clone()), Arc::new(remote)];
    for backend in backends {
        let uploads = Uploads::default();
        let id = uploads.begin(backend, sending("big.bin", PART * 8)).unwrap();
        let mut taken = 0;
        for _ in 0..8 {
            if uploads.part(id, vec![7; PART]).await.is_err() {
                break;
            }
            taken += 1;
        }
        assert!(taken < 8, "every part was taken");
        let reply = uploads.finish(id).await.unwrap();
        assert_eq!(reply.status, 413, "{reply:?}");
        assert_eq!(reply.body["code"], "file_too_large", "{reply:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_that_is_not_finished_stores_nothing() {
    let server = server().await;
    let backend: Arc<dyn Backend> = Arc::new(server.engine.clone());
    let before = stored_files(server._ws.path());

    let uploads = Uploads::default();
    let cancelled = uploads.begin(backend.clone(), sending("a.bin", PART * 2)).unwrap();
    uploads.part(cancelled, vec![1; PART]).await.unwrap();
    uploads.cancel(cancelled);
    assert_eq!(uploads.part(cancelled, vec![1; 1]).await.unwrap_err().code, "upload_gone");
    uploads.finish(cancelled).await.unwrap_err();

    // The window went away or the account changed.
    let left = uploads.begin(backend.clone(), sending("b.bin", PART * 2)).unwrap();
    uploads.part(left, vec![1; PART]).await.unwrap();
    uploads.close_all();
    uploads.finish(left).await.unwrap_err();

    // Cut short: fewer bytes than were announced.
    let short = uploads.begin(backend.clone(), sending("c.bin", PART * 2)).unwrap();
    uploads.part(short, vec![1; PART]).await.unwrap();
    assert!(uploads.finish(short).await.is_ok_and(|reply| reply.status == 400));

    // Its page stopped sending.
    let uploads = Uploads::with_idle(Duration::from_millis(200));
    let idle = uploads.begin(backend.clone(), sending("d.bin", PART * 2)).unwrap();
    uploads.part(idle, vec![1; PART]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    uploads.part(idle, vec![1; PART]).await.unwrap_err();
    // The next one clears it away.
    let next = uploads.begin(backend.clone(), sending("e.bin", 1)).unwrap();
    assert_eq!(uploads.len(), 1);
    uploads.cancel(next);

    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(stored_files(server._ws.path()), before);

    // The check above sees a file that was finished.
    let whole = Uploads::default();
    let id = whole.begin(backend, sending("f.bin", 3)).unwrap();
    whole.part(id, vec![1; 3]).await.unwrap();
    assert_eq!(whole.finish(id).await.unwrap().status, 201);
    assert!(stored_files(server._ws.path()).len() > before.len());
}
