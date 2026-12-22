//! Client mode against a real server edition: the engine's own web access serves the real
//! router on 127.0.0.1, and the `Remote` backend talks to it as an app on another machine would.
//! Version and certificate cases use a tiny stub that answers the capability read, with
//! `tests/certs/` for TLS.

use std::{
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
    backend::{
        Backend,
        remote::{self, Probe, REQUIRED_API, Remote},
        tls::Trust,
    },
    engine::{Engine, SettingsPatch},
    settings::{DesktopSettings, Updates, WebAccess},
};

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A server edition on a free port, with `olive` as its owner (password `owner-pass-1`).
struct Server {
    _ws: tempfile::TempDir,
    _cfg: tempfile::TempDir,
    _engine: Engine,
    base: String,
}

async fn server() -> Server {
    let ws = tempfile::tempdir().unwrap();
    let cfg = tempfile::tempdir().unwrap();
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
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
            return Server { _ws: ws, _cfg: cfg, _engine: engine, base };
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
    let refused = remote.open_inbox(Box::new(|_| {})).await.err().expect("refused");
    assert_eq!(refused.status, 401);
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_inbox_streams_over_a_socket() {
    let server = server().await;
    let (remote, _) = signed_in(&server).await;
    let (tx, rx) = flume::unbounded::<Value>();
    let stream = remote
        .open_inbox(Box::new(move |frame| {
            let _ = tx.send(frame);
        }))
        .await
        .expect("inbox opens");
    let hello = tokio::time::timeout(Duration::from_secs(10), rx.recv_async()).await.expect("a frame").unwrap();
    assert!(hello.is_object(), "{hello}");
    stream.close();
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
