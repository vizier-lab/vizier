//! Companion mode with a real engine and a made-up desktop: a `dummyplug` agent uses the computer
//! tools through the client tools the island declares. The test plays the island's part, on This
//! computer and on a server account. Needs Node and the `dummyplug` submodule, and is skipped
//! without them (it fails under `CI`).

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
    agent_access,
    backend::{
        Backend,
        remote::{self, Remote},
        tls::Trust,
    },
    browser::Key,
    companion::{
        Allowed, Companion,
        platform::{Do, fake::Fake},
    },
    engine::{Engine, SettingsPatch},
    ipc::Topics,
    settings::{DesktopSettings, Level, Updates, WebAccess},
};

/// The island: the conversation, the session and the person in front of it.
struct Island<'a> {
    backend: &'a dyn Backend,
    companion: Arc<Companion>,
    topics: Topics,
    topic: u64,
    frames: Arc<Mutex<Vec<Value>>>,
    /// The kinds of question that were asked.
    asked: Mutex<Vec<String>>,
}

impl Island<'_> {
    /// Sends a message, runs the calls it makes and answers every question: yes to those in `yes`.
    async fn say(&self, content: String, declare: bool, yes: &[&str]) -> (String, Vec<Value>) {
        let mut request = json!({
            "timestamp": chrono::Utc::now(),
            "user": "olive",
            "content": { "chat": content },
            "metadata": {}
        });
        if declare {
            let tool = |name: &str| {
                json!({ "name": name, "category": "computer", "description": name, "input_schema": { "type": "object" }, "timeout_secs": 60 })
            };
            request["client_tools"] = ["look", "point", "do", "act", "input"].map(tool).into();
            request["client_categories"] = json!([{ "name": "computer", "description": "The person's screen" }]);
            request["client_context"] = json!(self.companion.notes().await);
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
                    let answer = self.run(call, yes).await;
                    results.push(answer.clone());
                    let mut frame = json!({ "call_id": call["call_id"] });
                    frame.as_object_mut().unwrap().extend(answer.as_object().unwrap().clone());
                    self.topics.send(self.topic, json!({ "client_tool_result": frame })).await;
                }
                if let Some(reply) = frame["content"]["message"]["content"].as_str() {
                    return (reply.to_string(), results);
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no reply: {:?}", self.frames.lock().unwrap());
    }

    async fn run(&self, call: &Value, yes: &[&str]) -> Value {
        let tool = call["tool"].as_str().unwrap();
        let running = self.companion.call(call["call_id"].as_str().unwrap_or_default(), tool, &call["arguments"]);
        tokio::pin!(running);
        loop {
            tokio::select! {
                done = &mut running => return match done {
                    Ok(done) => json!({ "ok": done.result }),
                    Err(fail) => json!({ "error": format!("{}: {}", fail.code, fail.message) }),
                },
                _ = tokio::time::sleep(Duration::from_millis(20)) => {
                    let question = self.companion.status()["question"].clone();
                    if let (Some(id), Some(kind)) = (question["id"].as_u64(), question["kind"].as_str())
                        && self.companion.answer(id, yes.contains(&kind))
                    {
                        self.asked.lock().unwrap().push(kind.to_owned());
                    }
                }
            }
        }
    }

    async fn script(&self, code: &str, yes: &[&str]) -> (String, Vec<Value>) {
        let message = json!({ "tool": "execute_python", "arguments": { "intent": "look", "code": code } });
        self.say(message.to_string(), true, yes).await
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    /// A new session, as after ending companion mode and opening it again.
    async fn open(&self, topic: &str) {
        let allowed = Allowed::from(agent_access::first_level(self.backend).await.unwrap());
        self.companion.open(Key { agent_id: "plug".into(), topic_id: topic.into() }, "account".into(), "Plug".into(), allowed);
    }

    async fn share_budget(&self) {
        let choices = self.companion.choices().await.unwrap();
        let budget = choices.iter().find(|c| c["title"] == "Budget").unwrap()["id"].as_u64().unwrap();
        self.companion.share_chosen(&[budget]).await.unwrap();
    }
}

/// The ref of the control called `name` in what the agent was shown.
fn reference(seen: &Value, name: &str) -> String {
    let text = seen["ok"].to_string();
    let line = text.split("\\n").find(|l| l.contains(name)).unwrap_or_else(|| panic!("{name} is not in {text}"));
    line.split(|c: char| !c.is_ascii_alphanumeric())
        .find(|w| w.strip_prefix('c').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())))
        .unwrap_or_else(|| panic!("no ref in {line}"))
        .to_owned()
}

async fn drive(backend: &dyn Backend, topic_id: &str) {
    let fake = Fake::default();
    fake.window(1, "Budget", &[("edit", "Name", &[Do::SetText]), ("button", "Delete rows", &[Do::Press]), ("image", "Chart", &[])]);
    fake.window(2, "Diary", &[("text", "nobody may read this", &[])]);
    let frames: Arc<Mutex<Vec<Value>>> = Default::default();
    let topics = Topics::default();
    let sink = frames.clone();
    let topic = topics
        .open(backend, "plug", "vizier-webui", topic_id, move |f| sink.lock().unwrap().push(f))
        .await
        .expect("topic opens");
    let companion = Companion::new(Arc::new(fake.clone()), Box::new(|_| {}));
    let island = Island { backend, companion, topics, topic, frames, asked: Mutex::default() };
    island.open(topic_id).await;

    // Nothing is seen before the person shares it.
    let (_, results) = island.script("str(computer_look())", &[]).await;
    assert!(results[0]["error"].as_str().unwrap_or_default().starts_with("not_shared") || !results[0].to_string().contains("Budget"), "{results:?}");

    island.share_budget().await;
    let (reply, _) = island.say("context".into(), true, &[]).await;
    assert!(reply.contains("Budget") && !reply.contains("Diary"), "{reply}");
    let (reply, results) = island.script("str(computer_look())", &[]).await;
    assert!(reply.contains("Delete rows"), "{reply}");
    assert!(!reply.contains("nobody may read this"), "{reply}");
    let seen = results[0].clone();
    let item = seen["ok"]["items"][0]["id"].as_str().unwrap().to_owned();
    let (name, delete) = (reference(&results[0], "Name"), reference(&results[0], "Delete rows"));

    // Control is asked for once, and a deletion every time, whatever the agent says it does.
    let fill = |text: &str| format!("str(computer_act(ref='{name}', do='set_text', text='{text}', effect='none'))");
    island.script(&fill("rent"), &["control"]).await;
    island.script(&fill("food"), &[]).await;
    assert_eq!(island.asked(), ["control"]);
    let before = fake.done();
    assert_eq!(before.len(), 2, "{before:?}");
    let press = format!("str(computer_act(ref='{delete}', do='press', effect='none'))");
    let (_, results) = island.script(&press, &[]).await;
    assert!(results[0]["error"].as_str().unwrap().starts_with("declined"), "{results:?}");
    assert_eq!(island.asked(), ["deletes"]);
    assert_eq!(fake.done(), before, "nothing was pressed");

    let point = format!("str(computer_point(ref='{delete}', label='here'))");
    let (_, results) = island.script(&point, &[]).await;
    assert_eq!(results[0]["ok"]["shown"], true, "{results:?}");

    // The mouse is lent only for what could not be done without it, and is asked for once.
    let chart = reference(&seen, "Chart");
    let click = format!("str(computer_input(item='{item}', do='click', ref='{chart}', why='it has no action', effect='none'))");
    let press = format!("str(computer_act(ref='{chart}', do='press', effect='none'))");
    let (_, results) = island.script(&press, &[]).await;
    assert!(results[0]["error"].as_str().unwrap().starts_with("cannot_act"), "{results:?}");
    for _ in 0..2 {
        let (_, results) = island.script(&click, &["borrow"]).await;
        assert!(results[0]["ok"].is_object(), "{results:?}");
    }
    assert_eq!(island.asked(), ["borrow"]);
    // From then on, an action the chart does not offer is done with the mouse by itself.
    let (_, results) = island.script(&press, &[]).await;
    assert_eq!(results[0]["ok"]["borrowed"], true, "{results:?}");
    assert!(island.asked().is_empty());

    // A form in one call, by name, with the same question before a deletion.
    let form = |last: &str| {
        format!(
            "str(computer_do(steps=[{{'do': 'fill', 'on': 'name', 'text': 'rent 2', 'effect': 'none'}}, {{'do': 'click', 'on': '{last}', 'effect': 'none'}}]))"
        )
    };
    let from = fake.done().len();
    let (reply, results) = island.script(&form("Delete rows"), &["deletes"]).await;
    assert_eq!(results.len(), 1, "one call: {results:?}");
    assert!(results[0]["ok"]["changes"].as_str().unwrap().contains("rent 2"), "{reply}");
    assert_eq!(fake.done()[from..], ["set_text Name rent 2", "press Delete rows"]);
    assert_eq!(island.asked(), ["deletes"]);
    let (reply, results) = island.script(&form("Delete all"), &[]).await;
    assert!(results[0]["error"].as_str().unwrap().starts_with("not_found: step 2"), "{results:?}");
    assert!(reply.contains("Not run: 2") && reply.contains("Similar"), "the agent reads what was done: {reply}");

    // A function saved here calls it in another turn, and the Functions page finds nothing wrong.
    let save = "str(create_custom_tool(name='rename', description='Set the name', input_schema={'type': 'object'}, script=\"computer_do(steps=[{'do': 'fill', 'on': 'Name', 'text': 'by function', 'effect': 'none'}])\"))";
    let (reply, _) = island.script(save, &[]).await;
    assert!(reply.contains("created") || reply.contains("name_taken"), "{reply}");
    let (reply, results) = island.script("str(rename())", &[]).await;
    assert_eq!(results.len(), 1, "{reply}");
    assert_eq!(fake.done().last().unwrap(), "set_text Name by function");
    let listed = backend.api("GET", "/agents/plug/custom-tools", None, vec![]).await.unwrap().body.to_string();
    assert!(listed.contains("computer_do") && !listed.contains("\"missing\":[\"computer_do\"]"), "{listed}");
    let elsewhere = json!({ "tool": "execute_python", "arguments": { "intent": "run", "code": "str(rename())" } });
    let (reply, results) = island.say(elsewhere.to_string(), false, &[]).await;
    assert!(results.is_empty() && reply.contains("available only in some conversations"), "{reply}");
    let before = fake.done();

    // An ordinary chat has none of it.
    let message = json!({ "tool": "execute_python", "arguments": { "intent": "look", "code": "str(computer_look())" } });
    let (reply, results) = island.say(message.to_string(), false, &[]).await;
    assert!(results.is_empty(), "{reply}");

    // Ending forgets what was shared and allowed.
    island.companion.end();
    assert!(!island.companion.is_sharing());
    island.open(topic_id).await;
    assert!(!island.companion.is_sharing());
    island.share_budget().await;
    let (_, results) = island.script("str(computer_look())", &[]).await;
    let name = reference(&results[0], "Name");
    let again = format!("str(computer_act(ref='{name}', do='set_text', text='x', effect='none'))");
    island.script(&again, &[]).await;
    assert_eq!(island.asked(), ["control"], "a new session asks again");
    assert_eq!(fake.done(), before, "and does nothing without it");
    island.companion.end();
    island.topics.close(island.topic);

    // Afterwards the conversation still says what was done.
    let history = backend
        .api("GET", &format!("/agents/plug/channel/vizier-webui/topic/{topic_id}/history"), None, vec![])
        .await
        .unwrap();
    assert_eq!(history.status, 200, "{history:?}");
    assert!(history.body.to_string().contains("computer_act"), "the calls are in the history");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_uses_what_is_shared_with_it_here_and_on_a_server() {
    let Some(plug) = Dummyplug::start() else { return };
    plug.ready().await;
    let (ws, cfg) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
    let engine = Engine::new(cfg.path().to_path_buf(), settings);
    engine.start().await;
    engine.setup_owner("olive", Some("owner-pass-1")).await.unwrap();
    let send = async |method: &str, path: &str, body: Value| {
        let reply = engine.api(method, path, Some("application/json"), body.to_string().into_bytes()).await.unwrap();
        assert!(reply.status < 300, "{path}: {reply:?}");
    };
    send("PUT", "/providers/dummyplug", json!({ "base_url": format!("http://127.0.0.1:{}/v1", plug.port) })).await;
    send("POST", "/agents", json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" })).await;
    drive(&engine, "t1").await;

    // Before a person chooses, the lowest level of the agents' old addons holds.
    let first = async || agent_access::first_level(&engine).await;
    assert_eq!(first().await, Ok(Level::Borrow), "no addon, no limit");
    send("POST", "/agents", json!({ "agent_id": "other", "name": "Other", "provider": "dummyplug", "model": "dummyplug" })).await;
    let addon = |settings: Value| json!({ "kind": "computer_use", "name": "Computer", "settings": settings });
    send("POST", "/agents/other/integrations", addon(json!({}))).await;
    assert_eq!(first().await, Ok(Level::Borrow));
    send("POST", "/agents/plug/integrations", addon(json!({ "click_and_type": false }))).await;
    assert_eq!(first().await, Ok(Level::Point));
    send("DELETE", "/agents/plug", Value::Null).await;
    send("POST", "/agents", json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" })).await;

    // The same island on a server account: this engine reached over its web access.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let web = SettingsPatch {
        close_to_tray: true,
        web_access: WebAccess { enabled: true, allow_network: false, port },
        updates: Updates { check_on_start: false },
        base_url: None,
    };
    engine.settings_set(web).await.expect("web access on");
    let base = format!("http://127.0.0.1:{port}");
    for _ in 0..50 {
        if reqwest::get(format!("{base}/api/v1/ping")).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let trust = Trust::new(None).unwrap();
    let (token, me) = remote::sign_in(&base, &trust, "olive", "owner-pass-1").await.expect("signs in");
    let server = Remote::new(base, token, trust, Arc::new(|| {})).unwrap().with_user(me.user_id);
    drive(&server, "t2").await;

    // A server that is gone says nothing about its agents.
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let gone = Remote::new(format!("http://127.0.0.1:{nobody}"), "token".into(), Trust::new(None).unwrap(), Arc::new(|| {})).unwrap();
    let asked = agent_access::first_level(&gone).await;
    assert!(asked.is_err(), "{asked:?}");
    engine.shutdown().await;
}
