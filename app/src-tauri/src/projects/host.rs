//! The running projects feature: each account's store, the calls an agent makes and the ones that
//! stand still until the person has answered.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use anyhow::{Result, anyhow};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{oneshot, watch};

use super::{
    Refused,
    changes::Watches,
    frame::Frames,
    git::Git,
    instructions,
    ledger::Ledger,
    new_id,
    path::Place,
    policy::{
        action::{Action, Kind},
        approvals::{self, InForce},
        settings::AUTO,
        decide::{Decision, Review},
    },
    review::{self, Outcome, Reviewed, Reviewer, Tally, Verdict},
    runs::Running,
    skills,
    store::{self, Approval, Project, Run, Store},
    suggest::Suggest,
    tools::{self, At, Entry},
};

/// How long a call stands still for an answer. After it the question stays and the agent goes on.
const ANSWER_WITHIN: Duration = Duration::from_secs(240);

/// What the window is told, to read again what it shows.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Event {
    Changed { project_id: String, paths: Vec<String> },
    Run { project_id: String, topic_id: String, run: Box<Run> },
    Approval { project_id: String, topic_id: String },
    Review { project_id: String, topic_id: String },
}

impl Event {
    pub fn changed(project_id: &str, paths: Vec<String>) -> Self {
        Self::Changed { project_id: project_id.into(), paths }
    }

    pub fn run(project_id: &str, run: &Run) -> Self {
        Self::Run { project_id: project_id.into(), topic_id: run.topic.clone(), run: Box::new(run.clone()) }
    }

    fn approval(project_id: &str, topic: &str) -> Self {
        Self::Approval { project_id: project_id.into(), topic_id: topic.into() }
    }
}

type Tell = Box<dyn Fn(Event) + Send + Sync>;

pub struct ProjectsHost {
    /// The app's data folder.
    base: PathBuf,
    tell: Tell,
    /// One store per account, so its lock covers every writer.
    stores: Mutex<HashMap<String, Arc<Store>>>,
    pub(super) ledger: Ledger,
    pub(super) running: Running,
    pub(super) watches: Watches,
    pub(super) suggest: Suggest,
    pub frames: Frames,
    /// Held from looking at a file to having written it.
    pub(super) writing: Mutex<()>,
    /// Calls standing still, by the question they asked.
    waiting: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    /// Calls under way, by their id, to be ended.
    calls: Mutex<HashMap<String, watch::Sender<bool>>>,
    /// How the reviewer's answers went in each conversation.
    tally: Mutex<Tally>,
    /// How many calls work in each folder.
    busy: Mutex<HashMap<PathBuf, usize>>,
}

/// Which conversation a call is made in, and what it asks for.
pub struct CallRequest {
    pub project_id: String,
    pub topic_id: String,
    pub call_id: String,
    pub tool: String,
    pub args: Value,
}

/// The person's answer to a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Once,
    Always,
    Deny,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a call works in a folder: counted for as long as it is held.
struct Busy<'a>(&'a ProjectsHost, PathBuf);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut busy = held(&self.0.busy);
        if let Some(count) = busy.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                busy.remove(&self.1);
            }
        }
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.map_err(|e| anyhow!("the work was cut short: {e}"))?
}

/// A refusal as the agent reads it: data, so a script can go on from it.
fn told(error: anyhow::Error) -> Value {
    match error.downcast::<Refused>() {
        Ok(refused) => json!({ "status": refused.status, "message": refused.message }),
        Err(e) => {
            tracing::warn!("a project's tool failed: {e:#}");
            json!({ "status": "failed", "message": e.to_string() })
        }
    }
}

const NOT_ANOTHER_WAY: &str = "Don’t try to do the same thing another way; go on without it, or ask the person.";

/// Everything looked up for one call.
struct Prepared {
    entry: Entry,
    store: Arc<Store>,
    project: Project,
    place: Place,
    actions: Vec<Action>,
    key: String,
    decision: Decision,
    /// The project's own files it runs, where a reviewer reads them.
    started: Vec<review::Started>,
}

impl Prepared {
    /// What stands for the whole call: the part that always asks, else the first.
    fn about(&self) -> Option<&Action> {
        self.actions.iter().find(|a| a.always.is_some()).or(self.actions.first())
    }

    fn target(&self, request: &CallRequest) -> String {
        (self.entry.target)(&request.args).or_else(|| self.about().map(|a| a.target.clone())).unwrap_or_default()
    }
}

/// What the reviewer's answer comes to for a call.
enum Judged {
    /// With the review that let it; none where the person had said yes.
    Goes(Option<String>),
    /// With what the agent is told.
    Stops(Value),
    /// The person is asked, with why it was left to them.
    Asks(String),
}

impl ProjectsHost {
    pub fn new(base: PathBuf, tell: Tell) -> Self {
        Self {
            base,
            tell,
            stores: Mutex::default(),
            ledger: Ledger::default(),
            running: Running::default(),
            watches: Watches::default(),
            suggest: Suggest::default(),
            frames: Frames::default(),
            writing: Mutex::default(),
            waiting: Mutex::default(),
            calls: Mutex::default(),
            tally: Mutex::default(),
            busy: Mutex::default(),
        }
    }

    pub fn tell(&self, event: Event) {
        (self.tell)(event);
    }

    fn folder(&self, account: &str) -> PathBuf {
        self.base.join("projects").join(account)
    }

    pub fn store(&self, account: &str) -> Result<Arc<Store>> {
        let mut stores = held(&self.stores);
        if let Some(store) = stores.get(account) {
            return Ok(store.clone());
        }
        let store = Arc::new(Store::open(&self.folder(account))?);
        stores.insert(account.to_string(), store.clone());
        Ok(store)
    }

    /// Forgets an account's projects. The folders themselves stay as they are.
    pub fn forget(&self, account: &str) -> Result<()> {
        held(&self.stores).remove(account);
        match std::fs::remove_dir_all(self.folder(account)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Where a conversation works. The project's own folder for one that has not started.
    pub fn place(&self, store: &Store, project: &Project, topic: &str) -> Result<Place> {
        let root = Path::new(&project.folder);
        let session = store.session(&project.id, topic)?;
        let worktree = session.and_then(|s| s.worktree).map(|w| w.path);
        Place::new(root, worktree.as_deref().unwrap_or(root))
    }

    /// Whether an agent does something in this folder right now.
    pub fn is_busy(&self, folder: &Path) -> bool {
        held(&self.busy).contains_key(folder)
    }

    fn works_in(&self, folder: &Path) -> Busy<'_> {
        *held(&self.busy).entry(folder.into()).or_default() += 1;
        Busy(self, folder.into())
    }

    // ---- what a conversation declares

    /// `{tools, category, notes}` for the requests of a project's conversation.
    pub async fn declarations(self: &Arc<Self>, account: &str, project_id: &str, topic: &str) -> Result<Value> {
        let (host, account, id, topic) = (self.clone(), account.to_string(), project_id.to_string(), topic.to_string());
        blocking(move || {
            let store = host.store(&account)?;
            let project = store.get(&id)?;
            let place = host.place(&store, &project, &topic)?;
            let proposed = store.session(&id, &topic)?.is_some_and(|s| s.spec_proposed);
            Ok(json!({
                "tools": tools::declarations(proposed),
                "category": { "name": tools::CATEGORY, "description": tools::CATEGORY_DESCRIPTION },
                "notes": notes(&store, &project, &place, proposed)?,
            }))
        })
        .await
    }

    // ---- calls

    /// Runs one tool for the agent. What stands in its way comes back as a result with `status`.
    /// `reviewer` answers for the person where their settings let it.
    pub async fn call(self: &Arc<Self>, account: &str, reviewer: &dyn Reviewer, request: CallRequest) -> Value {
        let (cancel, cancelled) = watch::channel(false);
        let call_id = request.call_id.clone();
        held(&self.calls).insert(call_id.clone(), cancel);
        let answer = self.run_call(account.to_string(), reviewer, request, cancelled).await;
        held(&self.calls).remove(&call_id);
        answer.unwrap_or_else(told)
    }

    /// The conversation no longer waits for this call: a question it asked stays.
    pub fn cancel(&self, call_id: &str) {
        if let Some(call) = held(&self.calls).get(call_id) {
            let _ = call.send(true);
        }
    }

    fn prepare(&self, account: &str, request: &CallRequest) -> Result<Prepared> {
        let entry = tools::entry(&request.tool)?;
        let store = self.store(account)?;
        let project = store.get(&request.project_id)?;
        let place = self.place(&store, &project, &request.topic_id)?;
        let actions = (entry.needs)(&request.args, &place)?;
        let decision = approvals::in_force(&store, &project.id, &place)?.decide(&actions);
        let key = store::call_key(&request.tool, &request.args, &place.cwd);
        let started = if matches!(decision, Decision::Ask { review: Some(_), .. }) { review::started(&actions, &place) } else { vec![] };
        Ok(Prepared { entry, store, project, place, actions, key, decision, started })
    }

    async fn run_call(self: &Arc<Self>, account: String, reviewer: &dyn Reviewer, request: CallRequest, mut cancelled: watch::Receiver<bool>) -> Result<Value> {
        let request = Arc::new(request);
        let prepare = || {
            let (host, account, request) = (self.clone(), account.clone(), request.clone());
            blocking(move || host.prepare(&account, &request))
        };
        let mut ready = prepare().await?;
        let _busy = self.works_in(&ready.place.cwd);
        let mut let_by = None;
        if let Decision::Ask { mut reason, rule, review } = ready.decision.clone() {
            // Once they were asked about this very call it stays theirs, and a no stays a no.
            let review = match review {
                Some(_) if ready.store.is_theirs(&ready.project.id, &request.topic_id, &ready.key)? => None,
                review => review,
            };
            let judged = match review {
                Some(review) if !ready.store.spend(&ready.project.id, &request.topic_id, &ready.key)? => Some(self.review(&ready, &request, &reason, review, reviewer, &mut cancelled).await?),
                // The person's yes was there already.
                Some(_) => Some(Judged::Goes(None)),
                None => None,
            };
            match judged {
                Some(Judged::Goes(id)) => let_by = id,
                Some(Judged::Stops(refusal)) => return Ok(refusal),
                asks => {
                    if let Some(Judged::Asks(why)) = asks {
                        reason = format!("{reason} {why}");
                    }
                    if let Some(refusal) = self.ask(&ready, &request, reason, rule, &mut cancelled).await? {
                        return Ok(refusal);
                    }
                }
            }
            // The yes was to what was asked. A link or a setting may have changed while it waited.
            let again = prepare().await?;
            if again.actions != ready.actions || again.place != ready.place || (review.is_some() && again.started != ready.started) {
                return Ok(json!({ "status": "needs_approval", "message": "What this does changed before it could run. Try again to ask anew." }));
            }
            ready = again;
        }
        if let Decision::Deny { reason } = &ready.decision {
            return Ok(json!({ "status": "denied", "message": format!("{reason} {NOT_ANOTHER_WAY}") }));
        }
        if *cancelled.borrow() {
            return Ok(json!({ "status": "cancelled", "message": "The call was cancelled." }));
        }
        let host = self.clone();
        blocking(move || {
            let Prepared { entry, store, project, place, .. } = ready;
            let at = At::new(&host, &store, &project, &request.topic_id, &place, cancelled);
            let answer = (entry.run)(request.args.clone(), &at);
            if let (Some(review), Some(run)) = (&let_by, answer.as_ref().ok().and_then(|a| a["run_id"].as_str())) {
                store.review_ran(review, run)?;
                host.tell(Event::Review { project_id: project.id.clone(), topic_id: request.topic_id.clone() });
            }
            let paths = at.changed.take();
            if !paths.is_empty() {
                host.tell(Event::changed(&project.id, paths));
            }
            answer
        })
        .await
    }

    /// Asks the reviewer, and keeps what it decided.
    async fn review(self: &Arc<Self>, ready: &Prepared, request: &CallRequest, reason: &str, review: Review, reviewer: &dyn Reviewer, cancelled: &mut watch::Receiver<bool>) -> Result<Judged> {
        let about = ready.about();
        let (kind, target) = (about.map_or(Kind::Shell, |a| a.kind), ready.target(request));
        let body = {
            let (store, project, place, started) = (ready.store.clone(), ready.project.clone(), ready.place.clone(), ready.started.clone());
            let (topic, target, reason) = (request.topic_id.clone(), target.clone(), reason.to_string());
            blocking(move || review::Case { store: &store, project: &project, topic: &topic, place: &place, kind, target: &target, reason: &reason, needs_request: review.needs_request, started: &started }.body()).await?
        };
        let conversation = format!("{}/{}", ready.project.id, request.topic_id);
        let answer = tokio::select! {
            answer = review::ask(reviewer, &self.tally, &ready.project.agent_id, &conversation, body) => answer,
            _ = cancelled.wait_for(|end| *end) => return Ok(Judged::Stops(json!({ "status": "cancelled", "message": "The call was cancelled." }))),
        };
        let outcome = match answer.verdict {
            Verdict::Ask => return Ok(Judged::Asks(answer.reason)),
            Verdict::Allow => Outcome::Allowed,
            Verdict::Refuse => Outcome::Refused,
        };
        let made = Reviewed { id: new_id("v"), call_id: request.call_id.clone(), kind, target, outcome, reason: answer.reason, asked_in: answer.asked_in, run_id: None };
        ready.store.add_review(&ready.project.id, &request.topic_id, &ready.key, &made)?;
        self.tell(Event::Review { project_id: ready.project.id.clone(), topic_id: request.topic_id.clone() });
        Ok(match outcome {
            Outcome::Refused => Judged::Stops(json!({
                "status": "denied",
                "message": format!("A reviewer, standing in for the person, turned this back: {} Look for a safer way to what the person asked for, or go on without it and say so. Don’t try to do the same thing by a detour.", made.reason),
            })),
            _ => Judged::Goes(Some(made.id)),
        })
    }

    /// The person allows once what the reviewer turned back. The call is over, so the agent is told.
    pub fn overrule(&self, store: &Store, project: &Project, topic: &str, id: &str) -> Result<Value> {
        let made = store.overrule(&project.id, topic, id)?.ok_or_else(|| super::refuse("answered", "This was allowed already."))?;
        self.tell(Event::Review { project_id: project.id.clone(), topic_id: topic.into() });
        Ok(json!({ "resume": { "call_id": made.call_id, "text": format!("What was turned back earlier, `{}`, is now allowed once. Make the same call again now.", made.target) } }))
    }

    /// Asks the person and waits. None when they said yes; else what the agent is told.
    async fn ask(self: &Arc<Self>, ready: &Prepared, request: &CallRequest, reason: String, rule: Option<String>, cancelled: &mut watch::Receiver<bool>) -> Result<Option<Value>> {
        let (store, project, topic, key) = (&ready.store, ready.project.id.clone(), request.topic_id.clone(), ready.key.clone());
        if store.spend(&project, &topic, &key)? {
            return Ok(None);
        }
        let about = ready.about();
        let asked = Approval {
            id: new_id("a"),
            kind: about.map_or(Kind::Shell, |a| a.kind),
            target: ready.target(request),
            intent: (ready.entry.intent)(&request.args),
            reason,
            rule,
            call_id: request.call_id.clone(),
        };
        let asked = store.ask(&project, &topic, &key, &asked)?;
        let (answer, mut answered) = oneshot::channel();
        held(&self.waiting).insert(asked.id.clone(), answer);
        self.tell(Event::approval(&project, &topic));
        let heard = tokio::select! {
            // Without an answer, a second call like this one took over the question.
            said = &mut answered => Some(said.ok()),
            _ = cancelled.wait_for(|end| *end) => None,
            _ = tokio::time::sleep(ANSWER_WITHIN) => None,
        };
        let said = heard.unwrap_or_else(|| {
            held(&self.waiting).remove(&asked.id);
            // Answered in the moment the wait ended: that answer was taken for this call.
            answered.try_recv().ok()
        });
        Ok(match said {
            Some(true) if store.spend(&project, &topic, &key)? => None,
            Some(false) => Some(json!({ "status": "denied", "message": format!("The person said no to `{}`. {NOT_ANOTHER_WAY}", asked.target) })),
            _ => Some(json!({
                "status": "needs_approval",
                "approval_id": asked.id,
                "message": format!("The person has not answered yet whether `{}` may go ahead. The question stays open: finish what you can without it, then end your turn. When they allow it you are told, and can make the same call again.", asked.target),
            })),
        })
    }

    /// The person answered. `{resume}` says what to tell the agent where no call waits any more.
    pub fn answer(&self, store: &Store, project: &Project, topic: &str, id: &str, answer: Answer) -> Result<Value> {
        if answer == Answer::Always {
            let pending = store.pending(&project.id, topic)?;
            let rule = pending.iter().find(|a| a.id == id).and_then(|a| a.rule.as_deref());
            let rule = rule.ok_or_else(|| super::refuse("invalid", "This can’t be allowed for good. Allow it once instead."))?;
            approvals::always_allow(store, &project.id, &self.place(store, project, topic)?, rule)?;
            self.tell(Event::changed(&project.id, vec![super::SETTINGS_LOCAL.into()]));
        }
        let allowed = answer != Answer::Deny;
        let waiter = held(&self.waiting).remove(id);
        let Some(asked) = store.answer(&project.id, topic, id, allowed)? else {
            return Err(super::refuse("answered", "This was answered already."));
        };
        let heard = waiter.is_some_and(|waiter| waiter.send(allowed).is_ok());
        self.tell(Event::approval(&project.id, topic));
        let resume = (!heard).then(|| {
            let what = if allowed { "allowed. Make the same call again now." } else { "refused. Go on without it." };
            json!({ "call_id": asked.call_id, "text": format!("What you asked for earlier, `{}`, is now {what}", asked.target) })
        });
        Ok(json!({ "resume": resume }))
    }
}

/// The engine keeps this much of each note.
const NOTE_BYTES: usize = 512;

fn clipped(text: String) -> String {
    if text.len() <= NOTE_BYTES {
        return text;
    }
    format!("{}…", &text[..text.floor_char_boundary(NOTE_BYTES - 3)])
}

/// What the project is now, for the head of the turn. Few and short: the engine cuts them.
fn notes(store: &Store, project: &Project, place: &Place, proposed: bool) -> Result<Vec<String>> {
    let InForce { preset, warnings, .. } = approvals::in_force(store, &project.id, place)?;
    let branch = Git::new(&place.cwd).status().and_then(|s| s.branch);
    let on = branch.map_or_else(String::new, |b| format!(", on branch {b}"));
    let own = if place.cwd == place.root { "" } else { ", in a worktree of this conversation's own" };
    let rest = if preset == AUTO { "is reviewed first, and asks the person only where that is left open" } else { "asks the person by itself" };
    let mut notes = vec![clipped(format!(
        "The person has the project \"{}\" open beside this chat{on}{own}. Work in it only with the project_ tools; paths are from its folder. Permissions: {preset}. What they don't cover {rest}.",
        project.name
    ))];
    if let Some(found) = instructions::read(&place.cwd).filter(|i| !i.text.is_empty()) {
        // Short ones are here in full, so a small change needs no reading first.
        let text = format!("The project's instructions for you, from {}: {}", found.file, found.text);
        notes.push(if text.len() <= NOTE_BYTES {
            text
        } else {
            format!("The project's instructions for you are in {}. Before anything else in this conversation, read it with project_read_file and follow it.", found.file)
        });
    }
    let skills = skills::list(&place.cwd);
    let named: Vec<String> = skills.iter().map(|s| if s.description.is_empty() { s.name.clone() } else { format!("{} ({})", s.name, s.description.chars().take(60).collect::<String>()) }).collect();
    let own = if named.is_empty() { String::new() } else { format!(" The project's: {}.", named.join("; ")) };
    notes.push(clipped(format!("“Follow the project skill `/<name>`” asks for one of the project's skills: load it with project_read_skill and follow it. Always there: specify, clarify, plan, tasks, implement, verify.{own}")));
    if !proposed {
        notes.push("Small and clear changes need no spec: just make them. For a large or risky one you may suggest writing a spec first, once, with project_propose_spec.".into());
    }
    if let Some(warning) = warnings.first() {
        notes.push(clipped(format!("The project's settings have a mistake: {warning}.")));
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_as_the_window_reads_them() {
        assert_eq!(json!(Event::changed("p", vec!["a".into()])), json!({ "type": "changed", "projectId": "p", "paths": ["a"] }));
        assert_eq!(json!(Event::approval("p", "t")), json!({ "type": "approval", "projectId": "p", "topicId": "t" }));
    }
}
