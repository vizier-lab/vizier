//! An app on this computer, driven by a `dummyplug` agent through the client tools the window
//! declares: the test plays the window's part, running each call on the desktop and answering it.
//! Needs Node and the `dummyplug` submodule, and is skipped without them (it fails under `CI`).

mod common;

use std::{
    collections::HashSet,
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use common::Dummyplug;
use serde_json::{Value, json};
use vizier_app::{
    apps::{
        commands::{self, CallRequest},
        host::AppsHost,
    },
    backend::{
        Backend,
        remote::{self, Remote},
        tls::Trust,
    },
    engine::{Engine, SettingsPatch},
    ipc::Topics,
    settings::{DesktopSettings, Updates, WebAccess},
};

struct Window<'a> {
    backend: &'a dyn Backend,
    host: Arc<AppsHost>,
    app: String,
    topics: Topics,
    topic: u64,
    frames: Arc<Mutex<Vec<Value>>>,
}

impl Window<'_> {
    /// Send one message and answer the calls it makes until the agent replies. With `declare`
    /// false the request is an ordinary conversation's: no app tools, no app notes.
    async fn say(&self, content: String, declare: bool) -> (String, Vec<Value>) {
        let mut request = json!({
            "timestamp": chrono::Utc::now(),
            "user": "olive",
            "content": { "chat": content },
            "metadata": {}
        });
        if declare {
            let offered = commands::declarations(&self.host, self.backend, &self.app).await.unwrap();
            request["client_tools"] = offered["tools"].clone();
            request["client_categories"] = json!([offered["category"]]);
            request["client_context"] = offered["notes"].clone();
        }
        let start = self.frames.lock().unwrap().len();
        self.topics.send(self.topic, request).await;

        let mut answered = HashSet::new();
        let mut results = vec![];
        for _ in 0..600 {
            let new: Vec<Value> = self.frames.lock().unwrap()[start..].to_vec();
            for frame in &new {
                if let Some(call) = frame.get("client_tool_call")
                    && answered.insert(call["call_id"].to_string())
                {
                    let request = CallRequest {
                        app_id: self.app.clone(),
                        agent_id: "plug".into(),
                        topic_id: "t1".into(),
                        tool: call["tool"].as_str().unwrap().into(),
                        args: call["arguments"].clone(),
                    };
                    let (done, _) = commands::call(&self.host, self.backend, request).await.unwrap();
                    results.push(done["result"].clone());
                    let answer = json!({ "client_tool_result": { "call_id": call["call_id"], "ok": done["result"] } });
                    self.topics.send(self.topic, answer).await;
                }
                if let Some(reply) = frame["content"]["message"]["content"].as_str() {
                    return (reply.to_string(), results);
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no reply: {:?}", self.frames.lock().unwrap());
    }

    async fn script(&self, code: &str, declare: bool) -> (String, Vec<Value>) {
        let message = json!({ "tool": "execute_python", "arguments": { "intent": "app", "code": code } });
        self.say(message.to_string(), declare).await
    }
}

/// Build an app, use its data, and check what the agent is told and refused.
async fn drive(backend: &dyn Backend, data: &std::path::Path) {
    let host = Arc::new(AppsHost::new(data.to_path_buf()));
    let store = host.store(&backend.browser_profile_key()).unwrap();
    let app = store.create("Habits", None, Some("plug")).unwrap().id;

    let frames: Arc<Mutex<Vec<Value>>> = Default::default();
    let topics = Topics::default();
    let sink = frames.clone();
    let topic = topics
        .open(backend, "plug", "vizier-webui", "t1", move |f| sink.lock().unwrap().push(f))
        .await
        .expect("topic opens");
    let mut window = Window {
        backend,
        host: host.clone(),
        app: app.clone(),
        topics,
        topic,
        frames,
    };

    let build = "app_write(path='index.html', content='<p>habits</p>')\n\
                 app_migrate(sql='CREATE TABLE habit (name TEXT)')\n\
                 str(app_save())";
    let (reply, results) = window.script(build, true).await;
    assert_eq!(results.last().unwrap()["status"], "saved", "{reply}");
    assert_eq!(store.get(&app).unwrap().unwrap().current_version, 1);

    let use_data = "app_query(sql='INSERT INTO habit VALUES (?)', params=['run'], mode='write')\n\
                    str(app_query(sql='SELECT name FROM habit'))";
    let (reply, results) = window.script(use_data, true).await;
    assert_eq!(results.last().unwrap()["rows"], json!([["run"]]), "{reply}");

    let (reply, _) = window.say("context".into(), true).await;
    for told in ["Habits", "running version 1", "habit (1 rows)"] {
        assert!(reply.contains(told), "{told}: {reply}");
    }

    let (reply, results) = window.script("str(app_read())", false).await;
    assert!(results.is_empty(), "{reply}");
    assert!(reply.contains("app_read"), "{reply}");

    window.script("app_write(path='index.html', content='<p>new</p>')", true).await;
    store.update(&app, |app| app.locked = true).unwrap();
    // The turn declared the tools before the lock, as a turn already running would have.
    let request = CallRequest {
        app_id: app.clone(),
        agent_id: "plug".into(),
        topic_id: "t1".into(),
        tool: "save".into(),
        args: json!({}),
    };
    let (done, _) = commands::call(&window.host, backend, request).await.unwrap();
    assert_eq!(done["result"]["status"], "locked");
    assert_eq!(store.get(&app).unwrap().unwrap().current_version, 1);

    // A draft nobody named: the driver names it, until the person does.
    let unnamed = store.create("", None, Some("plug")).unwrap().id;
    window.app = unnamed.clone();
    let (reply, _) = window.say("context".into(), true).await;
    assert!(reply.contains("no name yet"), "{reply}");
    let (reply, results) = window.script("str(app_details(name='Recipes', icon='book'))", true).await;
    assert_eq!(results.last().unwrap()["status"], "applied", "{reply}");
    assert_eq!(store.get(&unnamed).unwrap().unwrap().name, "Recipes");
    store
        .update(&unnamed, |app| {
            app.name = "Mine".into();
            app.name_by_person = true;
        })
        .unwrap();
    let (reply, results) = window.script("str(app_details(name='Theirs'))", true).await;
    assert_eq!(results.last().unwrap()["kept"], json!(["name"]), "{reply}");
    assert_eq!(store.get(&unnamed).unwrap().unwrap().name, "Mine");

    window.topics.close(window.topic);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_builds_and_uses_an_app_through_the_window() {
    let Some(plug) = Dummyplug::start() else {
        return;
    };
    plug.ready().await;
    let ws = tempfile::tempdir().unwrap();
    let cfg = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
    let engine = Engine::new(cfg.path().to_path_buf(), settings);
    engine.start().await;
    engine.setup_owner("olive", Some("owner-pass-1")).await.unwrap();

    let json_body = |v: Value| v.to_string().into_bytes();
    let saved = engine
        .api(
            "PUT",
            "/providers/dummyplug",
            Some("application/json"),
            json_body(json!({ "base_url": format!("http://127.0.0.1:{}/v1", plug.port) })),
        )
        .await
        .unwrap();
    assert!(saved.status < 300, "{saved:?}");
    let created = engine
        .api(
            "POST",
            "/agents",
            Some("application/json"),
            json_body(json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" })),
        )
        .await
        .unwrap();
    assert!(created.status < 300, "{created:?}");

    drive(&engine, data.path()).await;

    // The same window on a server account: this engine reached over its web access.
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
    for _ in 0..50 {
        if reqwest::get(format!("{base}/api/v1/ping")).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let trust = Trust::new(None).unwrap();
    let (token, me) = remote::sign_in(&base, &trust, "olive", "owner-pass-1").await.expect("signs in");
    // Nothing of apps is served to the network.
    let apps = reqwest::Client::new().get(format!("{base}/api/v1/apps")).bearer_auth(&token).send().await.unwrap();
    assert!(!apps.status().is_success() || apps.text().await.unwrap().starts_with('<'));
    let server = Remote::new(base, token, trust, Arc::new(|| {})).unwrap().with_user(me.user_id);
    drive(&server, data.path()).await;

    engine.shutdown().await;
}
