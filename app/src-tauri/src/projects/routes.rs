//! The `/projects` requests of the window, answered from this computer whatever account is
//! active. Replies keep the API's envelope, so the WebUI reads them like any other.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Refused, SETTINGS_LOCAL, changes,
    git::{Git, status, worktree},
    host::{Answer, Event, ProjectsHost},
    instructions,
    path::{Guard, Place, shown},
    policy::approvals,
    refuse, runs, sha256, skills,
    specs::{
        self,
        evidence::{self, Standing},
        decisions, mockups,
    },
    store::{By, Project, Session, Store},
    tools::write_file,
    walk,
};
use crate::ipc::ApiReply;

/// A file larger than this is described and not shown.
const MAX_SHOWN_BYTES: u64 = 2 * 1024 * 1024;

/// What a conversation's spec is said to be, when its requirements differ.
const WORST_FIRST: [Standing; 6] = [Standing::Broken, Standing::Waiting, Standing::Building, Standing::Draft, Standing::Agreed, Standing::Proven];

/// Whether `path` (with its query) is the projects' to answer.
pub fn is_projects_path(path: &str) -> bool {
    let path = path.split('?').next().unwrap_or_default();
    path == "/projects" || path.starts_with("/projects/")
}

/// The status a refusal has on the wire.
fn status_of(refused: &Refused) -> u16 {
    match refused.status {
        "not_found" | "folder_missing" => 404,
        "changed_on_disk" | "not_settled" | "busy" | "local_changes" | "answered" => 409,
        _ => 400,
    }
}

fn input<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| refuse("invalid", format!("The request can’t be read: {e}")))
}

#[derive(Deserialize)]
struct Open {
    agent_id: String,
    folder: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

#[derive(Deserialize)]
struct Start {
    topic_id: String,
    #[serde(default)]
    branch: Option<String>,
}

#[derive(Deserialize)]
struct Save {
    text: String,
    /// The hash of what was read; empty for a file that was not there.
    expected_sha256: String,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
    #[serde(default)]
    create: bool,
    #[serde(default)]
    worktree: bool,
}

#[derive(Deserialize)]
struct Chosen {
    preset: String,
}

#[derive(Deserialize)]
struct Accept {
    sha256: String,
}

#[derive(Deserialize)]
struct Answered {
    answer: Answer,
}

#[derive(Deserialize)]
struct Command {
    command: String,
}

#[derive(Deserialize)]
struct Confirm {
    path: String,
    requirement: String,
}

#[derive(Deserialize)]
struct Agree {
    path: String,
}

#[derive(Deserialize)]
struct Named {
    path: String,
}

#[derive(Deserialize)]
struct Mockup {
    path: String,
    target: String,
    sha256: String,
    /// What to change in it. Without one it is approved.
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct Decided {
    path: String,
    decision: String,
    sha256: String,
    /// What to change in it. Without one it is approved.
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct Watch {
    #[serde(default)]
    open: Vec<String>,
}

/// An HTML file to hand to the system. Nothing else is: what opens a script may be what runs it.
fn html(place: &Place, path: &str) -> Result<PathBuf> {
    let found = place.existing(path)?;
    let page = found.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
    if found.guard.is_some() || !page || !found.path.is_file() {
        return Err(refuse("invalid", format!("{path} can’t be opened in a browser.")));
    }
    Ok(found.path)
}

struct Query(Vec<(String, String)>);

impl Query {
    fn of(path: &str) -> Self {
        let query = path.split_once('?').map_or("", |(_, q)| q);
        Self(url::form_urlencoded::parse(query.as_bytes()).into_owned().collect())
    }

    fn get(&self, key: &str) -> &str {
        self.0.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v)
    }
}

/// Answers one request of the window. Blocks, on a thread of the runtime.
pub fn handle(host: &Arc<ProjectsHost>, account: &str, method: &str, path: &str, body: &[u8]) -> ApiReply {
    let envelope = |status: u16, message: Option<String>, data: Value| json!({ "status": status, "message": message, "data": data });
    let answered = host.store(account).and_then(|store| Routes { host, account, store: &store, query: Query::of(path) }.route(method, path, body));
    match answered {
        Ok(data) => ApiReply { status: 200, body: envelope(200, None, data) },
        Err(e) => match e.downcast_ref::<Refused>() {
            Some(refused) => {
                let status = status_of(refused);
                let mut body = envelope(status, Some(refused.message.clone()), Value::Null);
                body["code"] = json!(refused.status);
                ApiReply { status, body }
            }
            None => {
                tracing::error!("a projects request failed: {e:#}");
                ApiReply { status: 500, body: envelope(500, Some(e.to_string()), Value::Null) }
            }
        },
    }
}

struct Routes<'a> {
    host: &'a Arc<ProjectsHost>,
    account: &'a str,
    store: &'a Arc<Store>,
    query: Query,
}

impl Routes<'_> {
    fn route(&self, method: &str, path: &str, body: &[u8]) -> Result<Value> {
        let bare = path.split('?').next().unwrap_or_default();
        let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).skip(1).collect();
        let method = method.to_ascii_uppercase();
        let [id, rest @ ..] = parts.as_slice() else {
            return match method.as_str() {
                "GET" => {
                    let agent = self.query.get("agent");
                    let projects = self.store.list(Some(agent).filter(|a| !a.is_empty()))?;
                    Ok(projects.iter().map(drawn).collect())
                }
                "POST" => self.open(input(body)?),
                _ => Err(no_route()),
            };
        };
        let project = self.store.get(id)?;
        let topic = self.query.get("session");
        let place = || self.host.place(self.store, &project, topic);
        match (method.as_str(), rest) {
            ("PATCH", []) => {
                let Rename { name } = input(body)?;
                let name = name.trim();
                if name.is_empty() || name.chars().count() > 100 {
                    return Err(refuse("invalid", "A name has 1 to 100 characters."));
                }
                self.store.rename(id, name)?;
                Ok(drawn(&self.store.get(id)?))
            }
            ("DELETE", []) => self.store.close(id).map(|()| Value::Null),
            ("GET", ["sessions"]) => self.sessions(&project),
            ("POST", ["sessions"]) => self.start(&project, input(body)?),
            ("DELETE", ["sessions", topic]) => {
                self.store.end_session(id, topic)?;
                self.host.ledger.forget(&format!("{id}/{topic}"));
                Ok(Value::Null)
            }
            ("GET", ["state"]) => self.state(&project, &place()?),
            ("GET", ["tree"]) => tree(&place()?, self.query.get("path")),
            ("GET", ["file"]) => file(&place()?, self.query.get("path")),
            ("PUT", ["file"]) => self.save(&project, &place()?, self.query.get("path"), input(body)?),
            ("GET", ["diff"]) => {
                let place = place()?;
                let found = place.inside(self.query.get("path"))?;
                Ok(json!(Git::new(&place.cwd).file_diff(&found.rel, 3)?))
            }
            ("GET", ["suggest"]) => Ok(json!(self.host.suggest.find(&place()?.cwd, self.query.get("q")))),
            ("GET", ["branches"]) => self.branches(&project, &place()?),
            ("POST", ["branches"]) => self.branch(&project, topic, &place()?, input(body)?),
            ("POST", ["settings", "accept"]) => {
                let Accept { sha256 } = input(body)?;
                approvals::accept(self.store, id, &place()?, &sha256)?;
                self.host.tell(Event::changed(id, vec![]));
                Ok(Value::Null)
            }
            ("POST", ["settings", "preset"]) => {
                let Chosen { preset } = input(body)?;
                approvals::choose(self.store, id, &place()?, &preset)?;
                self.host.tell(Event::changed(id, vec![SETTINGS_LOCAL.into()]));
                Ok(Value::Null)
            }
            ("GET", ["reviews"]) => Ok(json!(self.store.reviews(id, topic)?)),
            ("POST", ["reviews", review, "allow"]) => self.host.overrule(self.store, &project, topic, review),
            ("GET", ["approvals"]) => Ok(json!(self.store.pending(id, topic)?)),
            ("POST", ["approvals", approval]) => {
                let Answered { answer } = input(body)?;
                self.host.answer(self.store, &project, topic, approval, answer)
            }
            ("GET", ["runs"]) => {
                let mut runs = self.store.runs(id, topic)?;
                self.host.running.fill(&mut runs);
                Ok(json!(runs))
            }
            ("POST", ["runs"]) => {
                let Command { command } = input(body)?;
                self.run(&project, topic, &place()?, command)
            }
            ("POST", ["runs", run, "stop"]) => {
                // Only this project's: the id alone would reach any.
                if self.store.run(id, run)?.is_some() {
                    self.host.running.stop(run);
                }
                Ok(Value::Null)
            }
            ("GET", ["specs"]) => Ok(json!(specs::list(&place()?.cwd))),
            ("GET", ["spec"]) => {
                let place = place()?;
                let spec = specs::read(&place, self.query.get("path"))?;
                self.store.works_on(id, topic, &spec.path)?;
                evidence::drawn(self.store, id, &place, &spec)
            }
            ("POST", ["spec", "confirm"]) => {
                let Confirm { path, requirement } = input(body)?;
                evidence::confirm(self.store, id, &place()?, &path, &requirement)?;
                self.host.tell(Event::changed(id, vec![path]));
                Ok(Value::Null)
            }
            ("POST", ["spec", "agree"]) => {
                let Agree { path } = input(body)?;
                {
                    let _writing = self.host.writing.lock().unwrap_or_else(|e| e.into_inner());
                    evidence::agree(self.store, id, &place()?, &path)?;
                }
                self.host.tell(Event::changed(id, vec![path]));
                Ok(Value::Null)
            }
            ("POST", ["spec", "mockup"]) => {
                let Mockup { path, target, sha256, note } = input(body)?;
                let note = note.as_deref().map(str::trim).filter(|n| !n.is_empty());
                mockups::answer(self.store, id, &place()?, &path, &target, &sha256, note)?;
                self.host.tell(Event::changed(id, vec![path]));
                Ok(Value::Null)
            }
            ("POST", ["spec", "decision"]) => {
                let Decided { path, decision, sha256, note } = input(body)?;
                let note = note.as_deref().map(str::trim).filter(|n| !n.is_empty());
                decisions::answer(self.store, id, &place()?, &path, &decision, &sha256, note)?;
                self.host.tell(Event::changed(id, vec![path]));
                Ok(Value::Null)
            }
            ("POST", ["frame"]) => Ok(json!({ "ticket": self.host.frames.open(self.account, id, topic) })),
            ("POST", ["reveal"]) => {
                let Named { path } = input(body)?;
                tauri_plugin_opener::reveal_item_in_dir(place()?.existing(&path)?.path)?;
                Ok(Value::Null)
            }
            ("POST", ["open-outside"]) => {
                let Named { path } = input(body)?;
                tauri_plugin_opener::open_path(html(&place()?, &path)?, None::<&str>)?;
                Ok(Value::Null)
            }
            ("GET", ["page-address"]) => Ok(json!({ "url": self.host.page_address(self.account, &project, topic, &place()?, self.query.get("path"))? })),
            ("GET", ["skills"]) => Ok(json!(skills::list(&place()?.cwd))),
            ("POST", ["watch"]) => {
                let Watch { open } = input(body)?;
                changes::watch(self.host, self.account, id, topic, open);
                Ok(Value::Null)
            }
            _ => Err(no_route()),
        }
    }

    fn open(&self, open: Open) -> Result<Value> {
        let folder = std::fs::canonicalize(whole(&open.folder)?).ok().filter(|f| f.is_dir()).ok_or_else(|| refuse("not_found", "There is no such folder."))?;
        // Everything the person has would be inside the project, and nothing outside it.
        if folder.parent().is_none() || home().and_then(|h| std::fs::canonicalize(h).ok()).is_some_and(|h| h.starts_with(&folder)) {
            return Err(refuse("invalid", "Choose a folder for one project, not your whole home folder."));
        }
        let text = folder.to_str().ok_or_else(|| refuse("invalid", "The folder’s name can’t be used."))?;
        let name = open.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
        let name = name.or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        Ok(drawn(&self.store.add(&open.agent_id, text, &name.chars().take(100).collect::<String>())?))
    }

    fn sessions(&self, project: &Project) -> Result<Value> {
        let mut out = vec![];
        for session in self.store.sessions(&project.id)? {
            let place = self.host.place(self.store, project, &session.topic);
            let mut one = json!({
                "topic_id": session.topic, "title": "", "worktree": session.worktree.is_some(),
                "branch": place.as_ref().ok().and_then(|p| Git::new(&p.cwd).current()).or_else(|| session.worktree.as_ref().map(|w| w.branch.clone())),
            });
            let mut waits = false;
            if let (Ok(place), Some(path)) = (&place, &session.spec)
                && let Ok(spec) = specs::read(place, path)
            {
                waits = evidence::plan_waits(self.store, &project.id, place, &spec)?;
                let stands = evidence::standing(self.store, &project.id, place, &spec)?;
                if !stands.is_empty() {
                    let done = stands.iter().filter(|s| s.whole.status == Standing::Proven).count();
                    one["status"] = json!(WORST_FIRST.iter().find(|w| stands.iter().any(|s| s.whole.status == **w)));
                    one["proven"] = json!({ "done": done, "total": stands.len() });
                }
            }
            // Something asked and not answered needs the person whatever the spec says.
            if waits || !self.store.pending(&project.id, &session.topic)?.is_empty() {
                one["status"] = json!(Standing::Waiting);
            }
            out.push(one);
        }
        Ok(out.into())
    }

    /// The worktree of this project that has `branch` checked out now.
    fn worktree_on(&self, project: &Project, branch: &str) -> Result<Option<String>> {
        Ok(self.store.worktrees(&project.id)?.into_iter().find(|w| Git::new(&w.path).current().as_deref() == Some(branch)).map(|w| w.id))
    }

    /// Gives a conversation its place to work, the first time.
    fn start(&self, project: &Project, start: Start) -> Result<Value> {
        let Start { topic_id, branch } = start;
        if topic_id.is_empty() {
            return Err(refuse("invalid", "A conversation has an id."));
        }
        if self.store.session(&project.id, &topic_id)?.is_some() {
            return Ok(Value::Null);
        }
        let root = Path::new(&project.folder);
        let worktree = match branch {
            Some(branch) if Git::new(root).current().as_ref() != Some(&branch) => Some(match self.worktree_on(project, &branch)? {
                Some(id) => id,
                None => self.add_worktree(project, &branch, false)?,
            }),
            _ => None,
        };
        self.store.start_session(&project.id, &topic_id, worktree.as_deref())?;
        Ok(Value::Null)
    }

    fn add_worktree(&self, project: &Project, branch: &str, create: bool) -> Result<String> {
        let made = worktree::add(Path::new(&project.folder), branch, create)?;
        Ok(self.store.add_worktree(&project.id, &made.name, branch, &made.path)?.id)
    }

    fn state(&self, project: &Project, place: &Place) -> Result<Value> {
        let git = Git::new(&place.cwd);
        let status = git.status();
        let settings = approvals::in_force(self.store, &project.id, place)?;
        Ok(json!({
            "branch": status.as_ref().and_then(|s| s.branch.clone()),
            "worktree": place.cwd != place.root,
            "changed": status.map(|s| git.changed(&s)).unwrap_or_default(),
            "preset": settings.preset,
            "presets": settings.presets,
            "settings": settings.change,
            "instructions": instructions::read(&place.cwd).map(|i| i.file).into_iter().collect::<Vec<_>>(),
        }))
    }

    fn save(&self, project: &Project, place: &Place, path: &str, save: Save) -> Result<Value> {
        let found = place.inside(path)?;
        if found.guard == Some(Guard::Git) || found.rel.is_empty() || found.path.is_dir() {
            return Err(refuse("invalid", format!("{path} can’t be changed here.")));
        }
        {
            let _writing = self.host.writing.lock().unwrap_or_else(|e| e.into_inner());
            let now = std::fs::read(&found.path).map_or_else(|_| String::new(), |bytes| sha256(&bytes));
            if now != save.expected_sha256 {
                return Err(refuse("changed_on_disk", "The file changed since you opened it."));
            }
            write_file(&found.path, save.text.as_bytes())?;
        }
        // Written by the person, so there is nothing left to ask them about it.
        if found.guard == Some(Guard::Settings) {
            let file = if found.rel == super::SETTINGS { super::SETTINGS } else { super::SETTINGS_LOCAL };
            self.store.accept(&project.id, file, &save.text)?;
        }
        self.host.tell(Event::changed(&project.id, vec![found.rel.clone()]));
        file(place, path)
    }

    fn branches(&self, project: &Project, place: &Place) -> Result<Value> {
        let git = Git::new(&place.cwd);
        if git.prefix().is_none() {
            return Ok(json!([]));
        }
        let here = git.current();
        let apart: Vec<String> = self.store.worktrees(&project.id)?.iter().filter_map(|w| Git::new(&w.path).current()).collect();
        let mut names = git.branches()?;
        // Before the first commit a branch is nowhere but here.
        if let Some(here) = here.as_ref().filter(|h| !names.contains(h)) {
            names.insert(0, here.clone());
        }
        Ok(names.iter().map(|name| json!({ "name": name, "current": here.as_ref() == Some(name), "worktree": apart.contains(name) })).collect())
    }

    /// Moves a conversation to a branch: to where it is checked out already, to a folder of its
    /// own, or by switching the folder it works in.
    fn branch(&self, project: &Project, topic: &str, place: &Place, branch: Branch) -> Result<Value> {
        let Branch { name, create, worktree } = branch;
        let session: Session = self.store.session(&project.id, topic)?.ok_or_else(|| refuse("not_found", "This conversation has not started yet."))?;
        if self.host.is_busy(&place.cwd) {
            return Err(refuse("busy", "The agent is working in this folder. Wait until it is done, or stop it."));
        }
        let move_to = |id: Option<&str>| {
            self.store.work_in(&project.id, topic, id)?;
            self.host.ledger.forget(&format!("{}/{topic}", project.id));
            anyhow::Ok(())
        };
        if worktree {
            let id = match self.worktree_on(project, &name)? {
                Some(id) if !create => id,
                _ => self.add_worktree(project, &name, create)?,
            };
            move_to(Some(&id))?;
        } else if !create && let Some(id) = self.worktree_on(project, &name)? {
            move_to(Some(&id))?;
        } else if !create && session.worktree.is_some() && Git::new(&place.root).current().as_ref() == Some(&name) {
            move_to(None)?;
        } else {
            Git::new(&place.cwd).switch(&name, create)?;
        }
        self.host.tell(Event::changed(&project.id, vec![]));
        Ok(Value::Null)
    }

    /// The person's own command: they are not asked about it.
    fn run(&self, project: &Project, topic: &str, place: &Place, command: String) -> Result<Value> {
        if command.trim().is_empty() {
            return Err(refuse("invalid", "There is no command."));
        }
        let order = runs::Order { project_id: project.id.clone(), topic: topic.into(), by: By::Person, command, limit: None };
        let (run, _) = runs::start(self.host, self.store, place, order)?;
        Ok(json!(run))
    }
}

fn no_route() -> anyhow::Error {
    refuse("not_found", "There is no such request.")
}

fn drawn(project: &Project) -> Value {
    json!({
        "id": project.id, "agent_id": project.agent_id, "name": project.name, "folder": shown(Path::new(&project.folder)),
        "branch": Git::new(Path::new(&project.folder)).current(),
    })
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// The path as typed, `~` included.
fn whole(folder: &str) -> Result<PathBuf> {
    let folder = folder.trim();
    let path = match folder.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => home().map(|h| h.join(rest.trim_start_matches(['/', '\\']))),
        _ => Some(PathBuf::from(folder)),
    };
    path.filter(|p| p.is_absolute()).ok_or_else(|| refuse("invalid", "Give the whole path of the folder, such as ~/projects/vizier."))
}

fn tree(place: &Place, path: &str) -> Result<Value> {
    let found = place.existing(path)?;
    let mut walk = walk::builder(&found.path, false);
    walk.max_depth(Some(1));
    let mut entries: Vec<_> = walk::entries(&walk, &place.cwd).map(|e| (!e.folder, e.rel)).collect();
    entries.sort_by_key(|(file, rel)| (*file, rel.to_lowercase()));
    Ok(entries.into_iter().map(|(file, rel)| json!({ "name": rel.rsplit('/').next(), "path": rel, "kind": if file { "file" } else { "folder" } })).collect())
}

fn size(bytes: u64) -> String {
    if bytes < 1024 * 1024 { format!("{} KB", bytes.div_ceil(1024)) } else { format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0) }
}

fn file(place: &Place, path: &str) -> Result<Value> {
    let found = place.inside(path)?;
    let described = |note: String, sha: String| json!({ "path": found.rel, "text": null, "note": note, "sha256": sha, "marks": {} });
    let Ok(meta) = std::fs::metadata(&found.path) else { return Ok(described("This file is not there any more.".into(), String::new())) };
    if meta.is_dir() {
        return Ok(described("This is a folder.".into(), String::new()));
    }
    if meta.len() > MAX_SHOWN_BYTES {
        return Ok(described(format!("This file is too large to show ({}).", size(meta.len())), String::new()));
    }
    let bytes = std::fs::read(&found.path)?;
    let sha = sha256(&bytes);
    if walk::is_binary(&bytes) {
        return Ok(described(format!("This is a binary file ({}).", size(meta.len())), sha));
    }
    // Shown with replacements it would be saved with them too.
    let Ok(text) = String::from_utf8(bytes) else { return Ok(described("This file is not UTF-8 text.".into(), sha)) };
    let git = Git::new(&place.cwd);
    let tracked = git.run(&["ls-files", "--error-unmatch", "--", &found.rel]).is_ok();
    // In a new file every line is new, which says nothing.
    let marks = if tracked { status::marks(&git.file_diff(&found.rel, 0)?) } else { Default::default() };
    Ok(json!({ "path": found.rel, "text": text, "sha256": sha, "marks": marks }))
}

#[cfg(all(test, not(windows)))]
#[path = "routes_tests.rs"]
mod tests;
