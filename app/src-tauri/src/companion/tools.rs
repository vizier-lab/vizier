//! The computer tools: their inputs, and what each does on the person's desktop. Every rule
//! about what may be done is checked here, on the way to the system.

use std::{sync::Arc, time::Duration};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Companion, outline,
    platform::{Ability, Button, Control, Desktop, Do, Handle, Input, Key, Node, Picture, Rect, Trouble, geometry},
    rules::{self, Effect},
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
    action: Do,
    text: Option<String>,
    effect: Effect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Real {
    Click,
    DoubleClick,
    RightClick,
    MiddleClick,
    Drag,
    Scroll,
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
    keys: Option<String>,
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

fn clip(text: &str, limit: usize) -> String {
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
struct Lent {
    word: &'static str,
    typed_into: Option<String>,
    keyboard_now: Option<String>,
}

/// What one step presses, moves and types, in order. `sheet`: it goes into a spreadsheet.
fn events(args: &InputArgs, from: Option<(i32, i32)>, to: Option<(i32, i32)>, sheet: bool) -> Result<Vec<Input>, Fail> {
    let need = |what: &str| Fail::new("unsupported", format!("bad input: {what} is missing"));
    let there = || from.map(|(x, y)| Input::Move { x, y }).ok_or_else(|| need("a ref, or x and y,"));
    let click = |button| [Input::Button { button, down: true }, Input::Button { button, down: false }];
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
            let text = args.text.as_deref().ok_or_else(|| need("text"))?.replace("\r\n", "\n");
            // In short pieces, so the person can take over in the middle of a long text.
            // Tabs and line breaks are keys: as characters a spreadsheet keeps them in one cell.
            let text = if sheet { rows(&text) } else { text };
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
        }
        Real::Keys => {
            let combo = rules::combo(args.keys.as_deref().ok_or_else(|| need("keys"))?)
                .map_err(|e| Fail::new("unsupported", format!("bad input: {e}")))?;
            out.extend(combo.hold.iter().map(|key| Input::Key { key: *key, down: true }));
            out.push(Input::Key { key: combo.press, down: true });
            out.push(Input::Key { key: combo.press, down: false });
            out.extend(combo.hold.iter().rev().map(|key| Input::Key { key: *key, down: false }));
        }
    }
    Ok(out)
}

impl Companion {
    /// Runs one tool for the conversation in the island.
    pub async fn call(self: &Arc<Self>, tool: &str, args: &Value) -> Result<Done, Fail> {
        self.check_open()?;
        let result = match tool {
            "look" => self.look(input(args)?).await,
            "point" => self.point(input(args)?).await,
            "act" => self.act(input(args)?).await,
            "input" => self.input(input(args)?).await,
            "ask_step" => self.ask_step(input(args)?).await,
            "wait" => self.wait(input(args)?).await,
            _ => return Err(Fail::new("unsupported", format!("there is no computer tool called {tool}"))),
        }?;
        Ok(result)
    }

    fn check_open(&self) -> Result<(), Fail> {
        self.with(|s| if s.halted { Err(Fail::new("stopped", "the person pressed Stop; end your turn")) } else { Ok(()) })?
    }

    /// One call on the desktop, off the async threads.
    pub(super) async fn on_desktop<T: Send + 'static>(&self, f: impl FnOnce(&dyn Desktop) -> T + Send + 'static) -> Result<T, Fail> {
        let desktop = self.desktop.clone();
        tokio::task::spawn_blocking(move || f(&*desktop))
            .await
            .map_err(|_| Fail::new("failed", "the computer did not answer"))
    }

    /// The item to look at: the one named, or the only one shared.
    fn chosen(&self, id: Option<&str>) -> Result<Option<Item>, Fail> {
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
    async fn visible(&self, item: &Item) -> Result<Item, Fail> {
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
                    let out = outline::outline(&reading, s.next_ref, max_chars);
                    if args.within.is_none() {
                        s.prints.insert(item.id.clone(), out.print);
                    }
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
    async fn on_screen_now(&self) -> Result<Vec<super::platform::Window>, Fail> {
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
        let control = known.control.clone();
        let place = self.on_desktop(move |d| same(d, &control).map(|_| d.place(&control))).await??;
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
    async fn consent(self: &Arc<Self>, borrow: bool, window: &str, why: &str) -> Result<(), Fail> {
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
        let answer = self.ask(kind, "", "", window, why).await?;
        self.with(|s| {
            let given = if answer { Consent::Allowed } else { Consent::Refused };
            if borrow { s.borrowing = given } else { s.control = given }
        })?;
        self.changed();
        if answer { Ok(()) } else { Err(refused()) }
    }

    /// Asks the person and waits. `Err(waiting)` when nobody answers in time.
    async fn ask(self: &Arc<Self>, kind: QuestionKind, action: &str, on: &str, window: &str, text: &str) -> Result<bool, Fail> {
        let (id, answer) = self.with(|s| s.ask(kind, action, &clip(on, 120), &clip(window, 80), &clip(text, 200)))?;
        self.changed();
        let answered = tokio::time::timeout(self.patience, answer).await;
        let _ = self.with(|s| s.answer(id, Answer::Stopped));
        self.changed();
        match answered {
            Ok(Ok(Answer::Yes)) => Ok(true),
            Ok(Ok(Answer::No)) => Ok(false),
            Ok(Ok(Answer::Stopped)) => Err(Fail::new("stopped", "the person pressed Stop; end your turn")),
            Ok(Err(_)) => Err(Fail::new("ended", "companion mode has ended")),
            Err(_) => Err(Fail::new("waiting", "the person has not answered; end your turn and wait for them")),
        }
    }

    async fn may_do(self: &Arc<Self>, asked: Option<rules::Asked>, action: &str, on: &str, window: &str, why: &str) -> Result<(), Fail> {
        if let Some(asked) = asked
            && !self.ask(asked.into(), action, on, window, why).await?
        {
            return Err(Fail::new("declined", "the person does not want this step"));
        }
        Ok(())
    }

    fn may_act(&self) -> Result<(), Fail> {
        if self.settings().click_and_type {
            return Ok(());
        }
        Err(Fail::new("not_allowed", "the person does not let agents click and type"))
    }

    fn may_borrow(&self) -> Result<(), Fail> {
        let settings = self.settings();
        if settings.click_and_type && settings.borrow_input {
            return Ok(());
        }
        Err(Fail::new("not_allowed", "the person does not let agents borrow the mouse and keyboard"))
    }

    async fn act(self: &Arc<Self>, args: ActArgs) -> Result<Done, Fail> {
        self.may_act()?;
        // One step at a time: what the person was asked about is what happens next.
        let _turn = self.turn.lock().await;
        self.check_open()?;
        let known = self.with(|s| s.known(&args.reference))??;
        if known.password {
            return Err(Fail::new("password", "that is a password field; ask the person to type it"));
        }
        if args.action == Do::SetText && args.text.is_none() {
            return Err(Fail::new("unsupported", "bad input: set_text needs text"));
        }
        if args.action == Do::SetText
            && known.control.role == "cell"
            && args.text.as_deref().is_some_and(|t| t.contains(['\t', '\n', '\r']))
        {
            return Err(Fail::new(
                "unsupported",
                "bad input: a cell takes one value, and tabs and line breaks would stay inside it; use set_text on each cell's own ref",
            ));
        }
        let item = self.item_of(&known)?;
        let item = self.visible(&item).await?;
        let on = known.control.clone();
        let before = self.on_desktop(move |d| same(d, &on)).await??;
        if !before.actions.contains(&args.action) {
            self.with(|s| s.note_cannot_act(&args.reference))?;
            return Err(fail(Trouble::CannotAct));
        }
        self.consent(false, "", "").await?;
        let asked = rules::before_acting(args.effect, args.action, &known.control.name);
        self.may_do(asked, args.action.word(), &known.control.name, &item.title, args.text.as_deref().unwrap_or("")).await?;

        self.with(|s| s.cursor = Some(known.control.clone()))?;
        self.redraw().await;

        let (me, reference, control) = (self.clone(), args.reference.clone(), known.control.clone());
        let (action, text) = (args.action, args.text.clone());
        let after = self
            .on_desktop(move |d| {
                {
                    // Stop takes this lock too, so nothing starts after Stop has returned.
                    let _acting = me.acting();
                    me.check_open()?;
                    me.may_act()?;
                    me.with(|s| s.known(&reference))??;
                    // The person may have taken a while to answer.
                    same(d, &control)?;
                    d.act(&control, action, text.as_deref()).map_err(fail)?;
                }
                std::thread::sleep(Duration::from_millis(150));
                Ok::<_, Fail>(d.again(&control).ok())
            })
            .await?;
        let after = match after {
            Ok(after) => after,
            Err(e) => {
                if e.code == "cannot_act" {
                    self.with(|s| s.note_cannot_act(&args.reference))?;
                }
                return Err(e);
            }
        };
        let changed = match &after {
            None => true,
            Some(now) if differs(&before, now) => true,
            Some(_) => self.window_changed(&item).await?,
        };
        Ok(Done {
            result: json!({ "changed": changed, "now": after.as_ref().map(outline::describe) }),
            blobs: vec![],
        })
    }

    fn item_of(&self, known: &Known) -> Result<Item, Fail> {
        self.with(|s| s.item(&known.item).cloned())?.ok_or_else(|| Fail::new("not_shared", "that window is no longer shared"))
    }

    async fn print_of(&self, handle: Handle) -> Result<Option<u64>, Fail> {
        Ok(self.state_of(handle).await?.0)
    }

    /// How a window reads now, and the active cell when it is a spreadsheet.
    async fn state_of(&self, handle: Handle) -> Result<(Option<u64>, Option<String>), Fail> {
        self.on_desktop(move |d| match d.read(handle, None, outline::MAX_READ) {
            Ok(r) => (Some(outline::print(&r.nodes)), outline::active_cell(&r.nodes)),
            Err(_) => (None, None),
        })
        .await
    }

    /// Whether the window reads differently from the last time the agent looked at it.
    async fn window_changed(&self, item: &Item) -> Result<bool, Fail> {
        let before = self.with(|s| s.prints.get(&item.id).copied())?;
        let now = self.print_of(item.handle).await?;
        if let Some(now) = now {
            self.with(|s| s.prints.insert(item.id.clone(), now))?;
        }
        Ok(before.is_none() || now.is_none() || before != now)
    }

    async fn ask_step(self: &Arc<Self>, args: StepArgs) -> Result<Done, Fail> {
        let _turn = self.turn.lock().await;
        self.check_open()?;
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
        let answer = self.ask(QuestionKind::Step, "", "", &title, &args.step).await;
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

    async fn wait(&self, args: WaitArgs) -> Result<Done, Fail> {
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
            self.check_open()?;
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

    async fn input(self: &Arc<Self>, args: InputArgs) -> Result<Done, Fail> {
        self.may_borrow()?;
        let able = self.on_desktop(|d| d.can().borrow).await?;
        if !able.is_yes() {
            return Err(Fail::new("not_allowed", able.reason()));
        }
        let _turn = self.turn.lock().await;
        self.check_open()?;
        let item = self.chosen(Some(&args.item))?.ok_or_else(|| Fail::new("not_shared", "that is not shared"))?;
        let item = self.visible(&item).await?;

        let known = match &args.reference {
            Some(reference) => Some(self.with(|s| s.known(reference))??),
            None => None,
        };
        let mut name = String::new();
        let mut from = None;
        if let Some(known) = &known {
            if known.password {
                return Err(Fail::new("password", "that is a password field; ask the person to type it"));
            }
            if known.item != item.id {
                return Err(Fail::new("unsupported", "bad input: that ref is in another window"));
            }
            // Keys have no counterpart in computer_act; they only need the control to have the keyboard.
            if !known.cannot_act && args.action != Real::Keys {
                return Err(Fail::new("not_allowed", "try computer_act on that control first; it does not interrupt the person"));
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
        let mac = cfg!(target_os = "macos");
        let harmless = args.harmless.as_deref().is_some_and(|h| !h.trim().is_empty());
        let (asked, on) = match args.action {
            Real::Keys => {
                let keys = args.keys.clone().unwrap_or_default();
                let combo = rules::combo(&keys).map_err(|e| Fail::new("unsupported", format!("bad input: {e}")))?;
                if rules::leaves_the_window(&combo, mac) {
                    return Err(Fail::new("not_allowed", format!("{keys} belongs to the system and would leave the shared window")));
                }
                let on = known.as_ref().map(|k| &k.control);
                let asked = rules::before_keys(args.effect, &combo, harmless, mac)
                    .or_else(|| on.and_then(|c| rules::before_keys_on(args.effect, &combo, &c.role, &c.name)));
                (asked, keys)
            }
            Real::Type => {
                let text = args.text.clone().unwrap_or_default();
                (rules::before_typing(args.effect, &text, harmless), text)
            }
            Real::Click | Real::DoubleClick | Real::RightClick | Real::MiddleClick if !name.is_empty() => {
                (rules::before_acting(args.effect, Do::Press, &name), name)
            }
            // Dropping onto a bin, or a place with no name: only the agent can say.
            _ => (rules::before_acting(args.effect, Do::ScrollTo, ""), name),
        };

        self.consent(false, "", "").await?;
        self.consent(true, &item.title, &args.why).await?;
        let word = match args.action {
            Real::Keys => "keys",
            Real::Type => "type",
            Real::Drag => "drag",
            Real::Scroll => "scroll",
            _ => "press",
        };
        self.may_do(asked, word, &on, &item.title, &args.why).await?;

        // On a shared screen the step belongs to one window: the one at the place, or in front.
        let focus = known.filter(|_| args.action == Real::Keys).map(|k| k.control);
        let target = match item.handle {
            Handle::Screen if focus.is_some() => focus.as_ref().map_or(item.handle, |c| c.window),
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
        let (print, cell) = self.state_of(target).await?;
        let events = events(&args, from, to, cell.is_some())?;
        self.with(|s| s.borrowed_now = true)?;
        self.changed();
        // The island must not be in the way of a click.
        let clear: Vec<Rect> = from.into_iter().chain(to).map(|(x, y)| Rect::new(x - 10, y - 10, 20, 20)).collect();
        if !clear.is_empty() {
            (self.tell)(super::Event::Marked(clear));
            tokio::time::sleep(self.pace * 20).await;
        }
        let (me, handle, id) = (self.clone(), target, item.id.clone());
        let types = matches!(args.action, Real::Type | Real::Keys);
        let to_focus = focus.clone();
        let outcome = self.on_desktop(move |d| me.lend(d, handle, &id, to_focus.as_ref(), &events, types)).await;
        let _ = self.with(|s| s.borrowed_now = false);
        self.changed();
        let outcome = outcome?;
        // It would not take the keyboard, so now the agent may click it.
        if focus.is_some()
            && outcome.as_ref().is_err_and(|e| e.code == "cannot_act")
            && let Some(reference) = &args.reference
        {
            self.with(|s| s.note_cannot_act(reference))?;
            return Err(Fail::new("cannot_act", "that control did not take the keyboard; click it with computer_input, then send the keys without a ref"));
        }
        let outcome = outcome?;
        let (after, cell) = self.state_of(target).await?;
        let mut result = json!({ "input": outcome.word, "changed": print != after });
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

    /// One borrowed step, event by event. Everything is put back when `lent` is dropped.
    /// `focus`: the control the keys are for.
    fn lend(&self, desktop: &dyn Desktop, handle: Handle, item: &str, focus: Option<&Control>, events: &[Input], types: bool) -> Result<Lent, Fail> {
        let _acting = self.acting();
        self.check_open()?;
        self.may_borrow()?;
        let mut lent = desktop.borrow(handle).map_err(fail)?;
        if let Some(control) = focus {
            // The person may have taken a while to answer.
            same(desktop, control)?;
            desktop.focus(control).map_err(fail)?;
            std::thread::sleep(self.pace * 4);
        }
        let mut typed_into = None;
        for event in events {
            // Stop sets this and then waits for the loop to notice and let go.
            self.check_open()?;
            self.may_borrow()?;
            self.with(|s| s.item(item).map(|_| ()).ok_or_else(|| Fail::new("not_shared", "that window is no longer shared")))??;
            if lent.person_acted() {
                return Ok(Lent { word: "interrupted", typed_into, keyboard_now: None });
            }
            if types && matches!(event, Input::Text(_) | Input::Key { down: true, .. }) {
                let focused = desktop.focused(handle);
                if focused.as_ref().is_some_and(|n| n.password) {
                    return Err(Fail::new("password", "a password field has the keyboard; ask the person to type it"));
                }
                // Read before the check in `send`, so it is only told when the window had the keyboard.
                if typed_into.is_none() && lent.has_keyboard() {
                    typed_into = focused.as_ref().map(outline::describe);
                }
            }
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
