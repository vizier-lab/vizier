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
        review::{OnServer, Reviewer},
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
    reviewer: Arc<dyn Reviewer>,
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
                            let (host, reviewer) = (self.host.clone(), self.reviewer.clone());
                            running.spawn(async move {
                                let id = request.call_id.clone();
                                (id, host.call(ACCOUNT, &*reviewer, request).await)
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

/// An engine with a `dummyplug` agent, and the folders it lives in.
async fn plugged(plug: &Dummyplug) -> (Arc<Engine>, [tempfile::TempDir; 2]) {
    let (ws, cfg) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut settings = DesktopSettings::defaults(cfg.path());
    settings.workspace = ws.path().to_path_buf();
    let engine = Arc::new(Engine::new(cfg.path().to_path_buf(), settings));
    engine.start().await;
    engine.setup_owner("olive", Some("owner-pass-1")).await.unwrap();
    for (method, path, body) in [
        ("PUT", "/providers/dummyplug", json!({ "base_url": format!("http://127.0.0.1:{}/v1", plug.port) })),
        ("POST", "/agents", json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug" })),
    ] {
        sent(&engine, method, path, body).await;
    }
    (engine, [ws, cfg])
}

async fn sent(engine: &Engine, method: &str, path: &str, body: Value) {
    let reply = engine.api(method, path, Some("application/json"), body.to_string().into_bytes()).await.unwrap();
    assert!(reply.status < 300, "{method} {path}: {reply:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_works_on_a_project_through_the_window() {
    let Some(plug) = Dummyplug::start() else {
        return;
    };
    plug.ready().await;
    let (data, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _dirs) = plugged(&plug).await;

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
    let (stream, frames) = open(&*engine, &channel).await;
    let window = Window { host, reviewer: Arc::new(OnServer(engine.clone())), project, channel, stream, frames };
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
    let (phone, heard) = open(&*engine, &window.channel).await;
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

/// A reviewer's model, speaking the OpenAI chat protocol. It goes by the action alone: `good` is
/// allowed, `bad` is refused, and of anything else it says nothing that can be read.
async fn reviewing_model() -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (mut data, mut buffer) = (vec![], [0u8; 4096]);
                let body = loop {
                    match socket.read(&mut buffer).await {
                        Ok(n) if n > 0 => data.extend_from_slice(&buffer[..n]),
                        _ => return,
                    }
                    let text = String::from_utf8_lossy(&data);
                    let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                    let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                    if body.len() >= length {
                        break body.to_string();
                    }
                };
                let asked: Value = serde_json::from_str(&body).unwrap_or_default();
                let prompt = asked["messages"].as_array().and_then(|m| m.last()).map(|m| m["content"].to_string()).unwrap_or_default();
                let action = prompt.split("The action to judge").nth(1).unwrap_or_default();
                let bare = asked["tools"].as_array().is_none_or(Vec::is_empty);
                let verdict = if !bare { "tools were offered" } else if action.contains("good") { "allow" } else if action.contains("bad") { "refuse" } else { "hm" };
                // Words the person typed: the message carries the script.
                let answer = json!({ "reason": "So it is.", "verdict": verdict, "asked_in": "execute_python" }).to_string();
                let reply = json!({
                    "id": "x", "object": "chat.completion", "created": 0, "model": "rev",
                    "choices": [{ "index": 0, "message": { "role": "assistant", "content": answer }, "finish_reason": "stop" }],
                    "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 }
                })
                .to_string();
                let response = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn with_auto_a_second_model_answers_for_the_person() {
    let Some(plug) = Dummyplug::start() else {
        return;
    };
    plug.ready().await;
    let (data, folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (engine, _dirs) = plugged(&plug).await;
    let model = reviewing_model().await;
    sent(&engine, "PUT", "/providers/llama-cpp", json!({ "base_url": format!("http://127.0.0.1:{model}/v1") })).await;
    sent(&engine, "PUT", "/agents/plug", json!({ "agent_id": "plug", "name": "Plug", "provider": "dummyplug", "model": "dummyplug", "activities": { "review": { "provider": "llama-cpp", "model": "rev" } } })).await;

    let host = Arc::new(ProjectsHost::new(data.path().into(), Box::new(|_| {})));
    let project = host.store(ACCOUNT).unwrap().add("plug", std::fs::canonicalize(folder.path()).unwrap().to_str().unwrap(), "Notes").unwrap().id;
    let channel = format!("vizier-webui-project-{project}");
    let (stream, frames) = open(&*engine, &channel).await;
    let window = Window { host, reviewer: Arc::new(OnServer(engine.clone())), project, channel, stream, frames };
    window.ask("POST", "sessions", json!({ "topic_id": TOPIC })).await;
    window.ask("POST", &format!("settings/preset?session={TOPIC}"), json!({ "preset": "auto" })).await;
    let state = window.ask("GET", &format!("state?session={TOPIC}"), Value::Null).await;
    assert_eq!((state["preset"].as_str(), &state["settings"]), (Some("auto"), &Value::Null), "choosing it was accepting it");

    // Whoever is asked says no, so what runs was let through by the reviewer.
    let run = |file: &str| script(&format!("str(project_run_command(command='touch {file}'))"));
    let there = |file: &str| folder.path().join(file).exists();
    let (reply, results) = window.say(run("good.txt"), "deny").await;
    assert!(results[0]["exit_code"] == 0 && there("good.txt"), "{reply} {results:?}");
    let (_, results) = window.say(run("bad.txt"), "once").await;
    assert!(results[0]["message"].as_str().unwrap().contains("So it is.") && !there("bad.txt"), "{results:?}");
    // No verdict to read: the person is asked.
    let (_, results) = window.say(run("odd.txt"), "once").await;
    assert!(results[0]["exit_code"] == 0 && there("odd.txt"), "{results:?}");

    let reviews = window.ask("GET", &format!("reviews?session={TOPIC}"), Value::Null).await;
    let seen: Vec<_> = reviews.as_array().unwrap().iter().map(|r| (r["outcome"].as_str().unwrap(), r["asked_in"].as_str())).collect();
    assert_eq!(seen, [("allowed", Some("execute_python")), ("refused", None)]);
    // The person lets it through after all, once.
    let told = window.ask("POST", &format!("reviews/{}/allow?session={TOPIC}", reviews[1]["id"].as_str().unwrap()), Value::Null).await;
    assert!(told["resume"]["text"].as_str().unwrap().contains("touch bad.txt"));
    let (_, results) = window.say(run("bad.txt"), "deny").await;
    assert!(results[0]["exit_code"] == 0 && there("bad.txt"), "{results:?}");

    // A server that doesn't know the route, or the agent, lets nothing through.
    assert!(window.reviewer.review("nobody", json!({})).await.is_err());

    window.stream.close();
    engine.shutdown().await;
}
