//! A list of steps in one call. Each names its control, which is looked for when the step is
//! reached, and passes the same checks and questions as a single action. The first one that
//! cannot be done ends the list, and the call fails with what was done and what was not.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

use serde::Deserialize;
use serde_json::json;

use super::{
    Companion, Running,
    find::{self, Found, Wanted},
    outline::{self, Counted, Ref},
    platform::{Control, Do, Handle, Node, Reading},
    rules::{self, Effect, Keys, What},
    session::{Item, Known},
    tools::{Act, Loan, View, clip, combos, fail, interrupted, pressed, typed},
};
use crate::browser::tools::{Done, Fail};

const MAX_STEPS: usize = 30;

/// Said when a list cannot be read, so the next one can be right.
pub const SHAPE: &str = r#"a step is {"do": "fill", "on": "Name", "text": "Ann", "effect": "none"}: do and effect, on or ref, and text or keys where the action takes them"#;

#[derive(Debug, Deserialize)]
pub struct StepsArgs {
    item: Option<String>,
    why: Option<String>,
    steps: Vec<StepArgs>,
}

#[derive(Debug, Deserialize)]
struct StepArgs {
    #[serde(rename = "do")]
    action: String,
    /// The aliases are what models write when they have not seen the fields.
    #[serde(alias = "name", alias = "control", alias = "target")]
    on: Option<String>,
    #[serde(rename = "ref")]
    reference: Option<String>,
    kind: Option<String>,
    #[serde(rename = "in")]
    within: Option<String>,
    text: Option<String>,
    keys: Option<Keys>,
    effect: Option<Effect>,
    harmless: Option<String>,
}

/// A step that was checked before the first one runs.
struct Step {
    what: What,
    effect: Effect,
    args: StepArgs,
}

impl Step {
    fn check(args: StepArgs) -> Result<Self, Fail> {
        let bad = |why: String| Fail::new("unsupported", why);
        let what = rules::what(&args.action).map_err(bad)?;
        let named = args.reference.is_some() || args.on.as_deref().is_some_and(|on| !on.trim().is_empty());
        if !named && !matches!(what, What::Type | What::Keys) {
            return Err(bad("it needs \"on\", the name of a control, or \"ref\"".into()));
        }
        if args.text.is_none() && matches!(what, What::Type | What::Do(Do::SetText)) {
            return Err(bad("it needs text".into()));
        }
        match (what, &args.keys) {
            (What::Keys, None) => return Err(bad("it needs keys".into())),
            (What::Keys, Some(keys)) => {
                combos(keys)?;
            }
            _ => {}
        }
        // Text set in the background goes nowhere by itself, so leaving this out hides nothing.
        let effect = match args.effect {
            Some(effect) => effect,
            None if what == What::Do(Do::SetText) => Effect::None,
            None => return Err(bad("it needs effect: none, sends or deletes".into())),
        };
        Ok(Self { what, effect, args })
    }

    /// The state of a switch or a choice, and a text that is not the one that was asked for.
    fn came_out(&self, now: &Node) -> Option<String> {
        if now.password {
            return None;
        }
        match self.what {
            What::Do(Do::SetText) => now.value.clone().filter(|v| Some(v) != self.args.text.as_ref()).map(|v| clip(&v, 200)),
            _ => now.states.iter().find(|s| matches!(**s, "on" | "off" | "partly on" | "selected")).map(|s| s.to_string()),
        }
    }

    fn harmless(&self) -> bool {
        self.args.harmless.as_deref().is_some_and(|h| !h.trim().is_empty())
    }

    /// The step in the agent's own words.
    fn says(&self) -> String {
        let on = match (&self.args.on, &self.args.reference) {
            (_, Some(reference)) => Some(reference.clone()),
            (Some(on), None) => Some(format!("{:?}", clip(on, 80))),
            _ => None,
        };
        let mut out = self.args.action.trim().to_owned();
        if let (What::Keys, Some(keys)) = (self.what, &self.args.keys) {
            out.push_str(&format!(" {}", clip(&keys.text(), 80)));
        }
        match (self.what, on) {
            (What::Keys | What::Type, Some(on)) => out.push_str(&format!(" in {on}")),
            (_, Some(on)) => out.push_str(&format!(" {on}")),
            _ => {}
        }
        out
    }
}

/// How one step went.
struct Did {
    /// `None` when there was nothing to do.
    view: Option<View>,
    /// The window it was done in.
    window: Handle,
    /// The control an action was done to.
    control: Option<Control>,
    borrowed: bool,
    typed_into: Option<String>,
}

fn numbered(steps: &[Step], from: usize) -> String {
    steps.iter().enumerate().map(|(i, s)| format!("{} {}", from + i + 1, s.says())).collect::<Vec<_>>().join("; ")
}

/// What a list had done when it ended at step `at`.
fn so_far(steps: &[Step], at: usize, unsure: bool) -> String {
    let mut out = match at {
        0 => "Done: nothing.".to_owned(),
        _ => format!("Done: {}.", numbered(&steps[..at], 0)),
    };
    if unsure {
        out.push_str(&format!(" May have been done: {}.", numbered(&steps[at..=at], at)));
    }
    let left = if unsure { at + 1 } else { at };
    if left < steps.len() {
        out.push_str(&format!(" Not run: {}.", numbered(&steps[left..], left)));
    }
    out
}

impl Companion {
    pub(super) async fn steps(self: &Arc<Self>, run: &Arc<Running>, args: StepsArgs) -> Result<Done, Fail> {
        self.may_act()?;
        if args.steps.is_empty() || args.steps.len() > MAX_STEPS {
            return Err(Fail::new("unsupported", format!("bad input: steps takes 1 to {MAX_STEPS} steps; nothing was done")));
        }
        let mut steps = vec![];
        for (i, step) in args.steps.into_iter().enumerate() {
            let step = Step::check(step)
                .map_err(|e| Fail::new(&e.code, format!("bad input: step {}: {}; nothing was done; {SHAPE}", i + 1, e.message)))?;
            steps.push(step);
        }
        if steps.iter().any(|s| matches!(s.what, What::Type | What::Keys)) {
            self.may_borrow()?;
        }

        let _turn = self.turn.lock().await;
        self.check_open(run)?;
        let item = match &args.item {
            Some(id) => self.chosen(Some(id))?,
            // A ref says which window as well as its id does.
            None => match steps.iter().find_map(|s| s.args.reference.as_ref()) {
                Some(reference) => Some(self.item_of(&self.with(|s| s.known(reference))??)?),
                None => self.chosen(None)?,
            },
        }
        .ok_or_else(|| Fail::new("unsupported", "bad input: several windows are shared; name one as item"))?;
        let why = args.why.unwrap_or_default();

        let mut first: Option<View> = None;
        let mut last: Option<Reading> = None;
        let mut settled = true;
        let mut told = vec![];
        for (i, step) in steps.iter().enumerate() {
            run.begun.store(false, Ordering::SeqCst);
            let did = match self.step(run, &item, step, &why).await {
                Ok(did) => did,
                Err(e) => {
                    self.let_go([&last]).await;
                    return Err(self.ended(run, &steps, i, first, e).await);
                }
            };
            let mut line = json!({ "step": i + 1, "did": step.says() });
            if did.borrowed {
                line["borrowed"] = json!(true);
            }
            if let Some(into) = did.typed_into {
                line["typed_into"] = json!(into);
            }
            if let Some(view) = did.view {
                let (after, steady) = match self.settle(run, did.window, view.reading.as_ref()).await {
                    Ok(settled) => settled,
                    Err(e) => return Err(self.ended(run, &steps, i + 1, first, e).await),
                };
                // A later step may close the dialog this is in, and then nothing else says how it came out.
                if let Some(control) = did.control
                    && let Some(now) = self.on_desktop(move |d| d.again(&control).ok()).await?
                    && let Some(now) = step.came_out(&now)
                {
                    line["now"] = json!(now);
                }
                self.let_go([&last]).await;
                (last, settled) = (after, steady);
                match first {
                    None => first = Some(view),
                    Some(_) => self.let_go([&view.reading]).await,
                }
            } else {
                line["note"] = json!("it already was");
            }
            told.push(line);
        }
        // The answer of a cancelled call is thrown away, so the next one tells of these.
        if run.is_cancelled() {
            let e = Fail::new("cancelled", "this call was cancelled");
            return Err(self.ended(run, &steps, steps.len(), first, e).await);
        }

        let mut result = json!({ "steps": told });
        match &first {
            Some(first) => {
                self.changes(first, last.as_ref()).await?.write(&mut result, settled);
                self.let_go([&first.reading, &last]).await;
            }
            None => result["changes"] = json!(""),
        }
        Ok(Done { result, blobs: vec![] })
    }

    /// Everything since the first step, in the window it began in.
    async fn changes(&self, first: &View, last: Option<&Reading>) -> Result<super::tools::Told, Fail> {
        let window = |r: Option<&Reading>| r.and_then(|r| r.nodes.first()).map(|n| n.control.window);
        if last.is_some() && window(last) == window(first.reading.as_ref()) {
            return self.told(first, last).await;
        }
        let now = match window(first.reading.as_ref()) {
            Some(window) => self.read(window).await?,
            None => None,
        };
        let told = self.told(first, now.as_ref()).await;
        self.let_go([&now]).await;
        told
    }

    /// The error of a list that ended at step `at`, which is `steps.len()` when all were done.
    async fn ended(&self, run: &Running, steps: &[Step], at: usize, first: Option<View>, e: Fail) -> Fail {
        let unsure = at < steps.len() && run.begun.load(Ordering::SeqCst);
        let so_far = so_far(steps, at, unsure);
        if run.is_cancelled() {
            let _ = self.with(|s| s.cut_off = Some(format!("Your last list was cancelled. {so_far}")));
            return Fail::new("cancelled", so_far);
        }
        let mut message = match steps.get(at) {
            Some(step) => format!("step {} ({}): {}\n{so_far}", at + 1, step.says(), e.message),
            None => format!("{}\n{so_far}", e.message),
        };
        // Once it is stopped or no longer shared, nothing more is read.
        if !matches!(e.code.as_str(), "stopped" | "ended" | "not_shared")
            && let Some(first) = first
        {
            if let Ok(told) = self.changes(&first, None).await
                && let Some(changes) = told.changes.filter(|c| !c.is_empty())
            {
                message.push_str(&format!("\nChanges so far:\n{changes}"));
            }
            self.let_go([&first.reading]).await;
        }
        Fail::new(&e.code, message)
    }

    async fn step(self: &Arc<Self>, run: &Arc<Running>, item: &Item, step: &Step, why: &str) -> Result<Did, Fail> {
        self.check_open(run)?;
        if run.left().is_zero() {
            return Err(Fail::new("waiting", "the time for one list is over; do the rest in another"));
        }
        let args = &step.args;
        let wanted = args.reference.is_some() || args.on.is_some();
        let known = if wanted { Some(self.wait_for(run, item, step).await?) } else { None };
        match (step.what, known) {
            (What::Do(_) | What::Turn(_), Some(known)) => {
                let act = Act {
                    reference: args.reference.clone(),
                    text: args.text.clone(),
                    harmless: step.harmless(),
                    ..Act::new(step.what, known, step.effect)?
                };
                let acted = self.perform(run, act).await?;
                let (window, control) = (acted.control.window, Some(acted.control));
                Ok(Did { view: acted.view, window, control, borrowed: acted.borrowed, typed_into: None })
            }
            (_, known) => self.send(run, item, step, known, why).await,
        }
    }

    /// Types text or presses keys, in the control the step names or in what has the keyboard.
    async fn send(self: &Arc<Self>, run: &Arc<Running>, item: &Item, step: &Step, on: Option<Known>, why: &str) -> Result<Did, Fail> {
        let able = self.on_desktop(|d| d.can().borrow).await?;
        if !able.is_yes() {
            return Err(Fail::new("not_allowed", able.reason()));
        }
        if on.as_ref().is_some_and(|k| k.password) {
            return Err(Fail::new("password", "that is a password field; ask the person to type it"));
        }
        let (effect, harmless) = (step.effect, step.harmless());
        let text = step.args.text.clone().unwrap_or_default();
        let keys = step.args.keys.as_ref().filter(|_| step.what == What::Keys);
        let (asked, word, about, sent) = match keys {
            Some(keys) => {
                let combos = combos(keys)?;
                let named = on.as_ref().map(|k| (k.control.role.as_str(), k.control.name.as_str()));
                let asked = rules::before_sequence(effect, &combos, harmless, cfg!(target_os = "macos"), named);
                (asked, "keys", keys.text(), Some(pressed(&combos)))
            }
            None => (rules::before_typing(effect, &text, harmless), "type", text.clone(), None),
        };
        self.consent(run, false, "", "").await?;
        self.consent(run, true, &item.title, why).await?;
        self.may_do(run, asked, word, &about, &item.title, why).await?;

        let item = self.visible(item).await?;
        let owner = match (&on, item.handle) {
            (Some(known), _) => self.item_of(known)?,
            (None, Handle::Screen) => {
                let front = self.on_screen_now().await?.into_iter().next();
                self.owner(front.ok_or_else(|| Fail::new("not_visible", "no window is open"))?.handle).await?
            }
            (None, _) => item,
        };
        let view = self.view(&owner).await?;
        let sheet = view.reading.as_ref().is_some_and(|r| outline::active_cell(&r.nodes).is_some());
        let loan = Loan {
            handle: owner.handle,
            item: owner.id.clone(),
            focus: on,
            sure: false,
            events: sent.unwrap_or_else(|| typed(&text, sheet)),
            clear: vec![],
        };
        let lent = self.borrow(run, loan).await?.map_err(|e| match e.code.as_str() {
            "cannot_act" => Fail::new("cannot_act", "that control did not take the keyboard; press it first, then send this without a control"),
            _ => e,
        })?;
        if lent.word == "interrupted" {
            return Err(interrupted());
        }
        Ok(Did { view: Some(view), window: owner.handle, control: None, borrowed: true, typed_into: lent.typed_into })
    }

    /// The control a step is about, waiting a moment for it to be there and enabled: the step
    /// before may just have opened it. Two that fit are told at once, since waiting won't choose.
    async fn wait_for(&self, run: &Running, item: &Item, step: &Step) -> Result<Known, Fail> {
        let until = Instant::now() + (self.pace * 200).min(run.left());
        let usable = |node: &Node| step.what == What::Do(Do::ScrollTo) || node.password || !node.states.contains(&"disabled");
        loop {
            self.check_open(run)?;
            let late = Instant::now() >= until;
            let missing = match &step.args.reference {
                Some(reference) => {
                    let known = self.with(|s| s.known(reference))??;
                    if known.item != item.id && item.handle != Handle::Screen {
                        return Err(Fail::new("unsupported", format!("{reference} is in another window than this list")));
                    }
                    let node = self.current(&known).await?;
                    if usable(&node) {
                        return Ok(Known { control: node.control, ..known });
                    }
                    Fail::new("disabled", "that control is disabled")
                }
                None => match self.look_for(item, step, late, &usable).await? {
                    Ok(known) => return Ok(known),
                    Err(missing) => missing,
                },
            };
            if late {
                return Err(missing);
            }
            tokio::time::sleep(self.pace * 10).await;
        }
    }

    /// One look for a control by name. The inner error is worth another look; `tell` gives the
    /// controls it names refs, which is only wanted the last time.
    async fn look_for(&self, item: &Item, step: &Step, tell: bool, usable: &impl Fn(&Node) -> bool) -> Result<Result<Known, Fail>, Fail> {
        let item = self.visible(item).await?;
        let handle = item.handle;
        let reading = match self.on_desktop(move |d| d.read(handle, None, outline::MAX_READ)).await? {
            Ok(reading) => reading,
            Err(e) => return Ok(Err(fail(e))),
        };
        let owner = match reading.nodes.first() {
            Some(node) if handle == Handle::Screen => self.owner(node.control.window).await?,
            _ => item,
        };
        let args = &step.args;
        let wanted = Wanted {
            name: args.on.as_deref().unwrap_or_default(),
            kind: args.kind.as_deref(),
            within: args.within.as_deref(),
            action: match step.what {
                What::Do(action) => Some(action),
                What::Turn(_) => Some(Do::Toggle),
                What::Type => Some(Do::SetText),
                What::Keys => None,
            },
        };
        let out = match find::find(&reading.nodes, wanted) {
            Found::One(node) if usable(node) => {
                let (control, password) = (node.control.clone(), node.password);
                let only_one = Counted::of(&reading, true).only_one(&control);
                let others = reading.nodes.iter().filter(|n| n.control.id != control.id).cloned().collect();
                self.let_go([&Some(Reading { nodes: others, truncated: false })]).await;
                return Ok(Ok(Known { item: owner.id, control, password, cannot_act: false, only_one }));
            }
            Found::One(node) => Ok(Err(Fail::new("disabled", format!("{} is disabled", outline::describe(node))))),
            Found::Several(nodes) => {
                let shown = &nodes[..nodes.len().min(find::MAX_CANDIDATES)];
                let named = self.name(&owner, &reading, shown)?;
                let message = format!("{} controls have that name: {named}. Use a ref, or narrow it with kind or in", nodes.len());
                Err(Fail::new("ambiguous", message))
            }
            Found::Nothing(similar) => {
                let mut message = "no control has that name".to_owned();
                if tell && !similar.is_empty() {
                    message.push_str(&format!(". Similar: {}", self.name(&owner, &reading, &similar)?));
                }
                // Not taken for one: in a spreadsheet it could be a cell.
                if let Some(on) = step.args.on.as_deref().map(str::trim)
                    && on.strip_prefix('c').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                {
                    message.push_str(&format!(". To use the ref {on}, write \"ref\": \"{on}\" instead of \"on\""));
                }
                Ok(Err(Fail::new("not_found", message)))
            }
        };
        self.let_go([&Some(reading)]).await;
        out
    }

    /// Gives these controls refs and lists them.
    fn name(&self, owner: &Item, reading: &Reading, nodes: &[&Node]) -> Result<String, Fail> {
        let counted = Counted::of(reading, true);
        self.with(|s| {
            let mut refs = vec![];
            let mut next = s.next_ref;
            let mut named = vec![];
            for node in nodes {
                let reference = format!("c{next}");
                next += 1;
                named.push(format!("{:?} ({reference} {})", clip(&node.control.name, 80), node.control.role));
                refs.push(Ref {
                    reference,
                    control: node.control.clone(),
                    password: node.password,
                    only_one: counted.only_one(&node.control),
                });
            }
            s.remember(&owner.id, refs, next);
            named.join(", ")
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn step(args: Value) -> Result<Step, Fail> {
        Step::check(serde_json::from_value(args).unwrap())
    }

    #[test]
    fn a_step_is_checked_before_anything_runs() {
        for bad in [
            json!({ "do": "press", "effect": "none" }),
            json!({ "do": "press", "on": " ", "effect": "none" }),
            json!({ "do": "set_text", "on": "Name", "effect": "none" }),
            json!({ "do": "type", "effect": "none" }),
            json!({ "do": "keys", "effect": "none" }),
            json!({ "do": "keys", "keys": [], "effect": "none" }),
            json!({ "do": "explode", "on": "Name", "effect": "none" }),
        ] {
            assert_eq!(step(bad.clone()).err().unwrap().code, "unsupported", "{bad}");
        }
        assert!(step(json!({ "do": "keys", "keys": "Tab", "effect": "none" })).is_ok());
    }

    #[test]
    fn what_was_done_and_what_was_not_is_told() {
        let steps: Vec<Step> = ["Name", "Email", "Save"]
            .iter()
            .map(|on| step(json!({ "do": "press", "on": on, "effect": "none" })).unwrap())
            .collect();
        assert_eq!(so_far(&steps, 0, false), "Done: nothing. Not run: 1 press \"Name\"; 2 press \"Email\"; 3 press \"Save\".");
        assert_eq!(so_far(&steps, 1, true), "Done: 1 press \"Name\". May have been done: 2 press \"Email\". Not run: 3 press \"Save\".");
        assert_eq!(so_far(&steps, 3, false), "Done: 1 press \"Name\"; 2 press \"Email\"; 3 press \"Save\".");
    }
}
