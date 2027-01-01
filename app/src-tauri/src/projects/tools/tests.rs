use std::{sync::Arc, time::Duration};

use serde_json::{Value, json};

use crate::projects::{
    SETTINGS,
    git::tests::{commit, repo},
    host::{Answer, CallRequest, ProjectsHost},
    store::{Project, Store},
};

struct Rig {
    dir: tempfile::TempDir,
    _data: tempfile::TempDir,
    host: Arc<ProjectsHost>,
    store: Arc<Store>,
    project: Project,
}

impl Rig {
    fn new(preset: &str) -> Self {
        let (dir, data) = (repo(), tempfile::tempdir().unwrap());
        let host = Arc::new(ProjectsHost::new(data.path().into(), Box::new(|_| {})));
        let store = host.store("me").unwrap();
        let folder = std::fs::canonicalize(dir.path()).unwrap();
        let project = store.add("a", folder.to_str().unwrap(), "demo").unwrap();
        store.start_session(&project.id, "t", None).unwrap();
        let rig = Self { dir, _data: data, host, store, project };
        rig.write(SETTINGS, &json!({ "permissions": { "preset": preset } }).to_string());
        rig.store.accept(&rig.project.id, SETTINGS, &rig.text(SETTINGS)).unwrap();
        commit(rig.dir.path());
        rig
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn text(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(path)).unwrap()
    }

    fn request(&self, id: &str, tool: &str, args: Value) -> CallRequest {
        CallRequest { project_id: self.project.id.clone(), topic_id: "t".into(), call_id: id.into(), tool: tool.into(), args }
    }

    async fn call(&self, tool: &str, args: Value) -> Value {
        self.host.call("me", self.request("c", tool, args)).await
    }

    /// Makes a call that asks, and gives what it asked while it still waits.
    async fn asks(&self, id: &str, tool: &str, args: Value) -> (tokio::task::JoinHandle<Value>, crate::projects::store::Approval) {
        let (host, request) = (self.host.clone(), self.request(id, tool, args));
        let call = tokio::spawn(async move { host.call("me", request).await });
        for _ in 0..200 {
            if let Some(asked) = self.store.pending(&self.project.id, "t").unwrap().pop() {
                return (call, asked);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("nothing was asked: {:?}", call.await);
    }

    fn answer(&self, id: &str, answer: Answer) -> Value {
        self.host.answer(&self.store, &self.project, "t", id, answer).unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_changed_only_as_it_was_read() {
    let rig = Rig::new("free");
    let edit = |old: &str| json!({ "path": "notes.txt", "old_text": old, "new_text": "2" });
    assert_eq!(rig.call("edit_file", edit("two")).await["status"], "stale_read");
    let read = rig.call("read_file", json!({ "path": "notes.txt" })).await;
    assert_eq!((read["content"].as_str(), read["total_lines"].as_u64()), (Some("1\tone\n2\ttwo\n"), Some(2)));
    assert_eq!(rig.call("edit_file", edit("absent")).await["status"], "text_not_found");
    assert_eq!(rig.call("edit_file", edit("o")).await["status"], "text_repeated");
    assert_eq!(rig.call("edit_file", edit("two")).await["first_line"], 2);
    // Its own change needs no reading again; someone else's does.
    assert_eq!(rig.call("write_file", json!({ "path": "notes.txt", "content": "mine" })).await["created"], false);
    rig.write("notes.txt", "theirs");
    let refused = rig.call("write_file", json!({ "path": "notes.txt", "content": "again" })).await;
    assert!(refused["status"].is_string(), "{refused}");
    assert_eq!(rig.text("notes.txt"), "theirs");
    assert_eq!(rig.call("write_file", json!({ "path": "new/deep.txt", "content": "x" })).await["created"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn line_ends_stay_as_they_are() {
    let rig = Rig::new("free");
    rig.write("win.txt", "a\r\nb\r\nc\r\n");
    rig.call("read_file", json!({ "path": "win.txt" })).await;
    let done = rig.call("edit_file", json!({ "path": "win.txt", "old_text": "a\nb", "new_text": "x\ny" })).await;
    assert_eq!((done["replaced"].as_u64(), rig.text("win.txt").as_str()), (Some(1), "x\r\ny\r\nc\r\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_never_shows_credentials() {
    let rig = Rig::new("free");
    rig.write(".env", "one=secret");
    rig.write("sub/more.txt", "zero\none\nthree");
    let found = rig.call("grep", json!({ "pattern": "^one", "context": 1 })).await;
    let paths: Vec<_> = found["matches"].as_array().unwrap().iter().map(|m| m["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["notes.txt", "sub/more.txt"]);
    assert_eq!((&found["matches"][1]["before"][0], &found["matches"][1]["after"][0]), (&json!("zero"), &json!("three")));
    assert_eq!(rig.call("glob", json!({ "pattern": "**/more.*" })).await["paths"], json!(["sub/more.txt"]));
    assert_eq!(rig.call("grep", json!({ "pattern": "(" })).await["status"], "invalid");
}

#[tokio::test(flavor = "multi_thread")]
async fn yes_runs_it_once_and_no_does_not() {
    let rig = Rig::new("balanced");
    let line = json!({ "command": "echo hi >> out.txt" });
    let (call, asked) = rig.asks("c1", "run_command", line.clone()).await;
    assert_eq!(asked.target, "echo hi >> out.txt");
    assert_eq!(rig.answer(&asked.id, Answer::Once)["resume"], Value::Null);
    let done = call.await.unwrap();
    assert_eq!((done["exit_code"].as_i64(), rig.text("out.txt").as_str()), (Some(0), "hi\n"));

    // The yes was for one time.
    let (call, asked) = rig.asks("c2", "run_command", line.clone()).await;
    rig.answer(&asked.id, Answer::Deny);
    assert_eq!(call.await.unwrap()["status"], "denied");
    assert_eq!(rig.text("out.txt"), "hi\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn any_command_can_be_allowed_for_good_and_says_what_it_is_for() {
    let rig = Rig::new("balanced");
    rig.write("old/a.txt", "x");
    let (call, asked) = rig.asks("c1", "run_command", json!({ "command": "rm -rf old; echo \"$HOME\" > /dev/null", "intent": " Clear the\nold output " })).await;
    assert_eq!((asked.intent.as_deref(), asked.rule.as_deref()), (Some("Clear the old output"), Some("exact:rm -rf old; echo \"$HOME\" > /dev/null")));
    rig.answer(&asked.id, Answer::Always);
    assert_eq!(call.await.unwrap()["exit_code"], 0);
    // Said in other words, it is the same command, and asks no more.
    let again = rig.call("run_command", json!({ "command": "rm -rf old; echo \"$HOME\" > /dev/null", "intent": "Once more" })).await;
    assert_eq!(again["exit_code"], 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_late_yes_is_kept_for_the_same_call() {
    let rig = Rig::new("balanced");
    let line = json!({ "command": "echo hi >> out.txt" });
    let (call, asked) = rig.asks("c1", "run_command", line.clone()).await;
    rig.host.cancel("c1");
    let gone = call.await.unwrap();
    assert_eq!((gone["status"].as_str(), gone["approval_id"].as_str()), (Some("needs_approval"), Some(asked.id.as_str())));
    let resume = rig.answer(&asked.id, Answer::Once);
    assert_eq!(resume["resume"]["call_id"], "c1");
    assert_eq!(rig.call("run_command", line.clone()).await["exit_code"], 0);
    let (call, _) = rig.asks("c3", "run_command", line).await;
    rig.host.cancel("c3");
    call.await.unwrap();
    assert_eq!(rig.text("out.txt"), "hi\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_call_twice_is_one_question() {
    let rig = Rig::new("balanced");
    let line = json!({ "command": "echo hi >> out.txt" });
    let (first, asked) = rig.asks("c1", "run_command", line.clone()).await;
    let (second, again) = rig.asks("c2", "run_command", line).await;
    assert_eq!(asked.id, again.id);
    assert_eq!(first.await.unwrap()["status"], "needs_approval");
    rig.answer(&asked.id, Answer::Once);
    assert_eq!(second.await.unwrap()["exit_code"], 0);
    assert_eq!(rig.text("out.txt"), "hi\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn always_is_written_down_and_asks_no_more() {
    let rig = Rig::new("balanced");
    let (call, asked) = rig.asks("c1", "run_command", json!({ "command": "echo one" })).await;
    assert_eq!(asked.rule.as_deref().map(|r| r.starts_with("shell:echo")), Some(true));
    rig.answer(&asked.id, Answer::Always);
    assert_eq!(call.await.unwrap()["exit_code"], 0);
    assert!(rig.text(".vizier/settings.local.json").contains("shell:echo"));
    assert_eq!(rig.call("run_command", json!({ "command": "echo one" })).await["exit_code"], 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn outside_and_secrets_ask_even_when_free() {
    let rig = Rig::new("free");
    rig.write(".env", "TOKEN=hunter2hunter2");
    for (id, args) in [("c1", json!({ "path": ".env" })), ("c2", json!({ "path": "../elsewhere.txt" }))] {
        let (call, asked) = rig.asks(id, "read_file", args).await;
        assert_eq!(asked.rule, None);
        rig.answer(&asked.id, Answer::Deny);
        assert_eq!(call.await.unwrap()["status"], "denied");
    }
    // What a command prints is cleared of them.
    let done = rig.call("run_command", json!({ "command": "echo hunter2hunter2" })).await;
    assert_eq!(done["output"], "[secret]");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_ends_with_its_time_or_its_call() {
    let rig = Rig::new("free");
    let done = rig.call("run_command", json!({ "command": "sleep 30", "timeout_secs": 1 })).await;
    assert_eq!((done["state"].as_str(), &done["exit_code"]), (Some("interrupted"), &Value::Null));
    let (host, request) = (rig.host.clone(), rig.request("c9", "run_command", json!({ "command": "sleep 30" })));
    let call = tokio::spawn(async move { host.call("me", request).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(rig.host.is_busy(&std::fs::canonicalize(rig.dir.path()).unwrap()));
    rig.host.cancel("c9");
    let done = tokio::time::timeout(Duration::from_secs(5), call).await.unwrap().unwrap();
    assert_eq!(done["state"], "interrupted");
    let read = rig.call("read_run", json!({ "run_id": done["run_id"] })).await;
    assert_eq!(read["state"], "interrupted");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_requirement_is_proven_by_its_check() {
    let rig = Rig::new("free");
    rig.write("specs/demo.md", "# Demo\n\nStatus: Agreed\n\n- **R1**: One.\n  - Check: `grep -q one notes.txt`\n  - Files: `notes.txt`\n");
    let run = rig.call("run_command", json!({ "command": "grep -q one notes.txt" })).await;
    let attached = rig.call("attach_evidence", json!({ "spec": "specs/demo.md", "requirement": "R1", "run_id": run["run_id"] })).await;
    assert_eq!(attached["attached"], "R1", "{attached}");
    let other = rig.call("run_command", json!({ "command": "true" })).await;
    let refused = rig.call("attach_evidence", json!({ "spec": "specs/demo.md", "requirement": "R1", "run_id": other["run_id"] })).await;
    assert!(refused["status"].is_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_declared_fits_the_engine() {
    let rig = Rig::new("balanced");
    rig.write("AGENTS.md", &"Long. ".repeat(400));
    let declared = rig.host.declarations("me", &rig.project.id, "t").await.unwrap();
    let tools = declared["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 15);
    for tool in tools {
        assert!(tool["description"].as_str().unwrap().len() <= 2048 && tool["input_schema"].to_string().len() <= 16 * 1024);
        assert_eq!(tool["input_schema"]["type"], "object", "{tool}");
    }
    assert!(declared["category"]["description"].as_str().unwrap().len() <= 512);
    let notes = declared["notes"].as_array().unwrap();
    assert!(notes.len() <= 6 && notes.iter().all(|n| n.as_str().unwrap().len() <= 512), "{notes:?}");
    assert!(notes[1].as_str().unwrap().contains("read it with project_read_file"));

    rig.call("propose_spec", json!({ "why": "large" })).await;
    let declared = rig.host.declarations("me", &rig.project.id, "t").await.unwrap();
    assert_eq!(declared["tools"].as_array().unwrap().len(), 14);
}
