//! The computer tools: their inputs, and what each does on the person's desktop. Every rule
//! about what may be done is checked here, on the way to the system.

use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Companion, Running, changes, outline,
    platform::{Ability, Button, Control, Desktop, Do, Handle, Input, Key, Node, Picture, Reading, Rect, Trouble, geometry},
    rules::{self, Combo, Effect, Keys, What},
    session::{Answer, Consent, Item, Known, Mark, QuestionKind, Shot},
};
use crate::browser::tools::{Blob, Done, Fail, input};

/// How long a call waits for the person.
pub const PATIENCE: Duration = Duration::from_secs(9 * 60 + 50);
/// The longest side of a picture the model gets.
const PICTURE_SIDE: u32 = 1568;
/// The server refuses a message with a longer note (`CLIENT_CONTEXT_MAX_BYTES`).
const MAX_NOTE: usize = 512;
/// How much of a window's title a note gives.
const NOTE_TITLE: usize = 80;

#[derive(Debug, Default, Deserialize)]
struct LookArgs {
    item: Option<String>,
    within: Option<String>,
    max_chars: Option<usize>,
    #[serde(default)]
    picture: bool,
}

#[derive(Debug, Deserialize)]
struct PointArgs {
    #[serde(rename = "ref")]
    reference: String,
    label: String,
}

#[derive(Debug, Deserialize)]
struct ActArgs {
    #[serde(rename = "ref")]
    reference: String,
    #[serde(rename = "do")]
    action: String,
    text: Option<String>,
    effect: Effect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Real {
    #[serde(alias = "press", alias = "activate", alias = "tap", alias = "open", alias = "select", alias = "choose", alias = "pick", alias = "toggle", alias = "switch")]
    Click,
    DoubleClick,
    RightClick,
    MiddleClick,
    Drag,
    Scroll,
    #[serde(alias = "set_text", alias = "fill", alias = "write", alias = "enter_text")]
    Type,
    Keys,
}

#[derive(Debug, Deserialize)]
struct InputArgs {
    item: String,
    #[serde(rename = "do")]
    action: Real,
    #[serde(rename = "ref")]
    reference: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    to_x: Option<f64>,
    to_y: Option<f64>,
    /// scroll: steps down, or up when negative.
    steps: Option<i32>,
    /// scroll: steps right, or left when negative.
    steps_right: Option<i32>,
    text: Option<String>,
    keys: Option<Keys>,
    why: String,
    harmless: Option<String>,
    effect: Effect,
}

#[derive(Debug, Deserialize)]
struct StepArgs {
    #[serde(rename = "ref")]
    reference: Option<String>,
    step: String,
}

#[derive(Debug, Deserialize)]
struct WaitArgs {
    #[serde(rename = "ref")]
    reference: Option<String>,
    text: Option<String>,
    timeout_ms: Option<u64>,
}

pub(super) fn clip(text: &str, limit: usize) -> String {
    crate::browser::outline::clip(text, limit)
}

pub fn fail(trouble: Trouble) -> Fail {
    match trouble {
        Trouble::Gone => Fail::new("stale_ref", "that control or window is gone or is not what you read; look again"),
        Trouble::CannotAct => Fail::new(
            "cannot_act",
            "the program does not offer this action; use computer_input if you have it, or computer_ask_step",
        ),
        Trouble::WrongWindow => {
            Fail::new("wrong_window", "another window is under the pointer or has the keyboard; nothing more was sent")
        }
        Trouble::NotAllowed(why) => Fail::new("not_allowed", why),
        Trouble::Failed(why) => Fail::new("failed", why),
    }
}

/// Makes a picture small enough for the model and encodes it.
pub fn encode(picture: Picture) -> Result<(Vec<u8>, u32, u32), Fail> {
    let bad = |e: &dyn std::fmt::Display| Fail::new("failed", format!("the picture could not be made: {e}"));
    let image = image::RgbaImage::from_raw(picture.width, picture.height, picture.rgba).ok_or_else(|| bad(&"wrong size"))?;
    let image = image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(image).to_rgb8());
    let image = if picture.width.max(picture.height) > PICTURE_SIDE {
        image.resize(PICTURE_SIDE, PICTURE_SIDE, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let mut png = std::io::Cursor::new(vec![]);
    image.write_to(&mut png, image::ImageFormat::Png).map_err(|e| bad(&e))?;
    Ok((png.into_inner(), image.width(), image.height()))
}

/// A small JPEG of a window for the list the person chooses from.
pub(super) fn thumbnail(picture: Picture) -> Option<String> {
    let image = image::RgbaImage::from_raw(picture.width, picture.height, picture.rgba)?;
    let image = image::DynamicImage::ImageRgba8(image).thumbnail(360, 240).to_rgb8();
    let mut jpeg = std::io::Cursor::new(vec![]);
    image.write_to(&mut jpeg, image::ImageFormat::Jpeg).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg.into_inner())))
}

/// The control as it is now, if it still is what the agent read.
fn same(desktop: &dyn Desktop, control: &Control) -> Result<Node, Fail> {
    let now = desktop.again(control).map_err(fail)?;
    if now.control.role != control.role || now.control.name != control.name {
        return Err(fail(Trouble::Gone));
    }
    Ok(now)
}

/// The same, or the control the program has since drawn in its place: the only one of its kind and
/// name in its window, both when it was read and now. Two would leave a choice, so then it is gone.
fn find_again(desktop: &dyn Desktop, known: &Known) -> Result<Node, Fail> {
    let gone = match same(desktop, &known.control) {
        Err(e) if known.only_one && e.code == "stale_ref" => e,
        other => return other,
    };
    let reading = desktop.read(known.control.window, None, outline::MAX_READ).map_err(|_| gone.clone())?;
    let mut alike: Vec<&Node> =
        reading.nodes.iter().filter(|n| n.control.role == known.control.role && n.control.name == known.control.name).collect();
    let found = alike.pop().filter(|_| alike.is_empty() && !reading.truncated).cloned();
    let others = reading.nodes.iter().map(|n| n.control.id).filter(|id| found.as_ref().is_none_or(|f| f.control.id != *id)).collect();
    desktop.let_go(others);
    found.ok_or(gone)
}

/// A click on a switch or a row is what the program calls toggle or select.
fn as_offered(action: Do, node: &Node) -> Do {
    let offers = |action: &Do| node.actions.contains(action);
    if action != Do::Press || offers(&Do::Press) {
        return action;
    }
    [Do::Toggle, Do::Select, Do::Expand].into_iter().find(offers).unwrap_or(action)
}

/// Whether anything a person would notice differs.
fn differs(before: &Node, after: &Node) -> bool {
    before.value != after.value || before.states != after.states || before.control.name != after.control.name
}

/// A table without the empty cells at the end of its rows. Enter must come right after a value: on
/// an empty cell Google Sheets starts editing it, and the next row would land there.
fn rows(text: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let last = lines.pop().unwrap_or_default();
    let mut out: String = lines.iter().flat_map(|line| [line.trim_end_matches('\t'), "\n"]).collect();
    out.push_str(last);
    out
}

/// How a borrowed step went, and which control had the keyboard as the agent reads it.
pub(super) struct Lent {
    pub word: &'static str,
    pub typed_into: Option<String>,
    pub keyboard_now: Option<String>,
}

/// What the mouse and keyboard are borrowed for.
pub(super) struct Loan {
    pub handle: Handle,
    /// The shared item it belongs to.
    pub item: String,
    /// The control the keys are for.
    pub focus: Option<Known>,
    /// Nothing is typed unless that control really got the keyboard.
    pub sure: bool,
    pub events: Vec<Input>,
    /// Places the island must not cover.
    pub clear: Vec<(i32, i32)>,
}

/// One action on a control.
pub(super) struct Act {
    pub known: Known,
    /// What the agent called it by.
    pub reference: Option<String>,
    pub action: Do,
    /// Only make it so: nothing when the control is already on, or off.
    pub turn: Option<bool>,
    pub text: Option<String>,
    pub effect: Effect,
    /// The agent said why a line break sends nothing.
    pub harmless: bool,
}

impl Act {
    pub fn new(what: What, known: Known, effect: Effect) -> Result<Self, Fail> {
        let (action, turn) = match what {
            What::Do(action) => (action, None),
            What::Turn(on) => (Do::Toggle, Some(on)),
            What::Type | What::Keys => {
                return Err(Fail::new("unsupported", "bad input: type and keys are steps of computer_do or computer_input"));
            }
        };
        Ok(Self { known, reference: None, action, turn, text: None, effect, harmless: false })
    }
}

/// How a window was just before a step.
pub(super) struct View {
    pub item: Item,
    pub reading: Option<Reading>,
    /// The window in front, when the entire screen is shared.
    front: Option<Handle>,
}

/// An action that was done.
pub(super) struct Acted {
    pub control: Control,
    /// The control before it.
    pub node: Node,
    /// `None` when there was nothing to do.
    pub view: Option<View>,
    pub borrowed: bool,
}

/// How the window came out.
pub(super) struct Told {
    pub changed: bool,
    /// `None` when the window cannot be read.
    pub changes: Option<String>,
}

impl Told {
    pub fn write(self, result: &mut Value, settled: bool) {
        if let Some(changes) = self.changes {
            result["changes"] = json!(changes);
        }
        if !settled {
            result["settled"] = json!(false);
        }
    }
}

/// Whether what has the keyboard now is this control. A system may name it by another id.
fn has_keyboard(desktop: &dyn Desktop, now: &Control, control: &Control) -> bool {
    now.id == control.id
        || now.role == control.role
            && now.name == control.name
            && desktop.again(control).is_ok_and(|node| node.states.contains(&"focused"))
}

pub(super) fn interrupted() -> Fail {
    Fail::new("interrupted", "the person used the mouse or keyboard, so it was given back and nothing more was sent")
}

fn cancelled() -> Fail {
    Fail::new("cancelled", "this call was cancelled")
}

fn click(button: Button) -> [Input; 2] {
    [Input::Button { button, down: true }, Input::Button { button, down: false }]
}

/// Text as it is typed. `sheet`: into a spreadsheet.
pub(super) fn typed(text: &str, sheet: bool) -> Vec<Input> {
    let text = text.replace("\r\n", "\n");
    let text = if sheet { rows(&text) } else { text };
    let mut out = vec![];
    // In short pieces, so the person can take over in the middle of a long text.
    // Tabs and line breaks are keys: as characters a spreadsheet keeps them in one cell.
    for part in text.split_inclusive(['\n', '\t']) {
        let chars: Vec<char> = part.trim_end_matches(['\n', '\t']).chars().collect();
        out.extend(chars.chunks(8).map(|c| Input::Text(c.iter().collect())));
        let key = match part.chars().last() {
            // An empty row: Enter would open its cell instead of moving on.
            Some('\n') if sheet && part == "\n" => Key::Down,
            Some('\n') => Key::Enter,
            Some('\t') => Key::Tab,
            _ => continue,
        };
        out.push(Input::Key { key, down: true });
        out.push(Input::Key { key, down: false });
    }
    out
}

pub(super) fn pressed(combos: &[Combo]) -> Vec<Input> {
    let mut out = vec![];
    for combo in combos {
        out.extend(combo.hold.iter().map(|key| Input::Key { key: *key, down: true }));
        out.push(Input::Key { key: combo.press, down: true });
        out.push(Input::Key { key: combo.press, down: false });
        out.extend(combo.hold.iter().rev().map(|key| Input::Key { key: *key, down: false }));
    }
    out
}

/// The keys the agent named. One that would leave the window refuses them all.
pub(super) fn combos(keys: &Keys) -> Result<Vec<Combo>, Fail> {
    let combos = keys.combos().map_err(|e| Fail::new("unsupported", format!("bad input: {e}")))?;
    if combos.iter().any(|c| rules::leaves_the_window(c, cfg!(target_os = "macos"))) {
        return Err(Fail::new("not_allowed", format!("{} belongs to the system and would leave the shared window", keys.text())));
    }
    Ok(combos)
}

/// What one step presses, moves and types, in order. `sheet`: it goes into a spreadsheet.
fn events(args: &InputArgs, from: Option<(i32, i32)>, to: Option<(i32, i32)>, sheet: bool) -> Result<Vec<Input>, Fail> {
    let need = |what: &str| Fail::new("unsupported", format!("bad input: {what} is missing"));
    let there = || from.map(|(x, y)| Input::Move { x, y }).ok_or_else(|| need("a ref, or x and y,"));
    let mut out = vec![];
    match args.action {
        Real::Click => {
            out.push(there()?);
            out.extend(click(Button::Left));
        }
        Real::DoubleClick => {
            out.push(there()?);
            out.extend(click(Button::Left));
            out.extend(click(Button::Left));
        }
        Real::RightClick => {
            out.push(there()?);
            out.extend(click(Button::Right));
        }
        Real::MiddleClick => {
            out.push(there()?);
            out.extend(click(Button::Middle));
        }
        Real::Drag => {
            let (x0, y0) = from.ok_or_else(|| need("a ref, or x and y,"))?;
            let (x1, y1) = to.ok_or_else(|| need("to_x and to_y"))?;
            out.push(Input::Move { x: x0, y: y0 });
            out.push(Input::Button { button: Button::Left, down: true });
            // Programs notice a drag by the moves in between.
            for i in 1..=10 {
                out.push(Input::Move { x: x0 + (x1 - x0) * i / 10, y: y0 + (y1 - y0) * i / 10 });
            }
            out.push(Input::Button { button: Button::Left, down: false });
        }
        Real::Scroll => {
            out.push(there()?);
            if args.steps.is_none() && args.steps_right.is_none() {
                return Err(need("steps or steps_right"));
            }
            for (steps, sideways) in [(args.steps, false), (args.steps_right, true)] {
                let steps = steps.unwrap_or(0).clamp(-30, 30);
                out.extend((0..steps.abs()).map(|_| Input::Scroll { steps: steps.signum(), sideways }));
            }
        }
        Real::Type => {
            if from.is_some() {
                out.push(there()?);
                out.extend(click(Button::Left));
            }
            out.extend(typed(args.text.as_deref().ok_or_else(|| need("text"))?, sheet));
        }
        Real::Keys => out.extend(pressed(&combos(args.keys.as_ref().ok_or_else(|| need("keys"))?)?)),
    }
    Ok(out)
}

impl Companion {
    /// Runs one tool for the conversation in the island. `id` is the server's, to cancel it by.
    pub async fn call(self: &Arc<Self>, id: &str, tool: &str, args: &Value) -> Result<Done, Fail> {
        let run = Arc::new(Running::new(self.patience));
        super::held(&self.running).insert(id.to_owned(), run.clone());
        let cut_off = self.with(|s| s.cut_off.take()).unwrap_or(None);
        let result = self.run(&run, tool, args).await;
        super::held(&self.running).retain(|_, other| !Arc::ptr_eq(other, &run));

        let Some(cut_off) = cut_off else { return result };
        if run.is_cancelled() {
            // Nobody reads this answer, so the next call says it.
            let _ = self.with(|s| {
                s.cut_off.get_or_insert(cut_off);
            });
            return result;
        }
        match result {
            Ok(mut done) => {
                done.result["cut_off"] = json!(cut_off);
                Ok(done)
            }
            Err(e) => Err(Fail::new(&e.code, format!("{}\n{cut_off}", e.message))),
        }
    }

    async fn run(self: &Arc<Self>, run: &Arc<Running>, tool: &str, args: &Value) -> Result<Done, Fail> {
        self.check_open(run)?;
        match tool {
            "look" => self.look(input(args)?).await,
            "point" => self.point(input(args)?).await,
            "act" => self.act(run, input(args)?).await,
            "do" => {
                let list = input(args).map_err(|e| Fail::new(&e.code, format!("{}; nothing was done; {}", e.message, super::steps::SHAPE)))?;
                self.steps(run, list).await
            }
            "input" => self.input(run, input(args)?).await,
            "ask_step" => self.ask_step(run, input(args)?).await,
            "wait" => self.wait(run, input(args)?).await,
            _ => Err(Fail::new("unsupported", format!("there is no computer tool called {tool}"))),
        }
    }

    pub(super) fn check_open(&self, run: &Running) -> Result<(), Fail> {
        self.with(|s| if s.halted { Err(Fail::new("stopped", "the person pressed Stop; end your turn")) } else { Ok(()) })??;
        if run.is_cancelled() { Err(cancelled()) } else { Ok(()) }
    }

    /// One call on the desktop, off the async threads.
    pub(super) async fn on_desktop<T: Send + 'static>(&self, f: impl FnOnce(&dyn Desktop) -> T + Send + 'static) -> Result<T, Fail> {
        let desktop = self.desktop.clone();
        tokio::task::spawn_blocking(move || f(&*desktop))
            .await
            .map_err(|_| Fail::new("failed", "the computer did not answer"))
    }

    /// The item to look at: the one named, or the only one shared.
    pub(super) fn chosen(&self, id: Option<&str>) -> Result<Option<Item>, Fail> {
        self.with(|s| match id {
            Some(id) => s
                .item(id)
                .cloned()
                .map(Some)
                .ok_or_else(|| Fail::new("not_shared", format!("{id} is not shared with you"))),
            None if s.shared.is_empty() => Err(Fail::new("not_shared", "the person has not shared anything yet; ask them to")),
            None if s.shared.len() == 1 => Ok(Some(s.shared[0].clone())),
            None => Ok(None),
        })?
    }

    /// The item as it is now. A closed window stops being shared.
    pub(super) async fn visible(&self, item: &Item) -> Result<Item, Fail> {
        if item.handle == Handle::Screen {
            return Ok(item.clone());
        }
        let handle = item.handle;
        let Some(window) = self.on_desktop(move |d| d.window(handle)).await? else {
            self.drop_item(&item.id);
            return Err(Fail::new("not_shared", format!("{} was closed", item.title)));
        };
        if !window.visible {
            return Err(Fail::new("not_visible", format!("{} is minimised; ask the person to open it", item.title)));
        }
        Ok(Item { title: window.title, ..item.clone() })
    }

    async fn look(self: &Arc<Self>, args: LookArgs) -> Result<Done, Fail> {
        self.refresh_items().await?;
        let within = match &args.within {
            Some(reference) => Some(self.with(|s| s.known(reference))??),
            None => None,
        };
        let id = within.as_ref().map(|k| k.item.clone()).or(args.item);
        let chosen = self.chosen(id.as_deref())?;
        let items = self.with(|s| s.shared.clone())?;
        let Some(item) = chosen else {
            return Ok(Done {
                result: json!({ "items": items, "note": "several windows are shared; name one as item" }),
                blobs: vec![],
            });
        };
        let item = self.visible(&item).await?;

        let handle = item.handle;
        let mut result = json!({ "items": items, "item": item.id });
        if handle == Handle::Screen {
            let open = self.on_screen_now().await?;
            result["windows"] = json!(self.with(|s| s.name_windows(open))?);
        }

        let control = within.map(|k| k.control);
        let reading = self.on_desktop(move |d| d.read(handle, control.as_ref(), outline::MAX_READ)).await?;
        let mut blobs = vec![];
        match reading {
            Ok(reading) => {
                let max_chars = args.max_chars.unwrap_or(outline::MAX_CHARS).clamp(200, outline::MAX_CHARS);
                let out = self.with(|s| {
                    let out = outline::outline(&reading, s.next_ref, max_chars, args.within.is_none());
                    // Controls of the screen's front window belong to that window.
                    let owner = match reading.nodes.first().map(|n| n.control.window) {
                        Some(window) if handle == Handle::Screen => {
                            s.on_screen.values().find(|i| i.handle == window).map_or(item.id.clone(), |i| i.id.clone())
                        }
                        _ => item.id.clone(),
                    };
                    s.remember(&owner, out.refs.clone(), out.next);
                    out
                })?;
                result["outline"] = json!(out.text);
                result["truncated"] = json!(out.truncated);
                if let Some(cell) = outline::active_cell(&reading.nodes) {
                    result["active_cell"] = json!(cell);
                }
                if out.refs.len() < 3 {
                    result["note"] = json!("this program says little about itself; ask for the picture");
                }
            }
            // A picture still says something about a program that cannot be read.
            Err(e) if args.picture => result["note"] = json!(fail(e).to_string()),
            Err(e) => return Err(fail(e)),
        }

        if args.picture {
            blobs.push(self.show(&item, &mut result).await?);
        }
        Ok(Done { result, blobs })
    }

    /// Takes a picture of the item for the model to see, and says its size in `result`.
    async fn show(&self, item: &Item, result: &mut Value) -> Result<Blob, Fail> {
        let handle = item.handle;
        let picture = self.on_desktop(move |d| d.picture(handle)).await?.map_err(fail)?;
        let area = picture.area;
        let (png, width, height) = tokio::task::spawn_blocking(move || encode(picture))
            .await
            .map_err(|_| Fail::new("failed", "the picture could not be made"))??;
        // Stopped or no longer shared meanwhile: the picture is not handed over.
        self.with(|s| {
            s.item(&item.id).ok_or_else(|| Fail::new("not_shared", "that window is no longer shared"))?;
            s.shots.insert(item.id.clone(), Shot { width, height, area });
            Ok::<_, Fail>(())
        })??;
        result["picture"] = json!({ "width": width, "height": height });
        let name = format!("screen-{}.png", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        Ok(Blob {
            name,
            mime: "image/png".into(),
            base64: base64::engine::general_purpose::STANDARD.encode(png),
            see: true,
        })
    }

    /// The open windows on the shared monitor, front to back.
    pub(super) async fn on_screen_now(&self) -> Result<Vec<super::platform::Window>, Fail> {
        self.on_desktop(|d| {
            let screen = d.bounds(Handle::Screen);
            let mut open = d.windows().map_err(fail)?;
            open.retain(|w| {
                w.visible && d.bounds(w.handle).zip(screen).is_none_or(|(w, s)| geometry::subtract(s, w) != vec![s])
            });
            Ok(open)
        })
        .await?
    }

    async fn point(self: &Arc<Self>, args: PointArgs) -> Result<Done, Fail> {
        let known = self.with(|s| s.known(&args.reference))??;
        let mut known = known;
        known.control = self.current(&known).await?.control;
        let control = known.control.clone();
        let place = self.on_desktop(move |d| d.place(&control)).await?;
        if place.is_none() {
            let title = self.with(|s| s.item(&known.item).map(|i| i.title.clone()).unwrap_or_default())?;
            return Ok(Done {
                result: json!({
                    "shown": false,
                    "described": format!("{} {:?} in {title}", known.control.role, known.control.name),
                    "note": "a mark cannot be drawn there; tell the person where it is",
                }),
                blobs: vec![],
            });
        }
        self.with(|s| {
            s.mark(Mark { item: known.item, reference: args.reference, control: known.control, label: clip(&args.label, 60) })
        })?;
        self.redraw().await;
        Ok(Done { result: json!({ "shown": true }), blobs: vec![] })
    }

    /// Asks once per session, and remembers.
    pub(super) async fn consent(self: &Arc<Self>, run: &Running, borrow: bool, window: &str, why: &str) -> Result<(), Fail> {
        let refused = || match borrow {
            true => Fail::new("no_borrowing", "the person does not lend their mouse and keyboard; use computer_ask_step"),
            false => Fail::new("no_control", "the person wants to do it themself; point and explain instead"),
        };
        match self.with(|s| if borrow { s.borrowing } else { s.control })? {
            Consent::Allowed => return Ok(()),
            Consent::Refused => return Err(refused()),
            Consent::None => {}
        }
        let kind = if borrow { QuestionKind::Borrow } else { QuestionKind::Control };
        let answer = self.ask(run, kind, "", "", window, why).await?;
        self.with(|s| {
            let given = if answer { Consent::Allowed } else { Consent::Refused };
            if borrow { s.borrowing = given } else { s.control = given }
        })?;
        self.changed();
        if answer { Ok(()) } else { Err(refused()) }
    }

    /// Asks the person and waits. `Err(waiting)` when nobody answers in time.
    async fn ask(self: &Arc<Self>, run: &Running, kind: QuestionKind, action: &str, on: &str, window: &str, text: &str) -> Result<bool, Fail> {
        let (id, answer) = self
            .with(|s| {
                if run.is_cancelled() {
                    return None;
                }
                let asked = s.ask(kind, action, &clip(on, 120), &clip(window, 80), &clip(text, 200));
                run.question.store(asked.0, Ordering::SeqCst);
                Some(asked)
            })?
            .ok_or_else(cancelled)?;
        self.changed();
        let answered = tokio::time::timeout(run.left(), answer).await;
        let _ = self.with(|s| s.answer(id, Answer::Stopped));
        self.changed();
        match answered {
            Ok(Ok(Answer::Yes)) => Ok(true),
            Ok(Ok(Answer::No)) => Ok(false),
            Ok(Ok(Answer::Stopped)) if run.is_cancelled() => Err(cancelled()),
            Ok(Ok(Answer::Stopped)) => Err(Fail::new("stopped", "the person pressed Stop; end your turn")),
            Ok(Err(_)) => Err(Fail::new("ended", "companion mode has ended")),
            Err(_) => Err(Fail::new("waiting", "the person has not answered; end your turn and wait for them")),
        }
    }

    pub(super) async fn may_do(
        self: &Arc<Self>,
        run: &Running,
        asked: Option<rules::Asked>,
        action: &str,
        on: &str,
        window: &str,
        why: &str,
    ) -> Result<(), Fail> {
        if let Some(asked) = asked
            && !self.ask(run, asked.into(), action, on, window, why).await?
        {
            return Err(Fail::new("declined", "the person does not want this step"));
        }
        Ok(())
    }

    pub(super) fn may_act(&self) -> Result<(), Fail> {
        if self.settings().click_and_type {
            return Ok(());
        }
        Err(Fail::new("not_allowed", "the person does not let agents click and type"))
    }

    pub(super) fn may_borrow(&self) -> Result<(), Fail> {
        let settings = self.settings();
        if settings.click_and_type && settings.borrow_input {
            return Ok(());
        }
        Err(Fail::new("not_allowed", "the person does not let agents borrow the mouse and keyboard"))
    }

    async fn act(self: &Arc<Self>, run: &Arc<Running>, args: ActArgs) -> Result<Done, Fail> {
        self.may_act()?;
        let what = rules::what(&args.action).map_err(|e| Fail::new("unsupported", format!("bad input: {e}")))?;
        // One step at a time: what the person was asked about is what happens next.
        let _turn = self.turn.lock().await;
        self.check_open(run)?;
        let known = self.with(|s| s.known(&args.reference))??;
        let act = Act { reference: Some(args.reference), text: args.text, ..Act::new(what, known, args.effect)? };
        let acted = self.perform(run, act).await?;
        let Some(view) = &acted.view else {
            return Ok(Done {
                result: json!({ "changed": false, "now": outline::describe(&acted.node), "changes": "", "note": "it already was" }),
                blobs: vec![],
            });
        };
        let (after, settled) = self.settle(run, acted.control.window, view.reading.as_ref()).await?;
        let control = acted.control.clone();
        let now = self.on_desktop(move |d| d.again(&control).ok()).await?;
        let told = self.told(view, after.as_ref()).await?;
        self.let_go([&view.reading, &after]).await;
        let mut result = json!({
            "changed": told.changed || now.as_ref().is_none_or(|now| differs(&acted.node, now)),
            "now": now.as_ref().map(outline::describe),
        });
        told.write(&mut result, settled);
        if acted.borrowed {
            result["borrowed"] = json!(true);
        }
        Ok(Done { result, blobs: vec![] })
    }

    /// The control as it is now, wherever the program has drawn it since.
    pub(super) async fn current(&self, known: &Known) -> Result<Node, Fail> {
        let known = known.clone();
        self.on_desktop(move |d| find_again(d, &known)).await?
    }

    /// Checks, asks about and does one action, with the mouse where the program offers no other way
    /// and the person has already lent it. The caller holds the turn.
    pub(super) async fn perform(self: &Arc<Self>, run: &Arc<Running>, act: Act) -> Result<Acted, Fail> {
        let Act { mut known, reference, action, turn, text, effect, harmless } = act;
        if known.password {
            return Err(Fail::new("password", "that is a password field; ask the person to type it"));
        }
        if action == Do::SetText && text.is_none() {
            return Err(Fail::new("unsupported", "bad input: set_text needs text"));
        }
        if action == Do::SetText && known.control.role == "cell" && text.as_deref().is_some_and(|t| t.contains(['\t', '\n', '\r'])) {
            return Err(Fail::new(
                "unsupported",
                "bad input: a cell takes one value, and tabs and line breaks would stay inside it; use set_text on each cell's own ref",
            ));
        }
        let item = self.item_of(&known)?;
        let item = self.visible(&item).await?;
        let node = self.current(&known).await?;
        known.control = node.control.clone();
        let (asked_for, action) = (action, as_offered(action, &node));
        if let Some(on) = turn {
            let is = |state: &str| node.states.contains(&state);
            if is(if on { "on" } else { "off" }) {
                return Ok(Acted { control: known.control, node, view: None, borrowed: false });
            }
            // Switching what is neither, or says nothing, could leave it the wrong way round.
            if !is(if on { "off" } else { "on" }) {
                return Err(Fail::new("cannot_act", "whether it is on cannot be read; look at it, then use toggle"));
            }
        }
        let note = || self.with(|s| reference.iter().for_each(|r| s.note_cannot_act(r)));
        let offered = node.actions.contains(&action);
        if !offered {
            note()?;
            if !self.can_borrow(action, &node).await? {
                return Err(fail(Trouble::CannotAct));
            }
        }
        self.consent(run, false, "", "").await?;
        let name = known.control.name.clone();
        let about = text.clone().unwrap_or_default();
        // Set in the background a line break is only text; typed, it presses Enter.
        let typing = (action == Do::SetText).then(|| rules::before_typing(effect, &about, harmless)).flatten();
        let mut asked = rules::before_acting(effect, asked_for, &name);
        if !offered {
            asked = asked.or(typing);
        }
        self.may_do(run, asked, action.word(), &name, &item.title, &about).await?;

        self.with(|s| s.cursor = Some(known.control.clone()))?;
        self.redraw().await;
        let view = self.view(&item).await?;
        if offered {
            let (me, call, on, id, text) = (self.clone(), run.clone(), known.clone(), item.id.clone(), text.clone());
            let done = self
                .on_desktop(move |d| {
                    // The person may have taken a while to answer.
                    let control = find_again(d, &on)?.control;
                    // Stop and a cancel take this lock too, so nothing starts after they returned.
                    let _acting = me.acting();
                    me.check_open(&call)?;
                    me.may_act()?;
                    me.still_shared(&id)?;
                    call.begun.store(true, Ordering::SeqCst);
                    d.act(&control, action, text.as_deref()).map_err(|e| {
                        // A program that does not offer it has done nothing.
                        if e == Trouble::CannotAct {
                            call.begun.store(false, Ordering::SeqCst);
                        }
                        fail(e)
                    })?;
                    Ok::<_, Fail>(control)
                })
                .await?;
            match done {
                Ok(control) => return Ok(Acted { control, node, view: Some(view), borrowed: false }),
                Err(e) if e.code == "cannot_act" => {
                    note()?;
                    if !self.can_borrow(action, &node).await? {
                        return Err(e);
                    }
                    if asked.is_none() {
                        self.may_do(run, typing, action.word(), &name, &item.title, &about).await?;
                    }
                }
                Err(e) => return Err(e),
            }
        }
        self.do_by_hand(run, &known, &item, action, &about).await?;
        Ok(Acted { control: known.control, node, view: Some(view), borrowed: true })
    }

    /// Whether the mouse or keyboard may do this without asking anything new.
    async fn can_borrow(&self, action: Do, node: &Node) -> Result<bool, Fail> {
        let way = match action {
            Do::Press | Do::Select | Do::Toggle => true,
            // Selecting all in a cell would select the sheet.
            Do::SetText => matches!(node.control.role.as_str(), "edit" | "combobox"),
            Do::Expand | Do::Collapse | Do::ScrollTo => false,
        };
        Ok(way
            && self.may_borrow().is_ok()
            && self.with(|s| s.borrowing)? == Consent::Allowed
            && self.on_desktop(|d| d.can().borrow).await?.is_yes())
    }

    /// An action the program does not offer, with the person's mouse or keyboard.
    async fn do_by_hand(self: &Arc<Self>, run: &Arc<Running>, known: &Known, item: &Item, action: Do, text: &str) -> Result<(), Fail> {
        let mut loan =
            Loan { handle: known.control.window, item: item.id.clone(), focus: None, sure: false, events: vec![], clear: vec![] };
        if action == Do::SetText {
            // A tab would leave the field.
            if text.contains('\t') {
                return Err(fail(Trouble::CannotAct));
            }
            let all = Combo { hold: vec![if cfg!(target_os = "macos") { Key::Meta } else { Key::Ctrl }], press: Key::Char('a') };
            loan.events = pressed(&[all]);
            if text.is_empty() {
                loan.events.extend(pressed(&[Combo { hold: vec![], press: Key::Backspace }]));
            }
            loan.events.extend(typed(text, false));
            (loan.focus, loan.sure) = (Some(known.clone()), true);
        } else {
            let control = known.control.clone();
            let (x, y) = self
                .on_desktop(move |d| d.place(&control))
                .await?
                .ok_or_else(|| Fail::new("cannot_act", "the program does not offer this action, and the control cannot be seen to click it"))?
                .center();
            loan.events.push(Input::Move { x, y });
            loan.events.extend(click(Button::Left));
            loan.clear.push((x, y));
        }
        let lent = self.borrow(run, loan).await??;
        if lent.word == "interrupted" { Err(interrupted()) } else { Ok(()) }
    }

    pub(super) fn item_of(&self, known: &Known) -> Result<Item, Fail> {
        self.with(|s| s.item(&known.item).cloned())?.ok_or_else(|| Fail::new("not_shared", "that window is no longer shared"))
    }

    fn still_shared(&self, item: &str) -> Result<(), Fail> {
        self.with(|s| s.item(item).map(|_| ()).ok_or_else(|| Fail::new("not_shared", "that window is no longer shared")))?
    }

    async fn print_of(&self, handle: Handle) -> Result<Option<u64>, Fail> {
        self.on_desktop(move |d| {
            let reading = d.read(handle, None, outline::MAX_READ).ok()?;
            d.let_go(reading.nodes.iter().map(|n| n.control.id).collect());
            Some(outline::print(&reading.nodes))
        })
        .await
    }

    pub(super) async fn read(&self, handle: Handle) -> Result<Option<Reading>, Fail> {
        self.on_desktop(move |d| d.read(handle, None, outline::MAX_READ).ok()).await
    }

    /// The window in front, when the entire screen is shared.
    async fn front(&self) -> Result<Option<super::platform::Window>, Fail> {
        if !self.with(|s| s.shares_screen())? {
            return Ok(None);
        }
        Ok(self.on_screen_now().await?.into_iter().next())
    }

    /// How a window is, to compare with once something was done to it.
    pub(super) async fn view(&self, item: &Item) -> Result<View, Fail> {
        let front = self.front().await?.map(|w| w.handle);
        let handle = front.filter(|_| item.handle == Handle::Screen).unwrap_or(item.handle);
        Ok(View { item: item.clone(), reading: self.read(handle).await?, front })
    }

    /// Reads a window until two readings agree, and says whether they did. A window that keeps
    /// changing is waited for about a second, and one that did not change at all a third of that.
    pub(super) async fn settle(&self, run: &Running, handle: Handle, before: Option<&Reading>) -> Result<(Option<Reading>, bool), Fail> {
        let start = Instant::now();
        let mut last = self.read(handle).await?;
        loop {
            tokio::time::sleep(self.pace * 7).await;
            let now = self.read(handle).await?;
            let (steady, unchanged) = match (&last, &now, before) {
                (Some(last), Some(now), before) => (changes::equal(last, now), before.is_some_and(|b| changes::equal(b, now))),
                (last, now, _) => (last.is_none() && now.is_none(), false),
            };
            let waited = start.elapsed();
            if steady && (!unchanged || waited >= self.pace * 20) || waited >= self.pace * 67 || run.is_cancelled() {
                self.let_go([&last]).await;
                return Ok((now, steady));
            }
            self.let_go([&last]).await;
            last = now;
        }
    }

    /// Tells the agent how a window came out, with refs for what is new or changed. When another
    /// window came to the front of a shared screen, that one is told whole.
    pub(super) async fn told(&self, before: &View, after: Option<&Reading>) -> Result<Told, Fail> {
        if let Some(front) = self.front().await?
            && before.front != Some(front.handle)
            && let Some(reading) = self.read(front.handle).await?
        {
            let owner = self.owner(front.handle).await?;
            let text = self.with(|s| {
                let out = outline::outline(&reading, s.next_ref, changes::MAX_CHARS, true);
                let more = if out.truncated { "… and more; look at it to see the rest\n" } else { "" };
                let text = format!("Another window is in front now, {} {:?}:\n{}{more}", owner.id, clip(&owner.title, 80), out.text);
                s.remember(&owner.id, out.refs, out.next);
                text
            })?;
            return Ok(Told { changed: true, changes: Some(text) });
        }
        let (Some(old), Some(new)) = (&before.reading, after) else { return Ok(Told { changed: true, changes: None }) };
        let owner = match new.nodes.first() {
            Some(node) if before.item.handle == Handle::Screen => self.owner(node.control.window).await?.id,
            _ => before.item.id.clone(),
        };
        self.still_shared(&owner)?;
        let text = self.with(|s| {
            let out = changes::changes(old, new, s.next_ref);
            s.remember(&owner, out.refs, out.next);
            out.text
        })?;
        Ok(Told { changed: !text.is_empty(), changes: Some(text) })
    }

    /// The item a window on the shared screen is known by, naming it if it is new.
    pub(super) async fn owner(&self, handle: Handle) -> Result<Item, Fail> {
        let named = |s: &mut super::session::Session| s.shared.iter().chain(s.on_screen.values()).find(|i| i.handle == handle).cloned();
        if let Some(item) = self.with(named)? {
            return Ok(item);
        }
        let open = self.on_screen_now().await?;
        self.with(|s| {
            if s.shares_screen() {
                s.name_windows(open);
            }
            named(s)
        })?
        .ok_or_else(|| Fail::new("not_shared", "that window is not shared with you"))
    }

    /// Forgets what readings found, but for the controls the agent has a ref to.
    pub(super) async fn let_go<const N: usize>(&self, readings: [&Option<Reading>; N]) {
        let mut ids: Vec<u64> = readings.into_iter().flatten().flat_map(|r| &r.nodes).map(|n| n.control.id).collect();
        let _ = self.with(|s| s.keep_known(&mut ids));
        let _ = self.on_desktop(move |d| d.let_go(ids)).await;
    }

    async fn ask_step(self: &Arc<Self>, run: &Arc<Running>, args: StepArgs) -> Result<Done, Fail> {
        let _turn = self.turn.lock().await;
        self.check_open(run)?;
        let known = match &args.reference {
            Some(reference) => Some(self.with(|s| s.known(reference))??),
            None => None,
        };
        let title = match &known {
            Some(known) => self.item_of(known)?.title,
            None => String::new(),
        };
        if let (Some(known), Some(reference)) = (&known, &args.reference) {
            self.with(|s| {
                s.mark(Mark { item: known.item.clone(), reference: reference.clone(), control: known.control.clone(), label: clip(&args.step, 60) })
            })?;
            self.redraw().await;
        }
        let watch = known.map(|known| {
            let me = self.clone();
            tokio::spawn(async move { me.watch_step(known).await })
        });
        let answer = self.ask(run, QuestionKind::Step, "", "", &title, &args.step).await;
        if let Some(watch) = watch {
            watch.abort();
        }
        if let Some(reference) = &args.reference {
            let _ = self.with(|s| s.marks.retain(|m| m.reference != *reference));
            self.redraw().await;
        }
        let outcome = match answer {
            Ok(true) => "done",
            Ok(false) => "skipped",
            Err(e) if e.code == "waiting" => "waiting",
            Err(e) => return Err(e),
        };
        Ok(Done { result: json!({ "step": outcome }), blobs: vec![] })
    }

    /// Answers the step's question once the control or its window has changed. A window that
    /// changes all the time says nothing, so then only the control itself counts.
    async fn watch_step(self: Arc<Self>, known: Known) {
        let every = self.poll;
        let question = loop {
            match self.with(|s| s.question.as_ref().map(|q| q.id)) {
                Ok(Some(id)) => break id,
                Ok(None) => tokio::time::sleep(Duration::from_millis(10)).await,
                Err(_) => return,
            }
        };
        let control = known.control.clone();
        let now = |c: Control| self.on_desktop(move |d| d.again(&c).ok());
        let Ok(Some(before)) = now(control.clone()).await else { return };
        let window = known.control.window;
        let first = self.print_of(window).await.ok().flatten();
        tokio::time::sleep(every).await;
        let steady = first.is_some() && self.print_of(window).await.ok().flatten() == first;
        loop {
            let done = match now(control.clone()).await {
                Ok(Some(node)) => differs(&before, &node),
                Ok(None) => true,
                Err(_) => return,
            };
            let moved_on = steady && self.print_of(window).await.ok().flatten() != first;
            if done || moved_on {
                let _ = self.with(|s| s.answer(question, Answer::Yes));
                return;
            }
            tokio::time::sleep(every).await;
        }
    }

    async fn wait(&self, run: &Running, args: WaitArgs) -> Result<Done, Fail> {
        let limit = Duration::from_millis(args.timeout_ms.unwrap_or(10_000).clamp(1_000, 20_000));
        let until = tokio::time::Instant::now() + limit;
        let known = match &args.reference {
            Some(reference) => Some(self.with(|s| s.known(reference))??),
            None if args.text.is_some() => None,
            None => return Err(Fail::new("unsupported", "bad input: wait needs a ref or text")),
        };
        let start = match &known {
            Some(known) => {
                let control = known.control.clone();
                Some(self.on_desktop(move |d| d.again(&control)).await?.map_err(fail)?)
            }
            None => None,
        };
        let text = args.text.unwrap_or_default().to_lowercase();
        loop {
            self.check_open(run)?;
            let found = match (&known, &start) {
                (Some(known), Some(start)) => {
                    let control = known.control.clone();
                    match self.on_desktop(move |d| d.again(&control)).await? {
                        Ok(now) => differs(start, &now),
                        Err(_) => true,
                    }
                }
                _ => {
                    let handles: Vec<Handle> = self.with(|s| s.shared.iter().map(|i| i.handle).collect())?;
                    if handles.is_empty() {
                        return Err(Fail::new("not_shared", "nothing is shared"));
                    }
                    let text = text.clone();
                    self.on_desktop(move |d| {
                        handles.into_iter().filter_map(|h| d.read(h, None, outline::MAX_READ).ok()).any(|reading| {
                            reading.nodes.iter().filter(|n| !n.password).any(|n| {
                                n.control.name.to_lowercase().contains(&text)
                                    || n.value.as_deref().is_some_and(|v| v.to_lowercase().contains(&text))
                            })
                        })
                    })
                    .await?
                }
            };
            if found {
                return Ok(Done { result: json!({ "wait": "found" }), blobs: vec![] });
            }
            if tokio::time::Instant::now() >= until {
                return Ok(Done { result: json!({ "wait": "timed_out" }), blobs: vec![] });
            }
            tokio::time::sleep(self.poll).await;
        }
    }

    /// Where on the desktop a point of the item's last picture is.
    fn on_picture(&self, item: &Item, x: f64, y: f64) -> Result<(i32, i32), Fail> {
        let shot = self
            .with(|s| s.shots.get(&item.id).copied())?
            .ok_or_else(|| Fail::new("stale_ref", "take a picture of it first; x and y are places in it"))?;
        if !(0.0..f64::from(shot.width)).contains(&x) || !(0.0..f64::from(shot.height)).contains(&y) {
            return Err(Fail::new("unsupported", "bad input: that place is outside the picture"));
        }
        let place = |v: f64, size: u32, from: i32, long: i32| from + (v * f64::from(long) / f64::from(size)) as i32;
        Ok((place(x, shot.width, shot.area.x, shot.area.w), place(y, shot.height, shot.area.y, shot.area.h)))
    }

    async fn input(self: &Arc<Self>, run: &Arc<Running>, args: InputArgs) -> Result<Done, Fail> {
        self.may_borrow()?;
        let able = self.on_desktop(|d| d.can().borrow).await?;
        if !able.is_yes() {
            return Err(Fail::new("not_allowed", able.reason()));
        }
        let _turn = self.turn.lock().await;
        self.check_open(run)?;
        let item = self.chosen(Some(&args.item))?.ok_or_else(|| Fail::new("not_shared", "that is not shared"))?;
        let item = self.visible(&item).await?;

        let mut known = match &args.reference {
            Some(reference) => Some(self.with(|s| s.known(reference))??),
            None => None,
        };
        let mut name = String::new();
        let mut from = None;
        if let Some(known) = &mut known {
            if known.password {
                return Err(Fail::new("password", "that is a password field; ask the person to type it"));
            }
            if known.item != item.id {
                return Err(Fail::new("unsupported", "bad input: that ref is in another window"));
            }
            let node = self.current(known).await?;
            known.control = node.control;
            // What the program does by itself does not take the mouse from the person.
            if !known.cannot_act && args.action == Real::Type && node.actions.contains(&Do::SetText) {
                return Err(Fail::new(
                    "not_allowed",
                    "that control takes its text without the keyboard; use set_text with computer_act or computer_do",
                ));
            }
            if !known.cannot_act && args.action == Real::Click && node.actions.contains(&Do::Press) {
                let act = Act { reference: args.reference.clone(), ..Act::new(What::Do(Do::Press), known.clone(), args.effect)? };
                match self.perform(run, act).await {
                    Ok(acted) => return self.in_background(run, acted).await,
                    Err(e) if e.code == "cannot_act" => {}
                    Err(e) => return Err(e),
                }
            }
            if args.action != Real::Keys {
                let control = known.control.clone();
                let place = self.on_desktop(move |d| d.place(&control)).await?.ok_or_else(|| fail(Trouble::Gone))?;
                from = Some(place.center());
            }
            name = known.control.name.clone();
        } else if let (Some(x), Some(y)) = (args.x, args.y) {
            let (x, y) = self.on_picture(&item, x, y)?;
            from = Some((x, y));
            // What the program says is there, for the question about sending and deleting.
            let handle = item.handle;
            if let Some(node) = self.on_desktop(move |d| d.at(handle, x, y)).await? {
                if node.password {
                    return Err(Fail::new("password", "that is a password field; ask the person to type it"));
                }
                name = node.control.name;
            }
        }
        let to = match (args.to_x, args.to_y) {
            (Some(x), Some(y)) => Some(self.on_picture(&item, x, y)?),
            _ => None,
        };
        // Says what is missing before anyone is asked.
        events(&args, from, to, false)?;
        let harmless = args.harmless.as_deref().is_some_and(|h| !h.trim().is_empty());
        let (asked, on) = match (args.action, &args.keys) {
            (Real::Keys, Some(keys)) => {
                let on = known.as_ref().map(|k| (k.control.role.as_str(), k.control.name.as_str()));
                (rules::before_sequence(args.effect, &combos(keys)?, harmless, cfg!(target_os = "macos"), on), keys.text())
            }
            (Real::Type, _) => {
                let text = args.text.clone().unwrap_or_default();
                (rules::before_typing(args.effect, &text, harmless), text)
            }
            (Real::Click | Real::DoubleClick | Real::RightClick | Real::MiddleClick, _) if !name.is_empty() => {
                (rules::before_acting(args.effect, Do::Press, &name), name)
            }
            // Dropping onto a bin, or a place with no name: only the agent can say.
            _ => (rules::before_acting(args.effect, Do::ScrollTo, ""), name),
        };

        self.consent(run, false, "", "").await?;
        self.consent(run, true, &item.title, &args.why).await?;
        let word = match args.action {
            Real::Keys => "keys",
            Real::Type => "type",
            Real::Drag => "drag",
            Real::Scroll => "scroll",
            _ => "press",
        };
        self.may_do(run, asked, word, &on, &item.title, &args.why).await?;

        // On a shared screen the step belongs to one window: the one at the place, or in front.
        let focus = known.filter(|_| args.action == Real::Keys);
        let target = match item.handle {
            Handle::Screen if focus.is_some() => focus.as_ref().map_or(item.handle, |k| k.control.window),
            Handle::Screen => {
                let open = self.on_screen_now().await?;
                self.on_desktop(move |d| {
                    open.into_iter()
                        .find(|w| from.is_none_or(|(x, y)| d.bounds(w.handle).is_some_and(|b| b.contains(x, y))))
                        .map(|w| w.handle)
                })
                .await?
                .ok_or_else(|| fail(Trouble::WrongWindow))?
            }
            window => window,
        };
        let owner = if target == item.handle { item.clone() } else { self.owner(target).await? };
        let view = self.view(&owner).await?;
        let sheet = view.reading.as_ref().is_some_and(|r| outline::active_cell(&r.nodes).is_some());
        let loan = Loan {
            handle: target,
            item: item.id.clone(),
            focus,
            sure: false,
            events: events(&args, from, to, sheet)?,
            clear: from.into_iter().chain(to).collect(),
        };
        let focused = loan.focus.is_some();
        let outcome = self.borrow(run, loan).await?;
        // It would not take the keyboard, so now the agent may click it.
        if focused
            && outcome.as_ref().is_err_and(|e| e.code == "cannot_act")
            && let Some(reference) = &args.reference
        {
            self.with(|s| s.note_cannot_act(reference))?;
            return Err(Fail::new("cannot_act", "that control did not take the keyboard; click it with computer_input, then send the keys without a ref"));
        }
        let outcome = outcome?;
        let (after, settled) = self.settle(run, target, view.reading.as_ref()).await?;
        let cell = after.as_ref().and_then(|r| outline::active_cell(&r.nodes));
        let told = self.told(&view, after.as_ref()).await?;
        self.let_go([&view.reading, &after]).await;
        let mut result = json!({ "input": outcome.word, "changed": told.changed });
        told.write(&mut result, settled);
        for (name, control) in [("typed_into", outcome.typed_into), ("keyboard_now", outcome.keyboard_now)] {
            if let Some(control) = control {
                result[name] = control.into();
            }
        }
        let mut blobs = vec![];
        if let Some(cell) = cell {
            result["active_cell"] = json!(cell);
            // The cells often can't be read, so a table is shown as it came out.
            if args.action == Real::Type && args.text.as_deref().is_some_and(|t| t.contains(['\t', '\n'])) {
                match self.show(&item, &mut result).await {
                    Ok(picture) => blobs.push(picture),
                    // What was typed is typed: the step does not fail for want of a picture.
                    Err(e) => result["note"] = json!(format!("no picture of the result: {e}")),
                }
            }
        }
        Ok(Done { result, blobs })
    }

    /// The answer of a click that the program did by itself.
    async fn in_background(self: &Arc<Self>, run: &Arc<Running>, acted: Acted) -> Result<Done, Fail> {
        let mut result = json!({ "input": "done", "borrowed": acted.borrowed });
        if let Some(view) = &acted.view {
            let (after, settled) = self.settle(run, acted.control.window, view.reading.as_ref()).await?;
            let told = self.told(view, after.as_ref()).await?;
            self.let_go([&view.reading, &after]).await;
            result["changed"] = json!(told.changed);
            told.write(&mut result, settled);
        }
        Ok(Done { result, blobs: vec![] })
    }

    /// Borrows the mouse and keyboard for one step. The outer error is the session's, the inner
    /// one the step's.
    pub(super) async fn borrow(self: &Arc<Self>, run: &Arc<Running>, loan: Loan) -> Result<Result<Lent, Fail>, Fail> {
        self.with(|s| s.borrowed_now = true)?;
        self.changed();
        // The island must not be in the way of a click.
        let clear: Vec<Rect> = loan.clear.iter().map(|(x, y)| Rect::new(x - 10, y - 10, 20, 20)).collect();
        if !clear.is_empty() {
            (self.tell)(super::Event::Marked(clear));
            tokio::time::sleep(self.pace * 20).await;
        }
        let (me, call) = (self.clone(), run.clone());
        let outcome = self.on_desktop(move |d| me.lend(&call, d, &loan)).await;
        let _ = self.with(|s| s.borrowed_now = false);
        self.changed();
        outcome
    }

    /// One borrowed step, event by event. Everything is put back when `lent` is dropped.
    fn lend(&self, run: &Running, desktop: &dyn Desktop, loan: &Loan) -> Result<Lent, Fail> {
        let _acting = self.acting();
        self.check_open(run)?;
        self.may_borrow()?;
        let handle = loan.handle;
        let mut lent = desktop.borrow(handle).map_err(fail)?;
        if let Some(known) = &loan.focus {
            // The person may have taken a while to answer.
            let control = find_again(desktop, known)?.control;
            desktop.focus(&control).map_err(fail)?;
            std::thread::sleep(self.pace * 4);
            if loan.sure && !desktop.focused(handle).is_some_and(|now| has_keyboard(desktop, &now.control, &control)) {
                return Err(Fail::new("cannot_act", "that control did not take the keyboard, so nothing was typed"));
            }
        }
        let mut typed_into = None;
        for event in &loan.events {
            // Stop sets this and then waits for the loop to notice and let go.
            self.check_open(run)?;
            self.may_borrow()?;
            self.still_shared(&loan.item)?;
            if lent.person_acted() {
                return Ok(Lent { word: "interrupted", typed_into, keyboard_now: None });
            }
            if matches!(event, Input::Text(_) | Input::Key { down: true, .. }) {
                let focused = desktop.focused(handle);
                if focused.as_ref().is_some_and(|n| n.password) {
                    return Err(Fail::new("password", "a password field has the keyboard; ask the person to type it"));
                }
                // Read before the check in `send`, so it is only told when the window had the keyboard.
                if typed_into.is_none() && lent.has_keyboard() {
                    typed_into = focused.as_ref().map(outline::describe);
                }
            }
            run.begun.store(true, Ordering::SeqCst);
            lent.send(event).map_err(fail)?;
            std::thread::sleep(self.pace);
        }
        // The program gets a moment to react while its window is still in front.
        std::thread::sleep(self.pace * 8);
        // Another program may have the keyboard by now, and what is in it was not shared.
        let focused = if lent.has_keyboard() { desktop.focused(handle) } else { None };
        let ours = !lent.person_acted() && lent.has_keyboard();
        Ok(Lent {
            word: if lent.person_acted() { "interrupted" } else { "done" },
            typed_into,
            keyboard_now: focused.filter(|_| ours).as_ref().map(outline::describe),
        })
    }

    /// What each message from the island tells the agent about the session: what is shared, and
    /// what it may do there. Two notes, because each has its own limit.
    pub async fn notes(&self) -> Vec<String> {
        let can = self.on_desktop(|d| d.can()).await.ok();
        self.with(|s| {
            let word = |c: Consent| match c {
                Consent::None => "will be asked once",
                Consent::Allowed => "allowed",
                Consent::Refused => "refused; point and explain instead",
            };
            let marks = can.as_ref().is_none_or(|c| c.place == Ability::Yes);
            let may = format!(
                "Clicking and typing in what they share: {}. Borrowing their mouse and keyboard: {}. Marks on the screen: {}.",
                word(s.control),
                word(s.borrowing),
                if marks { "possible" } else { "not possible on this system; describe the place" }
            );
            vec![shared_note(&s.shared), may]
        })
        .unwrap_or_else(|e| vec![e.message])
    }
}

/// What the person shares, within [`MAX_NOTE`]: titles are cut, and windows that do not fit are
/// counted. Worded as facts, since that is how the engine introduces a client's notes.
pub(super) fn shared_note(items: &[Item]) -> String {
    const FROM: &str = "The person talks to you from the companion island, over their other windows; keep replies short.";
    const MEANS: &str = "\"This\", \"here\" and \"this page\" mean what they share, and you see it only by reading it with computer_look.";
    if items.is_empty() {
        return format!("{FROM} They have not shared any window with you yet.");
    }
    let say = |named: &[String]| {
        let more = match items.len() - named.len() {
            0 => String::new(),
            n if named.is_empty() => format!("{n} windows"),
            n => format!(" and {n} more"),
        };
        format!("{FROM} They share with you now: {}{more}. {MEANS}", named.join(", "))
    };
    let mut named = vec![];
    for item in items {
        let mut title = item.title.clone();
        if title.len() > NOTE_TITLE {
            title.truncate(title.floor_char_boundary(NOTE_TITLE));
            title.push('…');
        }
        named.push(format!("{} ({title:?})", item.id));
        if say(&named).len() > MAX_NOTE {
            named.pop();
            break;
        }
    }
    say(&named)
}
