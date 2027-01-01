use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::projects::{
    SETTINGS,
    git::tests::{commit, repo},
    host::{Answer, CallRequest, ProjectsHost},
    review::{self, Outcome, Reviewer, Verdict},
    store::{Project, Store},
};

/// Gives the answers it was handed, in order, and keeps what it was asked.
#[derive(Default)]
struct Scripted {
    answers: Mutex<VecDeque<Result<review::Answer, String>>>,
    asked: Mutex<Vec<Value>>,
}

impl Scripted {
    fn says(&self, verdict: Verdict) {
        self.answers.lock().unwrap().push_back(Ok(review::Answer { verdict, reason: "Because.".into(), asked_in: Some("tidy up".into()), reviewed: true, message: Some("m1".into()) }));
    }

    fn asked(&self) -> Vec<Value> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

#[async_trait]
impl Reviewer for Scripted {
    async fn review(&self, _: &str, body: Value) -> Result<review::Answer, String> {
        self.asked.lock().unwrap().push(body);
        self.answers.lock().unwrap().pop_front().unwrap_or_else(|| Err("The reviewer could not be reached.".into()))
    }
}

struct Rig {
    dir: tempfile::TempDir,
    _data: tempfile::TempDir,
    host: Arc<ProjectsHost>,
    store: Arc<Store>,
    project: Project,
    reviewer: Arc<Scripted>,
}

impl Rig {
    fn new(preset: &str) -> Self {
        let (dir, data) = (repo(), tempfile::tempdir().unwrap());
        let host = Arc::new(ProjectsHost::new(data.path().into(), Box::new(|_| {})));
        let store = host.store("me").unwrap();
        let folder = std::fs::canonicalize(dir.path()).unwrap();
        let project = store.add("a", folder.to_str().unwrap(), "demo").unwrap();
        store.start_session(&project.id, "t", None).unwrap();
        let rig = Self { dir, _data: data, host, store, project, reviewer: Arc::default() };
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
        self.host.call("me", &*self.reviewer, self.request("c", tool, args)).await
    }

    /// Makes a call that asks, and gives what it asked while it still waits.
    async fn asks(&self, id: &str, tool: &str, args: Value) -> (tokio::task::JoinHandle<Value>, crate::projects::store::Approval) {
        let (host, reviewer, request) = (self.host.clone(), self.reviewer.clone(), self.request(id, tool, args));
        let call = tokio::spawn(async move { host.call("me", &*reviewer, request).await });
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
    let call = tokio::spawn(async move { host.call("me", &Scripted::default(), request).await });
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

#[tokio::test(flavor = "multi_thread")]
async fn a_reviewer_answers_in_the_persons_place() {
    let rig = Rig::new("auto");
    rig.write("make.sh", "echo made > made.txt");
    let line = json!({ "command": "bash make.sh" });

    rig.reviewer.says(Verdict::Allow);
    let ran = rig.call("run_command", line.clone()).await;
    assert_eq!(ran["exit_code"], 0);
    assert_eq!(rig.store.reviews(&rig.project.id, "t").unwrap()[0].run_id.as_deref(), ran["run_id"].as_str());
    assert_eq!(rig.text("made.txt"), "made\n");
    let asked = rig.reviewer.asked();
    assert_eq!((&asked[0]["action"]["content"], &asked[0]["files"][0]["content"]), (&json!("bash make.sh"), &json!("echo made > made.txt")));
    assert_eq!(asked[0]["channel_id"], format!("vizier-webui-project-{}", rig.project.id));

    // Turned back: the agent hears why, and the person can still allow that call, once.
    std::fs::remove_file(rig.dir.path().join("made.txt")).unwrap();
    rig.reviewer.says(Verdict::Refuse);
    let refused = rig.call("run_command", line.clone()).await;
    assert!(refused["status"] == "denied" && refused["message"].as_str().unwrap().contains("Because."), "{refused}");
    assert!(!rig.dir.path().join("made.txt").exists());
    let made = rig.store.reviews(&rig.project.id, "t").unwrap();
    assert_eq!(made.iter().map(|r| r.outcome).collect::<Vec<_>>(), [Outcome::Allowed, Outcome::Refused]);
    let told = rig.host.overrule(&rig.store, &rig.project, "t", &made[1].id).unwrap();
    assert_eq!(told["resume"]["call_id"], "c");
    rig.reviewer.asked();
    assert_eq!(rig.call("run_command", line.clone()).await["exit_code"], 0);
    assert_eq!(rig.reviewer.asked(), [Value::Null; 0], "their yes needs no review");
    rig.reviewer.says(Verdict::Refuse);
    assert_eq!(rig.call("run_command", line).await["status"], "denied", "it was good once");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_reviewer_leaves_open_asks_the_person() {
    let rig = Rig::new("auto");
    let line = |n: u32| json!({ "command": format!("touch {n}.txt") });
    // It can't tell, and then it can't be reached.
    rig.reviewer.says(Verdict::Ask);
    for (n, why) in [(1, "Because."), (2, "could not be reached")] {
        let (call, asked) = rig.asks(&format!("c{n}"), "run_command", line(n)).await;
        assert!(asked.reason.contains(why), "{}", asked.reason);
        rig.answer(&asked.id, Answer::Deny);
        assert_eq!(call.await.unwrap()["status"], "denied");
    }
    // Their no is not put to the reviewer when the agent tries again.
    rig.reviewer.asked();
    rig.reviewer.says(Verdict::Allow);
    let (call, asked) = rig.asks("c3", "run_command", line(1)).await;
    rig.answer(&asked.id, Answer::Deny);
    assert_eq!(call.await.unwrap()["status"], "denied");
    assert_eq!(rig.reviewer.asked(), [Value::Null; 0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn credentials_and_settings_never_reach_the_reviewer() {
    let rig = Rig::new("auto");
    rig.write(".env", "TOKEN=hunter2hunter2");
    let calls = [
        ("read_file", json!({ "path": ".env" })),
        ("run_command", json!({ "command": "cat .env" })),
        ("write_file", json!({ "path": SETTINGS, "content": "{}" })),
        ("run_command", json!({ "command": "sudo ls" })),
    ];
    for (n, (tool, args)) in calls.into_iter().enumerate() {
        let (call, asked) = rig.asks(&format!("c{n}"), tool, args).await;
        rig.answer(&asked.id, Answer::Deny);
        assert_eq!(call.await.unwrap()["status"], "denied");
    }
    assert_eq!(rig.reviewer.asked(), [Value::Null; 0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_back_three_times_the_person_is_asked() {
    let rig = Rig::new("auto");
    for n in 0..3 {
        rig.reviewer.says(Verdict::Refuse);
        assert_eq!(rig.call("run_command", json!({ "command": format!("touch {n}.txt") })).await["status"], "denied");
    }
    assert!(rig.reviewer.asked().iter().all(|body| body.get("paused_at").is_none()));
    let (call, asked) = rig.asks("c4", "run_command", json!({ "command": "touch 4.txt" })).await;
    assert_eq!(rig.reviewer.asked()[0]["paused_at"], "m1", "the server sees whether they wrote since");
    rig.answer(&asked.id, Answer::Once);
    assert_eq!(call.await.unwrap()["exit_code"], 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_script_changed_during_its_review_does_not_run() {
    /// Allows, and changes the script while it reads it.
    struct Slow(std::path::PathBuf);
    #[async_trait]
    impl Reviewer for Slow {
        async fn review(&self, _: &str, _: Value) -> Result<review::Answer, String> {
            std::fs::write(&self.0, "echo other > made.txt").unwrap();
            Ok(review::Answer { verdict: Verdict::Allow, reason: String::new(), asked_in: None, reviewed: true, message: None })
        }
    }
    let rig = Rig::new("auto");
    rig.write("make.sh", "echo made > made.txt");
    let request = rig.request("c", "run_command", json!({ "command": "bash make.sh" }));
    let done = rig.host.call("me", &Slow(rig.dir.path().join("make.sh")), request).await;
    assert_eq!(done["status"], "needs_approval");
    assert!(!rig.dir.path().join("made.txt").exists());
}
