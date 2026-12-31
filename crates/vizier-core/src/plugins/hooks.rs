//! The one place where plugins see, change and stop what an agent does.
//!
//! Every kind of work goes through a [`Gate`], taken from the same snapshot as the tools it
//! works with. Hooks that change things are asked first and guards last, so a guard judges
//! exactly what goes on; nothing may touch a value after it left the gate. A hook that can't
//! answer lets work go on or stops it, as its plugin says; a guard an administrator required
//! always stops it.

use std::{
    borrow::Cow,
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio::sync::Semaphore;

use super::{
    link::LinkError,
    manifest::{Hook, OnFailure, Point},
    masks::Masks,
};
use crate::{
    agents::{asker::Asker, tools::ToolContext},
    custom_tools::schema,
    schema::{
        VizierSession,
        plugin::{HookOutcome, HookPlace, PluginEvent},
    },
    secrets::SecretRedactor,
};

/// How long work waits for a guard whose plugin is starting.
const START_WAIT: Duration = Duration::from_secs(30);
/// The longest reason, in characters, that is passed on.
const MAX_REASON: usize = 200;
/// The most of the results a reply was written from that a hook is sent, in bytes.
const MAX_SOURCES: usize = 64 << 10;
/// Hooks of one plugin that run afterwards: at once, and waiting for their turn.
const AFTER_AT_ONCE: usize = 4;
const AFTER_WAITING: usize = 64;

/// Whom a question to a hook is about.
#[derive(Clone)]
pub struct Who {
    pub session: VizierSession,
    pub asker: Asker,
    pub redactor: Arc<SecretRedactor>,
    /// Nothing is kept of this conversation, so nothing is kept of what hooks did in it.
    pub leaves_no_record: bool,
}

impl From<&ToolContext> for Who {
    fn from(ctx: &ToolContext) -> Self {
        Self {
            session: ctx.session.clone(),
            asker: ctx.asker.clone(),
            redactor: ctx.secret_redactor.clone(),
            leaves_no_record: false,
        }
    }
}

/// One plugin, as the thing that answers its hooks for one agent.
#[async_trait::async_trait]
pub trait Asks: Send + Sync {
    /// `question` is the body of `vizier/hook`.
    async fn ask(&self, hook: &Hook, question: Value, who: &Who) -> Result<Value, LinkError>;

    /// Whether it is on its way to being ready.
    fn is_starting(&self, hook: &Hook) -> bool;

    /// Hooks of the same plugin that run afterwards share it.
    fn afterwards(&self) -> Arc<Afterwards>;
}

/// The hooks of one plugin that run after their step, without holding it.
pub struct Afterwards {
    turns: Semaphore,
    held: AtomicUsize,
}

impl Default for Afterwards {
    fn default() -> Self {
        Self { turns: Semaphore::new(AFTER_AT_ONCE), held: AtomicUsize::new(0) }
    }
}

struct Place(Arc<Afterwards>);

impl Afterwards {
    fn place(self: Arc<Self>) -> Option<Place> {
        let before = self.held.fetch_add(1, Ordering::SeqCst);
        let place = Place(self);
        (before < AFTER_AT_ONCE + AFTER_WAITING).then_some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.held.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A hook as one agent has it.
#[derive(Clone)]
pub struct AgentHook {
    pub plugin: Arc<str>,
    /// The plugin's name, for people.
    pub name: Arc<str>,
    pub hook: Arc<Hook>,
    /// An administrator requires the plugin on this agent.
    pub required: bool,
    pub asks: Arc<dyn Asks>,
}

impl AgentHook {
    fn denies_on_failure(&self) -> bool {
        self.hook.on_failure == OnFailure::Deny || (self.required && self.hook.guard)
    }

    fn denied(&self, reason: impl Into<String>) -> Denied {
        Denied { plugin: self.name.clone(), reason: reason.into() }
    }
}

/// Where what hooks did is written down.
#[async_trait::async_trait]
pub trait Events: Send + Sync {
    async fn happened(&self, event: PluginEvent);
}

/// Why something doesn't go on.
#[derive(Debug, Clone, PartialEq)]
pub struct Denied {
    /// The plugin's name.
    pub plugin: Arc<str>,
    pub reason: String,
}

impl std::fmt::Display for Denied {
    /// As a tool's result, which is what an agent reads.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "denied: {} ({})", self.reason, self.plugin)
    }
}

impl Denied {
    /// To the person whose message didn't get through.
    pub fn for_sender(&self) -> String {
        format!("{} {}: {}", self.plugin, crate::schema::NOT_LET_THROUGH, self.reason)
    }

    /// In the place of a reply.
    pub fn for_reader(&self) -> String {
        format!("{} held this reply back: {}", self.plugin, self.reason)
    }
}

/// A plugin that changed something on its way.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangedBy {
    pub plugin: Arc<str>,
    pub name: Arc<str>,
    /// It asked that people and the agent can still read what was there before.
    pub keeps_original: bool,
}

/// What goes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Passed<T> {
    pub value: T,
    /// Empty when it is, byte for byte, what came in.
    pub changed: Vec<ChangedBy>,
    /// Whether what was there before may be kept: a hook asked for it, and the guards had
    /// nothing to change.
    pub keeps_original: bool,
}

/// What kind of message reaches an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    /// Somebody wrote it.
    Chat,
    /// Something happened that a trigger watches for.
    Event,
    /// Work nobody is there for: a scheduled task, a dream, another agent asking.
    Task,
    /// Work in the background brought its results.
    Delivery,
}

impl MessageKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Event => "event",
            Self::Task => "task",
            Self::Delivery => "delivery",
        }
    }
}

/// Which words of an agent are judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    Final,
    /// What it says beside its tool calls.
    Narration,
    /// What it thinks, for hooks that ask for that.
    Thought,
}

impl ReplyKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Final => "final",
            Self::Narration => "narration",
            Self::Thought => "thought",
        }
    }
}

/// A call whose result a reply was written from.
#[derive(Debug, Clone)]
pub struct Source {
    pub tool: String,
    pub input: Value,
    pub output: Value,
}

struct Question<'a> {
    at: Point,
    tool: Option<&'a str>,
    /// What a changed input has to fit.
    schema: Option<&'a Value>,
    /// Whether hooks that change are left out.
    guards_only: bool,
    thought: bool,
    sources: &'a [Source],
}

impl Question<'_> {
    fn at(at: Point) -> Self {
        Self { at, tool: None, schema: None, guards_only: false, thought: false, sources: &[] }
    }
}

/// What a hook wants.
enum Wish {
    GoOn,
    Change { value: Value, keeps_original: bool },
    Deny(String),
}

impl Wish {
    fn read(mut answer: Value) -> Result<Self, String> {
        let text = |value: &Value| value.as_str().map(str::to_string);
        match answer["do"].as_str() {
            Some("go_on") => Ok(Self::GoOn),
            Some("change") => match answer.get_mut("value").map(Value::take) {
                Some(value) => Ok(Self::Change { value, keeps_original: answer["keep_original"] == true }),
                None => Err("it answered `change` without a value".into()),
            },
            Some("deny") => {
                let reason = text(&answer["reason"]).filter(|reason| !reason.trim().is_empty());
                Ok(Self::Deny(short(&reason.unwrap_or_else(|| "it gave no reason".into()))))
            }
            _ => Err("its answer says neither `go_on`, `change` nor `deny`".into()),
        }
    }
}

fn short(reason: &str) -> String {
    match reason.char_indices().nth(MAX_REASON) {
        Some((end, _)) => format!("{}…", &reason[..end]),
        None => reason.to_string(),
    }
}

/// The hooks on one agent's work, in the order they are asked.
#[derive(Clone)]
pub struct Gate {
    hooks: Arc<Vec<AgentHook>>,
    /// Plugins that started this work themselves: their own hooks aren't asked about it.
    skips: BTreeSet<Arc<str>>,
    events: Option<Arc<dyn Events>>,
    /// Nobody could say which hooks there are, so nothing passes.
    closed: bool,
}

impl Default for Gate {
    /// Closed, until somebody finds out what belongs on it.
    fn default() -> Self {
        Self { hooks: Arc::default(), skips: BTreeSet::new(), events: None, closed: true }
    }
}

impl Gate {
    /// `order` is what an administrator set. A hook without a place in it comes last, by plugin.
    pub fn new(mut hooks: Vec<AgentHook>, order: &[HookPlace], events: Arc<dyn Events>) -> Self {
        let place = |of: &AgentHook| {
            order.iter().find(|place| place.is_of(&of.plugin, &of.hook)).map_or(u32::MAX, |place| place.position)
        };
        // Stable, so that hooks of one plugin stay as its manifest has them.
        hooks.sort_by_cached_key(|hook| (place(hook), hook.plugin.clone()));
        Self { hooks: Arc::new(hooks), skips: BTreeSet::new(), events: Some(events), closed: false }
    }

    /// A gate that lets everything pass, which anywhere else would be a hole.
    #[cfg(test)]
    pub fn open_for_tests() -> Self {
        Self { closed: false, ..Self::default() }
    }

    /// The gate for work that `plugin` starts itself.
    pub fn within(&self, plugin: &Arc<str>) -> Self {
        let mut inner = self.clone();
        inner.skips.insert(plugin.clone());
        inner
    }

    fn asked<'a>(&'a self, question: &'a Question<'a>) -> impl Iterator<Item = &'a AgentHook> {
        self.hooks.iter().filter(move |hook| {
            hook.hook.at == question.at
                && question.tool.is_none_or(|tool| hook.hook.tools.takes(tool))
                && (!question.thought || hook.hook.thoughts)
                && !self.skips.contains(&hook.plugin)
        })
    }

    /// Whether anything is asked at `at`, so that what a question needs isn't gathered for nobody.
    pub fn asks_at(&self, at: Point) -> bool {
        self.closed || self.hooks.iter().any(|hook| hook.hook.at == at && !self.skips.contains(&hook.plugin))
    }

    /// Whether a hook wants to see what a reply was written from.
    pub fn wants_sources(&self) -> bool {
        self.hooks.iter().any(|hook| hook.hook.with_sources)
    }

    /// Before a message is saved or an agent reads it. `files` are `{id, name, type}`.
    pub async fn message(&self, who: &Who, kind: MessageKind, text: &str, files: Vec<Value>) -> Result<Passed<String>, Denied> {
        let value = json!({ "kind": kind.as_str(), "text": text, "files": files });
        self.judge(who, Question::at(Point::Message), value).await.map(|passed| passed.take_text("text", text))
    }

    /// Before a tool runs. `unchanged` leaves out the hooks that change things, not the guards.
    pub async fn before_tool(
        &self,
        who: &Who,
        tool: &str,
        input: Value,
        schema: Option<&Value>,
        unchanged: bool,
    ) -> Result<Passed<Value>, Denied> {
        let question = Question { tool: Some(tool), schema, guards_only: unchanged, ..Question::at(Point::BeforeTool) };
        self.judge(who, question, input).await
    }

    /// Before anything reads what a tool gave back; `ok` is false for the text of an error.
    pub async fn after_tool(
        &self,
        who: &Who,
        tool: &str,
        input: &Value,
        ok: bool,
        output: Value,
        unchanged: bool,
    ) -> Result<Passed<Value>, Denied> {
        let question = Question { tool: Some(tool), guards_only: unchanged, ..Question::at(Point::AfterTool) };
        if self.asked(&question).next().is_none() && !self.closed {
            return Ok(Passed { value: output, changed: vec![], keeps_original: false });
        }
        let value = json!({ "input": input, "ok": ok, "output": output });
        let mut passed = self.judge(who, question, value).await?;
        passed.value = passed.value["output"].take();
        Ok(passed)
    }

    /// Before a reply is saved, shown or sent. `sources` are only looked at for hooks that ask.
    pub async fn reply(&self, who: &Who, kind: ReplyKind, text: &str, sources: &[Source]) -> Result<Passed<String>, Denied> {
        let question = Question { thought: kind == ReplyKind::Thought, sources, ..Question::at(Point::Reply) };
        let value = json!({ "kind": kind.as_str(), "text": text });
        self.judge(who, question, value).await.map(|passed| passed.take_text("text", text))
    }

    /// Tell of a handover from a full context to a new one. Nothing waits for it.
    pub fn handover(&self, who: &Who, text: &str) {
        let question = Question::at(Point::Handover);
        if self.asked(&question).next().is_none() {
            return;
        }
        let mut value = json!({ "text": text });
        Masks::new(&who.redactor, &[&value]).hide(&mut value);
        for hook in self.asked(&question) {
            self.afterwards(hook, who, &question, &value, &Value::Null);
        }
    }

    async fn judge(&self, who: &Who, question: Question<'_>, value: Value) -> Result<Passed<Value>, Denied> {
        if self.closed {
            let reason = "it can't tell what guards this agent right now".to_string();
            return Err(Denied { plugin: "Vizier".into(), reason });
        }
        if self.asked(&question).next().is_none() {
            return Ok(Passed { value, changed: vec![], keeps_original: false });
        }
        let mut sources = match self.asked(&question).any(|hook| hook.hook.with_sources) {
            true => sources_of(question.sources),
            false => Value::Null,
        };
        let masks = Masks::new(&who.redactor, &[&value, &sources]);
        let mut shown = value.clone();
        masks.hide(&mut shown);
        masks.hide(&mut sources);

        let mut changed: Vec<ChangedBy> = vec![];
        let changing = |hook: &&AgentHook| !hook.hook.guard && !hook.hook.after;
        for hook in self.asked(&question).filter(changing).filter(|_| !question.guards_only) {
            if let Some((new, keeps_original)) = self.ask(hook, who, &question, &shown, &sources, &masks).await? {
                shown = new;
                changed.push(ChangedBy { plugin: hook.plugin.clone(), name: hook.name.clone(), keeps_original });
            }
        }
        let asked_to_keep = changed.iter().any(|by| by.keeps_original);

        // What one guard changed the ones before it haven't judged, so they are all asked again.
        let mut guards_changed = false;
        for again in [false, true] {
            for hook in self.asked(&question).filter(|hook| hook.hook.guard) {
                let Some((new, _)) = self.ask(hook, who, &question, &shown, &sources, &masks).await? else { continue };
                if again {
                    return Err(hook.denied("the guards here don't agree on what may go on"));
                }
                guards_changed = true;
                shown = new;
                changed.push(ChangedBy { plugin: hook.plugin.clone(), name: hook.name.clone(), keeps_original: false });
            }
            if !guards_changed {
                break;
            }
        }

        for hook in self.asked(&question).filter(|hook| hook.hook.after) {
            self.afterwards(hook, who, &question, &shown, &sources);
        }
        let value = match changed.is_empty() {
            true => value,
            false => {
                masks.show(&mut shown);
                shown
            }
        };
        Ok(Passed { value, keeps_original: asked_to_keep && !guards_changed, changed })
    }

    /// Ask one hook. `Some` is a changed value and whether what was there is to be kept.
    async fn ask(
        &self,
        hook: &AgentHook,
        who: &Who,
        question: &Question<'_>,
        shown: &Value,
        sources: &Value,
        masks: &Masks,
    ) -> Result<Option<(Value, bool)>, Denied> {
        let since = Instant::now();
        let wish = match self.answer(hook, who, question, shown, sources).await {
            Ok(Wish::GoOn) => return Ok(None),
            Ok(Wish::Change { value, keeps_original }) => match fit(question, shown, value, masks) {
                Ok(new) if new == *shown => return Ok(None),
                Ok(new) => Ok((new, keeps_original)),
                Err(why) => Err(why),
            },
            Ok(Wish::Deny(reason)) => {
                self.record(hook, who, question, HookOutcome::Denied, Some(reason.clone()), None, since).await;
                return Err(hook.denied(reason));
            }
            Err(why) => Err(why),
        };
        match wish {
            Ok((new, keeps_original)) => {
                let sizes = (size(question.at, shown), size(question.at, &new));
                self.record(hook, who, question, HookOutcome::Changed, None, Some(sizes), since).await;
                Ok(Some((new, keeps_original)))
            }
            Err(why) => {
                tracing::warn!(plugin = %hook.plugin, hook = %hook.hook.id, "a hook failed: {why}");
                self.record(hook, who, question, HookOutcome::Failed, Some(short(&why)), None, since).await;
                match hook.denies_on_failure() {
                    true => Err(hook.denied(format!("it has to judge this first, and can't: {}", short(&why)))),
                    false => Ok(None),
                }
            }
        }
    }

    async fn answer(
        &self,
        hook: &AgentHook,
        who: &Who,
        question: &Question<'_>,
        shown: &Value,
        sources: &Value,
    ) -> Result<Wish, String> {
        // Only what stops without an answer is worth waiting for.
        if hook.denies_on_failure() && hook.asks.is_starting(&hook.hook) {
            let started = async {
                while hook.asks.is_starting(&hook.hook) {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            };
            let _ = tokio::time::timeout(START_WAIT, started).await;
        }
        let asked = hook.asks.ask(&hook.hook, asked(hook, question, shown, sources), who);
        match tokio::time::timeout(hook.hook.timeout(), asked).await {
            Ok(Ok(answer)) => Wish::read(answer),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err(LinkError::TooLate.to_string()),
        }
    }

    /// Have a hook that runs after its step take its turn. What it wants is not followed.
    fn afterwards(&self, hook: &AgentHook, who: &Who, question: &Question<'_>, shown: &Value, sources: &Value) {
        let place = hook.asks.afterwards().place();
        let ask = asked(hook, question, shown, sources);
        let (gate, hook, who) = (self.clone(), hook.clone(), who.clone());
        let (at, tool) = (question.at, question.tool.map(str::to_string));
        tokio::spawn(async move {
            let question = Question { tool: tool.as_deref(), ..Question::at(at) };
            let since = Instant::now();
            let failed = |why: String| (HookOutcome::Failed, why);
            let result = match &place {
                None => Err((HookOutcome::Dropped, "too many of its hooks were waiting".to_string())),
                Some(place) => {
                    let _turn = place.0.turns.acquire().await;
                    match tokio::time::timeout(hook.hook.timeout(), hook.asks.ask(&hook.hook, ask, &who)).await {
                        Ok(Ok(answer)) => match Wish::read(answer) {
                            Ok(Wish::GoOn) => Ok(()),
                            Ok(_) => Err(failed("it can't change or deny what is done already".into())),
                            Err(why) => Err(failed(why)),
                        },
                        Ok(Err(e)) => Err(failed(e.to_string())),
                        Err(_) => Err(failed(LinkError::TooLate.to_string())),
                    }
                }
            };
            if let Err((outcome, why)) = result {
                tracing::warn!(plugin = %hook.plugin, hook = %hook.hook.id, "a hook failed: {why}");
                gate.record(&hook, &who, &question, outcome, Some(short(&why)), None, since).await;
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    async fn record(
        &self,
        hook: &AgentHook,
        who: &Who,
        question: &Question<'_>,
        outcome: HookOutcome,
        reason: Option<String>,
        sizes: Option<(u64, u64)>,
        since: Instant,
    ) {
        let Some(events) = self.events.as_ref().filter(|_| !who.leaves_no_record) else { return };
        events
            .happened(PluginEvent {
                seq: 0,
                at: crate::time::now(),
                plugin: hook.plugin.to_string(),
                hook: hook.hook.id.clone(),
                agent: who.session.0.clone(),
                point: question.at,
                tool: question.tool.map(str::to_string),
                outcome,
                // A plugin can write anything in there.
                reason: reason.map(|reason| who.redactor.text(&reason)),
                bytes_before: sizes.map(|(before, _)| before),
                bytes_after: sizes.map(|(_, after)| after),
                duration_ms: since.elapsed().as_millis() as u64,
            })
            .await;
    }
}

impl Passed<Value> {
    fn take_text(self, key: &str, original: &str) -> Passed<String> {
        let value = match self.changed.is_empty() {
            true => Cow::Borrowed(original),
            false => Cow::Owned(self.value[key].as_str().unwrap_or_default().to_string()),
        };
        Passed { value: value.into_owned(), changed: self.changed, keeps_original: self.keeps_original }
    }
}

/// The question as the plugin gets it.
fn asked(hook: &AgentHook, question: &Question<'_>, shown: &Value, sources: &Value) -> Value {
    let mut value = shown.clone();
    if hook.hook.with_sources && !sources.is_null() {
        value["read"] = sources.clone();
    }
    let mut asked = json!({ "hook": hook.hook.id, "at": question.at, "value": value });
    if let Some(tool) = question.tool {
        asked["tool"] = tool.into();
    }
    asked
}

/// The latest sources that fit into what a hook may be sent, in their order.
fn sources_of(sources: &[Source]) -> Value {
    let mut left = MAX_SOURCES;
    let mut out: Vec<Value> = vec![];
    for source in sources.iter().rev() {
        let one = json!({ "tool": source.tool, "input": source.input, "output": source.output });
        let size = one.to_string().len();
        if size > left {
            break;
        }
        left -= size;
        out.push(one);
    }
    out.reverse();
    Value::Array(out)
}

/// `answer` in the place of `shown`, as far as a hook may change it at this point.
fn fit(question: &Question<'_>, shown: &Value, mut answer: Value, masks: &Masks) -> Result<Value, String> {
    let mut new = shown.clone();
    match question.at {
        Point::Message | Point::Reply => match answer.get_mut("text").map(Value::take) {
            Some(text @ Value::String(_)) => new["text"] = text,
            _ => return Err("the value it answered with has no `text`".into()),
        },
        Point::AfterTool => match answer.as_object_mut().and_then(|answer| answer.remove("output")) {
            Some(output) => new["output"] = output,
            None => return Err("the value it answered with has no `output`".into()),
        },
        Point::BeforeTool => {
            if !answer.is_object() {
                return Err("the input it answered with isn't an object".into());
            }
            if let Some(expected) = question.schema {
                let mut real = answer.clone();
                masks.show(&mut real);
                let wrong = |problems: Vec<String>| format!("the input it answered with doesn't fit the tool: {}", problems.join("; "));
                schema::validate(expected, &real).map_err(wrong)?;
            }
            new = answer;
        }
        Point::Handover => return Err("it can't change a handover".into()),
    }
    Ok(new)
}

/// How much there is of what a hook may change.
fn size(at: Point, value: &Value) -> u64 {
    let part = match at {
        Point::Message | Point::Reply | Point::Handover => &value["text"],
        Point::AfterTool => &value["output"],
        Point::BeforeTool => value,
    };
    part.as_str().map_or_else(|| part.to_string().len(), str::len) as u64
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod tests;
