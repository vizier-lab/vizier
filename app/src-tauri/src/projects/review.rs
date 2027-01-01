//! The `auto` preset's reviewer: what would ask the person is first put to a model, by the server
//! that runs the agent. This side says what would happen; what the person asked for, the server
//! reads from the conversation itself. Nothing goes ahead because a review failed.

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    git::Git,
    path::{Place, shown},
    policy::action::{Action, Kind},
    store::{By, Project, Store},
};
use crate::backend::Backend;

/// A little over what the server gives its model.
const ANSWER_WITHIN: Duration = Duration::from_secs(25);
/// Turned back this often in a row, or in all since the person last wrote, and they are asked.
const IN_A_ROW: u32 = 3;
const IN_ALL: u32 = 10;
/// Reviews since the person last wrote.
const MAX_REVIEWS: u32 = 60;
const MAX_FILE_BYTES: u64 = 64 * 1024;
const EARLIER: usize = 20;

/// Who is asked in the person's place.
#[async_trait]
pub trait Reviewer: Send + Sync {
    /// The answer, or what went wrong in a sentence for the person.
    async fn review(&self, agent_id: &str, body: Value) -> Result<Answer, String>;
}

/// The reviewer of the account the project's agent is on.
pub struct OnServer(pub Arc<dyn Backend>);

#[async_trait]
impl Reviewer for OnServer {
    async fn review(&self, agent_id: &str, body: Value) -> Result<Answer, String> {
        let path = format!("/agents/{}/action-review", urlencoding(agent_id));
        let sent = self.0.api("POST", &path, Some("application/json"), body.to_string().into_bytes());
        let reply = tokio::time::timeout(ANSWER_WITHIN, sent).await.map_err(|_| "The reviewer took too long.")?.map_err(|_| "The reviewer could not be reached.")?;
        match reply.status {
            200 => serde_json::from_value(reply.body["data"].clone()).map_err(|_| "The reviewer gave no clear answer.".into()),
            404 | 405 => Err("This server can’t review actions yet.".into()),
            _ => Err("The reviewer could not be reached.".into()),
        }
    }
}

fn urlencoding(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Allow,
    Refuse,
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Answer {
    pub verdict: Verdict,
    pub reason: String,
    #[serde(default)]
    pub asked_in: Option<String>,
    /// A model judged it.
    #[serde(default)]
    pub reviewed: bool,
    /// The person's latest message at the time.
    #[serde(default)]
    pub message: Option<String>,
}

/// How one reviewed action ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Allowed,
    Refused,
    /// Refused, and the person allowed it once after all.
    Overruled,
}

/// What was decided in the person's place, for them to look up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reviewed {
    pub id: String,
    pub call_id: String,
    pub kind: Kind,
    pub target: String,
    pub outcome: Outcome,
    pub reason: String,
    /// The person's words it rested on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked_in: Option<String>,
    /// The command that ran on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

/// How the reviews of each conversation went since the person last wrote in it.
#[derive(Default)]
pub struct Tally(HashMap<String, Count>);

#[derive(Default)]
struct Count {
    message: Option<String>,
    in_a_row: u32,
    refused: u32,
    reviews: u32,
}

impl Count {
    fn is_over(&self) -> bool {
        self.in_a_row >= IN_A_ROW || self.refused >= IN_ALL || self.reviews >= MAX_REVIEWS
    }
}

impl Tally {
    /// The message the reviewer stopped at, for the server to compare with the latest. `Err` where
    /// it stopped and there is none to compare.
    fn paused_at(&self, conversation: &str) -> Result<Option<String>, ()> {
        match self.0.get(conversation).filter(|c| c.is_over()) {
            Some(count) => count.message.clone().map(Some).ok_or(()),
            None => Ok(None),
        }
    }

    fn note(&mut self, conversation: &str, answer: &Answer) {
        let count = self.0.entry(conversation.into()).or_default();
        if count.message != answer.message {
            *count = Count { message: answer.message.clone(), ..Count::default() };
        }
        if !answer.reviewed {
            return;
        }
        count.reviews += 1;
        match answer.verdict {
            Verdict::Allow => count.in_a_row = 0,
            Verdict::Refuse => {
                count.in_a_row += 1;
                count.refused += 1;
            }
            Verdict::Ask => {}
        }
    }
}

/// A project file that the line starts, as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Started {
    path: String,
    content: String,
}

const RUN_FILES: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish", "node", "deno", "bun", "tsx", "ts-node", "python", "ruby", "perl", "php", "npx"];
const PACKAGE_MANAGERS: &[&str] = &["npm", "pnpm", "yarn", "bun"];

/// What a command would run that is written in the project itself: the agent may have written it a
/// moment ago, so the reviewer reads it too.
pub fn started(actions: &[Action], place: &Place) -> Vec<Started> {
    let mut out: Vec<Started> = vec![];
    let mut add = |path: String, content: String| {
        if !out.iter().any(|s| s.path == path) {
            out.push(Started { path, content });
        }
    };
    let file = |name: &str| -> Option<(String, String)> {
        let found = place.find(name);
        let size = std::fs::metadata(&found.path).ok().filter(|m| m.is_file() && found.guard.is_none())?.len();
        if size > MAX_FILE_BYTES {
            return Some((found.rel, "(too long to show)".into()));
        }
        Some((found.rel, String::from_utf8_lossy(&std::fs::read(&found.path).ok()?).into_owned()))
    };
    for action in actions {
        let [first, rest @ ..] = action.words.as_slice() else { continue };
        let program = first.rsplit('/').next().unwrap_or_default();
        let bare = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        if first.contains('/') && let Some((path, content)) = file(first) {
            add(path, content);
        }
        if RUN_FILES.contains(&bare) {
            for (path, content) in rest.iter().filter(|a| !a.starts_with('-')).filter_map(|a| file(a)) {
                add(path, content);
            }
        }
        if PACKAGE_MANAGERS.contains(&program)
            && let Some((path, text)) = file("package.json")
            && let Ok(package) = serde_json::from_str::<Value>(&text)
            && let Some(scripts) = package["scripts"].as_object()
        {
            // `npm run x` and `npm x` alike, with what runs around it.
            for name in rest.iter().filter(|a| *a != "run" && !a.starts_with('-')) {
                let around = [format!("pre{name}"), name.clone(), format!("post{name}")];
                let lines: Vec<String> = around.iter().filter_map(|n| Some(format!("{n}: {}", scripts.get(n)?.as_str()?))).collect();
                if !lines.is_empty() {
                    add(format!("{path}, script {name}"), lines.join("\n"));
                }
            }
        }
        let recipes: &[&str] = match program {
            "make" | "gmake" => &["Makefile", "makefile", "GNUmakefile"],
            "just" => &["justfile", "Justfile", ".justfile"],
            _ => &[],
        };
        if let Some((path, content)) = recipes.iter().find_map(|name| file(name)) {
            add(path, content);
        }
    }
    out
}

/// An address without the name or the token in it: `https://me:secret@host/a` is `host/a`.
fn without_sign_in(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let (host, path) = rest.split_once('/').map_or((rest, None), |(host, path)| (host, Some(path)));
    let host = host.rsplit('@').next().unwrap_or_default();
    path.map_or_else(|| host.to_string(), |path| format!("{host}/{path}"))
}

fn facts(place: &Place) -> Vec<String> {
    let mut out = vec![format!("The project's folder: {}", shown(&place.cwd))];
    let git = Git::new(&place.cwd);
    let Some(status) = git.status() else {
        out.push("It is not in git, so nothing that is deleted or overwritten can be brought back.".into());
        return out;
    };
    out.push(format!("Branch: {}", status.branch.as_deref().unwrap_or("none, a commit is checked out")));
    if status.files.is_empty() {
        out.push("Everything is committed.".into());
    } else {
        let names: Vec<&str> = status.files.iter().take(8).map(|f| f.path.as_str()).collect();
        let more = if status.files.len() > names.len() { ", …" } else { "" };
        out.push(format!("Changed and not committed: {} files ({}{more})", status.files.len(), names.join(", ")));
    }
    for line in git.run(&["remote", "-v"]).unwrap_or_default().lines().filter(|l| l.ends_with("(push)")).take(3) {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(url)) = (parts.next(), parts.next()) {
            out.push(format!("Remote {name}: {}", without_sign_in(url)));
        }
    }
    out
}

/// Everything the server is told about one action.
pub struct Case<'a> {
    pub store: &'a Store,
    pub project: &'a Project,
    pub topic: &'a str,
    pub place: &'a Place,
    pub kind: Kind,
    pub target: &'a str,
    pub reason: &'a str,
    pub needs_request: bool,
    pub started: &'a [Started],
}

fn what(kind: Kind) -> &'static str {
    match kind {
        Kind::Read | Kind::Secret => "Read a file",
        Kind::Edit | Kind::Settings => "Change a file",
        Kind::Commit => "Commit",
        Kind::Outside => "Reach outside the project",
        Kind::Destructive => "Delete or discard something",
        Kind::External => "Reach another computer",
        Kind::Shell | Kind::Test => "Run a command",
    }
}

impl Case<'_> {
    /// Reads the store and asks git, so not on the async runtime.
    pub fn body(&self) -> Result<Value> {
        let runs = self.store.runs(&self.project.id, self.topic)?;
        let earlier: Vec<Value> = runs[runs.len().saturating_sub(EARLIER)..]
            .iter()
            .filter(|run| run.by == By::Agent)
            .map(|run| json!({ "content": run.command, "outcome": run.exit_code.map_or_else(|| run.state.clone(), |code| format!("ran, exit {code}")) }))
            .collect();
        Ok(json!({
            "channel_id": format!("vizier-webui-project-{}", self.project.id),
            "topic_id": self.topic,
            "action": { "what": what(self.kind), "content": self.target, "stopped_because": self.reason, "needs_request": self.needs_request },
            "facts": facts(self.place),
            "earlier": earlier,
            "files": self.started,
        }))
    }
}

/// Asks the reviewer. Whatever goes wrong comes back as `ask`, with what went wrong.
pub async fn ask(reviewer: &dyn Reviewer, tally: &std::sync::Mutex<Tally>, agent_id: &str, conversation: &str, body: Value) -> Answer {
    let ask = |reason: String| Answer { verdict: Verdict::Ask, reason, asked_in: None, reviewed: false, message: None };
    let held = || tally.lock().unwrap_or_else(|e| e.into_inner());
    let paused_at = held().paused_at(conversation);
    let Ok(paused_at) = paused_at else {
        return ask("The reviewer turned back several actions in a row, so you are asked.".into());
    };
    let mut body = body;
    if let Some(message) = paused_at {
        body["paused_at"] = message.into();
    }
    match reviewer.review(agent_id, body).await {
        Ok(answer) => {
            held().note(conversation, &answer);
            answer
        }
        Err(why) => ask(why),
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use crate::projects::policy::command;

    fn answer(verdict: Verdict, message: &str) -> Answer {
        Answer { verdict, reason: String::new(), asked_in: None, reviewed: true, message: Some(message.into()) }
    }

    #[test]
    fn it_stops_until_the_person_writes_again() {
        let mut tally = Tally::default();
        for verdict in [Verdict::Refuse, Verdict::Refuse, Verdict::Allow, Verdict::Refuse, Verdict::Refuse] {
            tally.note("c", &answer(verdict, "m1"));
            assert_eq!(tally.paused_at("c"), Ok(None));
        }
        tally.note("c", &answer(Verdict::Refuse, "m1"));
        assert_eq!(tally.paused_at("c"), Ok(Some("m1".into())));
        assert_eq!(tally.paused_at("other"), Ok(None));
        // The server says nobody wrote since, without having judged anything.
        tally.note("c", &Answer { reviewed: false, ..answer(Verdict::Ask, "m1") });
        assert_eq!(tally.paused_at("c"), Ok(Some("m1".into())));
        tally.note("c", &answer(Verdict::Refuse, "m2"));
        assert_eq!(tally.paused_at("c"), Ok(None));
    }

    #[test]
    fn what_a_command_starts() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [("build.mjs", "build()"), ("x.sh", "ls"), (".env", "A=1"), ("Makefile", "all:"), ("package.json", r#"{"scripts":{"prebuild":"a","build":"b","test":"c"}}"#)] {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let place = Place::new(dir.path(), dir.path()).unwrap();
        let named = |line: &str| started(&command::read(line, &place), &place).into_iter().map(|s| format!("{}={}", s.path, s.content)).collect::<Vec<_>>();
        assert_eq!(named("node build.mjs --watch && ./x.sh"), ["build.mjs=build()", "x.sh=ls"]);
        assert_eq!(named("npm run build"), ["package.json, script build=prebuild: a\nbuild: b"]);
        assert_eq!(named("make all"), ["Makefile=all:"]);
        assert_eq!(named("bash .env"), [""; 0]);
        assert_eq!(named("cat build.mjs"), [""; 0]);
    }

    #[test]
    fn an_address_keeps_no_sign_in() {
        for (url, says) in [("https://me:tok@github.com/a/b.git", "github.com/a/b.git"), ("git@github.com:a/b.git", "github.com:a/b.git"), ("ssh://git@host/x", "host/x")] {
            assert_eq!(without_sign_in(url), says);
        }
    }
}
