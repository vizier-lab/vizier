use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, AtomicU32},
};

use parking_lot::Mutex;

use super::*;
use crate::{
    plugins::manifest::ToolFilter,
    schema::VizierChannelId,
};

/// Answers with what it was given, in order, and then lets everything pass.
#[derive(Default)]
struct Fake {
    answers: Mutex<VecDeque<Result<Value, LinkError>>>,
    asked: Mutex<Vec<Value>>,
    starting: AtomicU32,
    slow: AtomicBool,
    afterwards: Arc<Afterwards>,
}

impl Fake {
    fn with(answers: impl IntoIterator<Item = Value>) -> Arc<Self> {
        Arc::new(Self { answers: Mutex::new(answers.into_iter().map(Ok).collect()), ..Self::default() })
    }

    fn broken() -> Arc<Self> {
        let gone = || Err(LinkError::Closed("it isn't running".into()));
        Arc::new(Self { answers: Mutex::new((0..9).map(|_| gone()).collect()), ..Self::default() })
    }

    fn values(&self) -> Vec<Value> {
        self.asked.lock().iter().map(|asked| asked["value"].clone()).collect()
    }
}

#[async_trait::async_trait]
impl Asks for Fake {
    async fn ask(&self, _: &Hook, question: Value, _: &Who) -> Result<Value, LinkError> {
        self.asked.lock().push(question);
        if self.slow.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
        self.answers.lock().pop_front().unwrap_or_else(|| Ok(json!({ "do": "go_on" })))
    }

    fn is_starting(&self, _: &Hook) -> bool {
        let left = self.starting.load(Ordering::SeqCst);
        self.starting.store(left.saturating_sub(1), Ordering::SeqCst);
        left > 0
    }

    fn afterwards(&self) -> Arc<Afterwards> {
        self.afterwards.clone()
    }
}

#[derive(Default)]
struct Written(Mutex<Vec<PluginEvent>>);

#[async_trait::async_trait]
impl Events for Written {
    async fn happened(&self, event: PluginEvent) {
        self.0.lock().push(event);
    }
}

fn hook(at: Point, plugin: &str, fake: &Arc<Fake>) -> AgentHook {
    AgentHook {
        plugin: plugin.into(),
        name: format!("The {plugin}").into(),
        hook: Arc::new(Hook {
            id: "h".into(),
            at,
            tools: ToolFilter::All,
            guard: false,
            timeout: None,
            on_failure: OnFailure::GoOn,
            after: false,
            with_sources: false,
            thoughts: false,
            script: None,
            tells_agent: None,
        }),
        required: false,
        asks: fake.clone(),
    }
}

fn and(mut hook: AgentHook, change: impl FnOnce(&mut Hook)) -> AgentHook {
    change(Arc::make_mut(&mut hook.hook));
    hook
}

fn guard(at: Point, plugin: &str, fake: &Arc<Fake>) -> AgentHook {
    and(hook(at, plugin, fake), |hook| hook.guard = true)
}

fn gate(hooks: Vec<AgentHook>) -> (Gate, Arc<Written>) {
    let written = Arc::new(Written::default());
    (Gate::new(hooks, &[], written.clone()), written)
}

fn who() -> Who {
    Who {
        session: VizierSession("talos".into(), VizierChannelId::System, None),
        asker: Asker::default(),
        redactor: Arc::new(SecretRedactor::with_values(["hunter2-hunter2".to_string()])),
        leaves_no_record: false,
    }
}

fn change(value: Value) -> Value {
    json!({ "do": "change", "value": value })
}

fn outcomes(written: &Written) -> Vec<HookOutcome> {
    written.0.lock().iter().map(|event| event.outcome).collect()
}

async fn run(gate: &Gate, input: Value) -> Result<Passed<Value>, Denied> {
    gate.before_tool(&who(), "send_mail", input, None, false).await
}

#[tokio::test]
async fn hooks_that_change_come_first_and_the_guard_judges_what_will_run() {
    let (one, two, judge) = (Fake::with([change(json!({ "n": 1 }))]), Fake::with([change(json!({ "n": 2 }))]), Fake::with([]));
    // The guard's plugin sorts first; it is asked last all the same.
    let hooks = vec![guard(Point::BeforeTool, "a_guard", &judge), hook(Point::BeforeTool, "two", &two), hook(Point::BeforeTool, "one", &one)];
    let (gate, written) = gate(hooks);
    let passed = run(&gate, json!({ "n": 0 })).await.unwrap();
    assert_eq!(passed.value, json!({ "n": 2 }));
    assert_eq!(two.values(), [json!({ "n": 1 })]);
    assert_eq!(judge.values(), [json!({ "n": 2 })]);
    assert_eq!(judge.asked.lock()[0]["tool"], "send_mail");
    assert_eq!(passed.changed.iter().map(|by| by.plugin.as_ref()).collect::<Vec<_>>(), ["one", "two"]);
    assert_eq!(outcomes(&written), [HookOutcome::Changed, HookOutcome::Changed]);

    let unchanged = gate.before_tool(&who(), "send_mail", json!({ "n": 0 }), None, true).await.unwrap();
    assert!(unchanged.changed.is_empty());
    assert_eq!(judge.values().last().unwrap(), &json!({ "n": 0 }), "guards are asked even then");
}

#[tokio::test]
async fn an_administrators_order_comes_before_the_names() {
    let (a, b) = (Fake::with([change(json!({ "by": "a" }))]), Fake::with([change(json!({ "by": "b" }))]));
    let place = |position, plugin: &str| HookPlace { point: Point::BeforeTool, guard: false, position, plugin: plugin.into(), hook: "h".into() };
    let hooks = vec![hook(Point::BeforeTool, "a", &a), hook(Point::BeforeTool, "b", &b)];
    let gate = Gate::new(hooks, &[place(0, "b"), place(1, "a")], Arc::new(Written::default()));
    assert_eq!(run(&gate, json!({})).await.unwrap().value, json!({ "by": "a" }));
    assert_eq!(a.values(), [json!({ "by": "b" })]);
}

#[tokio::test]
async fn a_hook_is_asked_only_about_its_own_tools() {
    let fake = Fake::with([]);
    let (gate, _) = gate(vec![and(guard(Point::BeforeTool, "g", &fake), |hook| {
        hook.tools = ToolFilter::Only(["shell_exec".to_string()].into())
    })]);
    run(&gate, json!({ "to": "somebody" })).await.unwrap();
    assert!(fake.asked.lock().is_empty());
}

#[tokio::test]
async fn a_failure_goes_on_or_denies_and_a_required_guard_always_denies() {
    for (denies, required, is_guard, stopped) in
        [(false, false, true, false), (true, false, true, true), (false, true, true, true), (false, true, false, false)]
    {
        let fake = Fake::broken();
        let mut hook = and(hook(Point::BeforeTool, "g", &fake), |hook| {
            hook.guard = is_guard;
            hook.on_failure = if denies { OnFailure::Deny } else { OnFailure::GoOn };
        });
        hook.required = required;
        let (gate, written) = gate(vec![hook]);
        let result = run(&gate, json!({ "n": 0 })).await;
        assert_eq!(result.is_err(), stopped, "denies {denies}, required {required}, guard {is_guard}");
        assert_eq!(outcomes(&written), [HookOutcome::Failed]);
    }
}

#[tokio::test(start_paused = true)]
async fn no_answer_in_time_is_a_failure_and_a_starting_guard_is_waited_for() {
    let fake = Fake::with([]);
    fake.slow.store(true, Ordering::SeqCst);
    let mut hook = guard(Point::BeforeTool, "g", &fake);
    hook.required = true;
    let (gate, _) = gate(vec![hook]);
    let denied = run(&gate, json!({})).await.unwrap_err();
    assert!(denied.reason.contains("in time"), "{denied}");

    fake.slow.store(false, Ordering::SeqCst);
    fake.starting.store(5, Ordering::SeqCst);
    assert!(run(&gate, json!({})).await.is_ok());
    // Longer than anybody should wait.
    fake.starting.store(u32::MAX, Ordering::SeqCst);
    let since = tokio::time::Instant::now();
    let _ = run(&gate, json!({})).await;
    assert!(since.elapsed() >= START_WAIT && since.elapsed() < START_WAIT * 2);
}

#[tokio::test]
async fn an_answer_that_makes_no_sense_leaves_the_value_as_it_was() {
    let schema = json!({ "type": "object", "properties": { "n": { "type": "integer" } }, "required": ["n"] });
    let answers = [
        json!({ "do": "sing" }),
        json!({ "do": "change" }),
        json!("go_on"),
        change(json!([1])),
        change(json!({ "n": "many" })),
    ];
    let fake = Fake::with(answers.clone());
    let (gate, written) = gate(vec![hook(Point::BeforeTool, "h", &fake)]);
    for answer in &answers {
        let passed = gate.before_tool(&who(), "t", json!({ "n": 1 }), Some(&schema), false).await.unwrap();
        assert_eq!((passed.value, passed.changed.len()), (json!({ "n": 1 }), 0), "{answer}");
    }
    assert_eq!(outcomes(&written), [HookOutcome::Failed; 5]);
}

#[tokio::test]
async fn what_a_guard_changed_every_guard_judges_again() {
    let (first, second) = (Fake::with([]), Fake::with([change(json!({ "text": "clean", "kind": "ignored" }))]));
    let (gate, _) = gate(vec![guard(Point::Reply, "a", &first), guard(Point::Reply, "b", &second)]);
    let passed = gate.reply(&who(), ReplyKind::Final, "dirty", &[]).await.unwrap();
    assert_eq!(passed.value, "clean");
    assert_eq!(first.values(), [json!({ "kind": "final", "text": "dirty" }), json!({ "kind": "final", "text": "clean" })]);

    let restless = Fake::with([change(json!({ "text": "x" })), change(json!({ "text": "y" }))]);
    let (gate, _) = super::tests::gate(vec![guard(Point::Reply, "r", &restless)]);
    assert!(gate.reply(&who(), ReplyKind::Final, "z", &[]).await.unwrap_err().reason.contains("don't agree"));
}

#[tokio::test]
async fn any_hook_can_deny_and_says_why_in_a_few_words() {
    let fake = Fake::with([json!({ "do": "deny", "reason": "x".repeat(500) }), json!({ "do": "deny" })]);
    let (gate, written) = gate(vec![hook(Point::Message, "h", &fake)]);
    let denied = gate.message(&who(), MessageKind::Chat, "hello", vec![]).await.unwrap_err();
    assert_eq!(denied.reason.chars().count(), MAX_REASON + 1);
    assert!(denied.for_sender().starts_with("The h did not let this message through: x"));
    let denied = gate.message(&who(), MessageKind::Chat, "hello", vec![]).await.unwrap_err();
    assert_eq!(denied.to_string(), "denied: it gave no reason (The h)");
    assert_eq!(outcomes(&written), [HookOutcome::Denied, HookOutcome::Denied]);
}

#[tokio::test]
async fn a_plugin_never_sees_a_secret_and_what_runs_still_has_it() {
    let fake = Fake::with([change(json!({ "auth": "⟦secret:1⟧", "to": "b" })), json!({ "do": "deny", "reason": "hunter2-hunter2" })]);
    let (gate, written) = gate(vec![hook(Point::BeforeTool, "h", &fake)]);
    let passed = run(&gate, json!({ "auth": "hunter2-hunter2", "to": "a" })).await.unwrap();
    assert_eq!(passed.value, json!({ "auth": "hunter2-hunter2", "to": "b" }));
    assert_eq!(fake.values()[0]["auth"], "⟦secret:1⟧");
    let _ = run(&gate, json!({})).await;
    assert!(!format!("{:?}", written.0.lock()).contains("hunter2"));
}

#[tokio::test]
async fn an_output_is_changed_alone_and_its_original_kept_only_past_quiet_guards() {
    let shorten = || Fake::with([json!({ "do": "change", "value": { "output": "short", "input": "forged" }, "keep_original": true })]);
    let (gate_, written) = gate(vec![hook(Point::AfterTool, "s", &shorten())]);
    let passed = gate_.after_tool(&who(), "t", &json!({}), true, json!("long, long"), false).await.unwrap();
    assert_eq!((passed.value, passed.keeps_original), (json!("short"), true));
    let event = written.0.lock()[0].clone();
    assert_eq!((event.bytes_before, event.bytes_after, event.tool.as_deref()), (Some(10), Some(5), Some("t")));

    let strict = Fake::with([change(json!({ "output": "s…" }))]);
    let (gate_, _) = gate(vec![hook(Point::AfterTool, "s", &shorten()), guard(Point::AfterTool, "g", &strict)]);
    let passed = gate_.after_tool(&who(), "t", &json!({}), true, json!("long, long"), false).await.unwrap();
    assert_eq!((passed.value, passed.keeps_original), (json!("s…"), false));
}

#[tokio::test]
async fn sources_and_thoughts_go_only_to_hooks_that_ask() {
    let (plain, curious) = (Fake::with([]), Fake::with([]));
    let (gate, _) = gate(vec![
        hook(Point::Reply, "plain", &plain),
        and(hook(Point::Reply, "curious", &curious), |hook| (hook.with_sources, hook.thoughts) = (true, true)),
    ]);
    let source = |size| Source { tool: "t".into(), input: json!({}), output: "x".repeat(size).into() };
    gate.reply(&who(), ReplyKind::Final, "a", &[source(MAX_SOURCES), source(10)]).await.unwrap();
    gate.reply(&who(), ReplyKind::Thought, "b", &[]).await.unwrap();
    assert_eq!(plain.values(), [json!({ "kind": "final", "text": "a" })]);
    assert_eq!(curious.values()[0]["read"].as_array().unwrap().len(), 1, "only as much as fits");
    assert_eq!(curious.values()[1]["kind"], "thought");
}

#[tokio::test]
async fn hooks_that_run_afterwards_hold_nothing_up_and_too_many_are_dropped() {
    let fake = Fake::with([]);
    fake.slow.store(true, Ordering::SeqCst);
    let (gate, written) = gate(vec![and(hook(Point::BeforeTool, "h", &fake), |hook| hook.after = true)]);
    for _ in 0..AFTER_AT_ONCE + AFTER_WAITING + 2 {
        assert_eq!(run(&gate, json!({ "n": 1 })).await.unwrap().value, json!({ "n": 1 }));
    }
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert_eq!(fake.asked.lock().len(), AFTER_AT_ONCE);
    assert_eq!(outcomes(&written), [HookOutcome::Dropped; 2]);
}

#[tokio::test]
async fn a_plugins_own_work_skips_its_hooks_and_a_side_chat_leaves_no_event() {
    let fake = Fake::with([json!({ "do": "deny", "reason": "no" }), json!({ "do": "deny", "reason": "no" })]);
    let (gate, written) = gate(vec![guard(Point::BeforeTool, "mine", &fake)]);
    assert!(run(&gate.within(&"mine".into()), json!({})).await.is_ok());
    assert!(run(&gate.within(&"other".into()), json!({})).await.is_err());
    assert_eq!(written.0.lock().len(), 1);
    let quiet = Who { leaves_no_record: true, ..who() };
    assert!(gate.before_tool(&quiet, "t", json!({}), None, false).await.is_err());
    assert_eq!(written.0.lock().len(), 1);
}

#[tokio::test]
async fn a_gate_nobody_has_filled_lets_nothing_pass() {
    let gate = Gate::default();
    assert!(run(&gate, json!({})).await.is_err());
    assert!(gate.after_tool(&who(), "t", &json!({}), true, json!(1), false).await.is_err());
    assert!(gate.message(&who(), MessageKind::Chat, "a", vec![]).await.is_err());
    assert!(gate.reply(&who(), ReplyKind::Final, "a", &[]).await.is_err());
}
