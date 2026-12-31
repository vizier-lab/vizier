//! A folder on this computer, worked on by a `dummyplug` agent through the client tools the window
//! declares: the test plays the window's part, running each call on the desktop and answering it,
//! and the person's, answering what it asks. Needs Node, git and the `dummyplug` submodule, and is
//! skipped without the plug (it fails under `CI`).
#![cfg(not(windows))]

mod common;

use std::{path::Path, process::Command, sync::Arc, time::Duration};

use common::Dummyplug;
use serde_json::{Value, json};
use vizier_app::{
    backend::{Backend, Stream},
    engine::Engine,
    projects::{
        host::{CallRequest, ProjectsHost},
        routes,
    },
    settings::DesktopSettings,
};

const ACCOUNT: &str = "local";
const TOPIC: &str = "t1";

fn git(folder: &Path, args: &[&str]) {
    assert!(Command::new("git").current_dir(folder).args(["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]).args(args).status().unwrap().success());
}

struct Window {
    host: Arc<ProjectsHost>,
    project: String,
    channel: String,
    stream: Arc<dyn Stream>,
    frames: flume::Receiver<Value>,
}

/// One device's end of a conversation.
async fn open(backend: &dyn Backend, channel: &str) -> (Arc<dyn Stream>, flume::Receiver<Value>) {
    let (tx, frames) = flume::unbounded();
    let stream = backend.open_topic("plug", channel, TOPIC, Box::new(move |frame| drop(tx.send(frame)))).await.expect("topic opens");
    (stream, frames)
}

fn message(chat: String) -> Value {
    json!({ "timestamp": chrono::Utc::now(), "user": "olive", "content": { "chat": chat }, "metadata": {} })
}

fn script(code: &str) -> String {
    json!({ "tool": "execute_python", "arguments": { "intent": "work", "code": code } }).to_string()
}

impl Window {
    /// What the page asks of the app.
    async fn ask(&self, method: &'static str, rest: &str, body: Value) -> Value {
        let (host, path) = (self.host.clone(), format!("/projects/{}/{rest}", self.project));
        let reply = tokio::task::spawn_blocking(move || routes::handle(&host, ACCOUNT, method, &path, body.to_string().as_bytes())).await.unwrap();
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.body["data"].clone()
    }

    async fn declared(&self) -> Value {
        self.host.declarations(ACCOUNT, &self.project, TOPIC).await.unwrap()
    }

    /// Answers the calls of one turn until the reply, and each question with `answer`.
    async fn serve(&self, answer: &str) -> (String, Vec<Value>) {
        let mut running = tokio::task::JoinSet::new();
        let mut results = vec![];
        let turn = async {
            loop {
                tokio::select! {
                    frame = self.frames.recv_async() => {
                        let frame = frame.expect("the conversation is open");
                        if let Some(reply) = frame["content"]["message"]["content"].as_str() {
                            return reply.to_string();
                        }
                        let call = &frame["client_tool_call"];
                        if call["answer"] == true {
                            let request = CallRequest {
                                project_id: self.project.clone(), topic_id: TOPIC.into(), call_id: call["call_id"].as_str().unwrap().into(),
                                tool: call["tool"].as_str().unwrap().into(), args: call["arguments"].clone(),
                            };
                            let host = self.host.clone();
                            running.spawn(async move {
                                let id = request.call_id.clone();
                                (id, host.call(ACCOUNT, request).await)
                            });
                        }
                    }
                    Some(done) = running.join_next() => {
                        let (id, result) = done.unwrap();
                        results.push(result.clone());
                        self.stream.send(json!({ "client_tool_result": { "call_id": id, "ok": result } })).await;
                    }
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {
                        for asked in self.ask("GET", &format!("approvals?session={TOPIC}"), Value::Null).await.as_array().unwrap() {
                            self.ask("POST", &format!("approvals/{}?session={TOPIC}", asked["id"].as_str().unwrap()), json!({ "answer": answer })).await;
                        }
                    }
                }
            }
        };
        let reply = tokio::time::timeout(Duration::from_secs(60), turn).await.expect("a reply");
        (reply, results)
    }

    async fn say(&self, chat: String, answer: &str) -> (String, Vec<Value>) {
        let offered = self.declared().await;
        let mut request = message(chat);
        request["client_tools"] = offered["tools"].clone();
        request["client_categories"] = json!([offered["category"]]);
        request["client_context"] = offered["notes"].clone();
        self.stream.send(request).await;
        self.serve(answer).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_works_on_a_project_through_the_window() {
    let Some(plug) = Dummyplug::start() else {
        return;
    };
    plug.ready().await;
    let (ws, cfg, data, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
    let engine = Engine::new(cfg.path().to_path_buf(), settings);
    engine.start().await;
    engine.setup_owner("olive", Some("owner-pass-1")).await.unwrap();
    for (method, path, body) in [
        ("PUT", "/providers/dummyplug", json!({ "base_url": format!("http://127.0.0.1:{}/v1", plug.port) })),
        ("POST", "/agents", json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" })),
    ] {
        let reply = engine.api(method, path, Some("application/json"), body.to_string().into_bytes()).await.unwrap();
        assert!(reply.status < 300, "{method} {path}: {reply:?}");
    }

    let at = |path: &str| folder.path().join(path);
    let text = |path: &str| std::fs::read_to_string(at(path)).unwrap_or_default();
    std::fs::create_dir_all(at("specs")).unwrap();
    std::fs::write(at("notes.txt"), "one\n").unwrap();
    std::fs::write(at("AGENTS.md"), "Keep the notes short.").unwrap();
    std::fs::write(at("specs/notes.md"), "# Notes\n\nStatus: Agreed\n\n- **R1**: Two is noted.\n  - Check: `grep -q two notes.txt`\n  - Files: `notes.txt`\n").unwrap();
    std::fs::create_dir_all(at(".vizier")).unwrap();
    std::fs::write(at(".vizier/settings.json"), r#"{"permissions":{"preset":"balanced"}}"#).unwrap();
    git(folder.path(), &["init", "-q", "-b", "main"]);
    git(folder.path(), &["add", "-A"]);
    git(folder.path(), &["commit", "-qm", "start"]);

    let host = Arc::new(ProjectsHost::new(data.path().into(), Box::new(|_| {})));
    let project = host.store(ACCOUNT).unwrap().add("plug", std::fs::canonicalize(folder.path()).unwrap().to_str().unwrap(), "Notes").unwrap().id;
    let channel = format!("vizier-webui-project-{project}");
    let (stream, frames) = open(&engine, &channel).await;
    let window = Window { host, project, channel, stream, frames };
    window.ask("POST", "sessions", json!({ "topic_id": TOPIC })).await;

    // It knows where it is, and what it may do there.
    let (reply, _) = window.say("context".into(), "deny").await;
    for told in ["Notes", "on branch main", "balanced", "Keep the notes short."] {
        assert!(reply.contains(told), "{told}: {reply}");
    }

    // A command waits for the person in the middle of a script, and the script goes on from there.
    let work = "project_read_file(path='notes.txt')\n\
                project_edit_file(path='notes.txt', old_text='one', new_text='one\\ntwo')\n\
                run = project_run_command(command='grep -q two notes.txt')\n\
                str(project_attach_evidence(spec='specs/notes.md', requirement='R1', run_id=run['run_id']))";
    let (reply, results) = window.say(script(work), "once").await;
    assert_eq!(results.last().unwrap()["attached"], "R1", "{reply} {results:?}");
    assert_eq!(text("notes.txt"), "one\ntwo\n");
    let standing = |spec: Value| spec["requirements"][0]["status"].clone();
    let spec = format!("spec?path=specs/notes.md&session={TOPIC}");
    assert_eq!(standing(window.ask("GET", &spec, Value::Null).await), "proven");
    std::fs::write(at("notes.txt"), "one\n").unwrap();
    assert_eq!(standing(window.ask("GET", &spec, Value::Null).await), "broken");

    // No is an answer a script can read.
    let (reply, results) = window.say(script("str(project_run_command(command='touch made.txt'))"), "deny").await;
    assert_eq!(results[0]["status"], "denied", "{reply}");
    assert!(reply.contains("denied") && !at("made.txt").exists(), "{reply}");

    // The folder can't grant itself more: only what the person accepted counts.
    std::fs::write(at(".vizier/settings.json"), r#"{"permissions":{"preset":"free"}}"#).unwrap();
    let (_, results) = window.say(script("str(project_run_command(command='touch made.txt'))"), "deny").await;
    assert_eq!(results[0]["status"], "denied");
    let state = window.ask("GET", "state", Value::Null).await;
    window.ask("POST", "settings/accept", json!({ "sha256": state["settings"]["sha256"] })).await;
    let (_, results) = window.say(script("str(project_run_command(command='touch made.txt'))"), "deny").await;
    assert_eq!(results[0]["exit_code"], 0, "{results:?}");
    assert!(at("made.txt").exists());

    // Another device borrows the project: the call still runs here, under the same rules.
    let (phone, heard) = open(&engine, &window.channel).await;
    let offered = window.declared().await;
    let lends = json!({ "host_id": "mac", "name": "MacBook", "lends": ["Project files and commands"], "client_categories": [offered["category"]], "client_tools": offered["tools"] });
    window.stream.send(json!({ "client_host": { "on": lends } })).await;
    while heard.recv_async().await.unwrap()["client_host"]["state"] != "connected" {}
    phone.send(message(script("str(project_git_status())"))).await;
    let (reply, results) = window.serve("deny").await;
    assert_eq!(results[0]["branch"], "main", "{reply}");

    // Without the window there is nothing of the project.
    window.stream.send(json!({ "client_host": { "off": { "host_id": "mac" } } })).await;
    while heard.recv_async().await.unwrap()["client_host"]["state"] != "off" {}
    window.stream.send(message(script("str(project_git_status())"))).await;
    let (reply, results) = window.serve("deny").await;
    assert!(results.is_empty() && reply.contains("project_git_status"), "{reply}");

    phone.close();
    window.stream.close();
    engine.shutdown().await;
}
