//! Remote mode through the app's own streams: a conversation hosted by the window on this
//! computer's engine, and on a server account, while a phone sends in it over a server socket.
//! The window's part (the browser itself) is answered by the test. Needs Node and `dummyplug`.

mod common;

use std::{net::TcpListener, sync::Arc, time::Duration};

use common::Dummyplug;
use serde_json::{Value, json};
use vizier_app::{
    backend::{
        Backend, Stream,
        remote::{self, Remote},
        tls::Trust,
    },
    engine::{Engine, SettingsPatch},
    settings::{DesktopSettings, Updates, WebAccess},
};

struct Server {
    _ws: tempfile::TempDir,
    _cfg: tempfile::TempDir,
    engine: Engine,
    base: String,
}

/// An engine with web access, its owner, and an agent on `plug`.
async fn server(plug: &Dummyplug) -> Server {
    plug.ready().await;
    let (ws, cfg) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
    let engine = Engine::new(cfg.path().to_path_buf(), settings);
    engine.start().await;
    engine.setup_owner("olive", Some("owner-pass-1")).await.unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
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
    let mut up = false;
    for _ in 0..50 {
        up = reqwest::get(format!("{base}/api/v1/ping")).await.is_ok();
        if up {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(up, "web access did not start");
    let url = format!("http://127.0.0.1:{}/v1", plug.port);
    for (method, path, body) in [
        ("PUT", "/providers/dummyplug", json!({ "base_url": url })),
        ("POST", "/agents", json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" })),
    ] {
        let reply = engine.api(method, path, Some("application/json"), body.to_string().into_bytes()).await.unwrap();
        assert!(reply.status < 300, "{method} {path}: {reply:?}");
    }
    Server { _ws: ws, _cfg: cfg, engine, base }
}

async fn signed_in(server: &Server) -> Remote {
    let trust = || Trust::new(None).unwrap();
    let (token, _) = remote::sign_in(&server.base, &trust(), "olive", "owner-pass-1").await.expect("signs in");
    Remote::new(server.base.clone(), token, trust(), Arc::new(|| {})).unwrap()
}

/// One device's end of the conversation.
struct Device {
    stream: Arc<dyn Stream>,
    frames: flume::Receiver<Value>,
}

impl Device {
    async fn open(backend: &dyn Backend, topic: &str) -> Self {
        let (tx, frames) = flume::unbounded();
        let sink = Box::new(move |frame| drop(tx.send(frame)));
        let stream = backend.open_topic("plug", "vizier-webui", topic, sink).await.expect("topic opens");
        Self { stream, frames }
    }

    async fn host(&self, action: Value) {
        self.stream.send(json!({ "client_host": action })).await;
    }

    async fn turn_on(&self) {
        self.host(json!({ "on": {
            "host_id": "mac", "name": "MacBook", "lends": ["Web browser"], "client_categories": [],
            "client_tools": [{ "name": "read", "category": "browser", "description": "Read the page.", "input_schema": { "type": "object" } }],
        } }))
        .await;
    }

    /// A message with a script that calls the browser `times` times and answers what came of each.
    async fn look(&self, times: usize) {
        let code = format!(
            "out = []\nfor _ in range({times}):\n    try:\n        out.append(browser_read())\n    except Exception as e:\n        out.append(str(e))\nout"
        );
        self.say(json!({ "tool": "execute_python", "arguments": { "intent": "look", "code": code } }).to_string()).await;
    }

    async fn say(&self, chat: String) {
        let now = chrono::Utc::now();
        self.stream.send(json!({ "timestamp": now, "user": "olive", "content": { "chat": chat }, "metadata": {} })).await;
    }

    async fn next<T>(&self, what: &str, pick: impl Fn(&Value) -> Option<T>) -> T {
        let mut passed = vec![];
        let found = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let frame = self.frames.recv_async().await.expect("the conversation is open");
                if let Some(found) = pick(&frame) {
                    return found;
                }
                passed.push(frame.to_string());
            }
        })
        .await;
        found.unwrap_or_else(|_| panic!("no {what}, only {passed:#?}"))
    }

    async fn reply(&self) -> String {
        self.next("reply", |f| f["content"]["message"]["content"].as_str().map(str::to_string)).await
    }

    async fn state(&self, state: &str) {
        self.next(state, |f| (f["client_host"]["state"] == state).then_some(())).await;
    }

    async fn call(&self) -> String {
        self.next("call", |f| {
            let call = &f["client_tool_call"];
            (call["answer"] == true && call["lent"] == true).then(|| call["call_id"].as_str().unwrap().to_string())
        })
        .await
    }

    async fn answer(&self, call_id: &str, ok: &str) {
        self.stream.send(json!({ "client_tool_result": { "call_id": call_id, "ok": ok } })).await;
    }
}

/// The whole life of a hosted conversation, whichever way the window reaches the engine.
async fn a_phone_uses_the_window(window: &dyn Backend, phone: &dyn Backend, topic: &str) {
    let mac = Device::open(window, topic).await;
    let phone = Device::open(phone, topic).await;

    mac.turn_on().await;
    phone.state("connected").await;
    phone.look(1).await;
    mac.answer(&mac.call().await, "Fares from 41").await;
    let reply = phone.reply().await;
    assert!(reply.contains("Fares from 41"), "{reply}");
    // Only what was lent is there: the computer's own screen tools are not.
    phone.say("context".into()).await;
    let context = phone.reply().await;
    assert!(context.contains("Remote Mode") && !context.contains("computer_"), "{context}");

    // Stop on the phone ends the step here too.
    phone.look(1).await;
    let call = mac.call().await;
    let stop = json!({ "timestamp": chrono::Utc::now(), "user": "olive", "content": { "command": "abort" }, "metadata": {} });
    phone.stream.send(stop).await;
    let cancelled = mac.next("cancel", |f| f["client_tool_cancelled"]["call_id"].as_str().map(str::to_string)).await;
    assert_eq!(cancelled, call);
    // What is sent before the turn has ended is dropped with it.
    phone.next("the end of the turn", |f| (f["content"] == "abort").then_some(())).await;

    // Turned off in the middle: this call and the script's next one end within a second.
    phone.look(2).await;
    mac.call().await;
    let started = std::time::Instant::now();
    mac.host(json!({ "off": { "host_id": "mac" } })).await;
    let reply = phone.reply().await;
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    assert_eq!(reply.matches("\"browser_read: remote_off").count(), 2, "{reply}");

    // The connection is cut in the middle: the step is not tried a second time.
    mac.turn_on().await;
    phone.state("connected").await;
    phone.look(1).await;
    mac.call().await;
    mac.stream.close();
    let reply = phone.reply().await;
    assert!(reply.contains("host_lost"), "{reply}");

    let mac = Device::open(window, topic).await;
    mac.turn_on().await;
    phone.state("connected").await;
    phone.look(1).await;
    mac.answer(&mac.call().await, "Seat 12A").await;
    let reply = phone.reply().await;
    assert!(reply.contains("Seat 12A"), "{reply}");
    mac.host(json!({ "off": { "host_id": "mac" } })).await;
    phone.state("off").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_uses_the_window_on_this_computer_and_on_a_server() {
    let Some(plug) = Dummyplug::start() else { return };
    let server = server(&plug).await;
    let phone = signed_in(&server).await;
    a_phone_uses_the_window(&server.engine, &phone, "here").await;
    let account = signed_in(&server).await;
    a_phone_uses_the_window(&account, &phone, "there").await;
    server.engine.shutdown().await;
}
