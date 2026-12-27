//! Reading and acting on Linux, under X11 and Wayland alike, through AT-SPI.

use std::{collections::HashMap, future::Future, time::Duration};

use ::atspi::{
    AccessibilityConnection, Action, CoordType, Interface, ObjectRefOwned, Role, ScrollType, State,
    proxy::{accessible::AccessibleProxy, proxy_ext::ProxyExt},
    zbus,
};
use futures_util::{StreamExt, stream};

use super::{worker::Worker, *};

/// How long another program may take to answer.
const ANSWER: Duration = Duration::from_secs(5);
/// Questions on their way at the same time; each takes a trip over the bus.
const AT_ONCE: usize = 32;

/// A window as its program describes it.
#[derive(Debug, Clone)]
pub struct Top {
    pub object: ObjectRefOwned,
    pub pid: u32,
    pub title: String,
    pub app: String,
    pub active: bool,
    pub visible: bool,
}

pub struct Reader(Worker<Books>);

struct Books {
    runtime: Option<tokio::runtime::Runtime>,
    bus: Option<AccessibilityConnection>,
    known: HashMap<u64, ObjectRefOwned>,
    next: u64,
    /// We switched the desktop's accessibility on, so we switch it off again.
    switched: bool,
}

fn trouble(e: impl std::fmt::Display) -> Trouble {
    let text = e.to_string();
    if ["UnknownObject", "ServiceUnknown", "NoReply", "Disconnected"].iter().any(|gone| text.contains(gone)) {
        Trouble::Gone
    } else if text.contains("UnknownMethod") || text.contains("UnknownInterface") || text.contains("NotSupported") {
        Trouble::CannotAct
    } else {
        Trouble::Failed(text)
    }
}

async fn soon<T>(what: impl Future<Output = T>) -> Result<T> {
    tokio::time::timeout(ANSWER, what).await.map_err(|_| Trouble::Failed("the program did not answer".into()))
}

fn role(of: Role) -> &'static str {
    match of {
        Role::Button | Role::ToggleButton => "button",
        Role::CheckBox => "checkbox",
        Role::ComboBox => "combobox",
        Role::Entry | Role::PasswordText | Role::Terminal => "edit",
        Role::Link => "link",
        Role::Image | Role::Icon => "image",
        Role::ListItem => "listitem",
        Role::List | Role::ListBox => "list",
        Role::Menu | Role::MenuItem | Role::CheckMenuItem | Role::RadioMenuItem => "menuitem",
        Role::MenuBar | Role::PopupMenu => "menu",
        Role::ProgressBar => "progress",
        Role::RadioButton => "radio",
        Role::ScrollBar => "scrollbar",
        Role::Slider => "slider",
        Role::SpinButton => "spinner",
        Role::StatusBar => "status",
        Role::PageTabList => "tabs",
        Role::PageTab => "tab",
        Role::Label | Role::Static | Role::Paragraph | Role::Text => "text",
        Role::Heading => "header",
        Role::ToolBar => "toolbar",
        Role::Tree | Role::TreeTable => "tree",
        Role::TreeItem => "treeitem",
        Role::Table => "table",
        Role::TableCell => "cell",
        Role::TableRow => "row",
        Role::DocumentFrame | Role::DocumentWeb | Role::DocumentText => "document",
        Role::Frame | Role::Dialog | Role::Alert | Role::FileChooser | Role::Window => "window",
        Role::Separator => "separator",
        Role::Panel | Role::Filler | Role::ScrollPane | Role::Viewport | Role::SplitPane => "pane",
        Role::Section | Role::Grouping => "group",
        _ => "custom",
    }
}

/// The step of an action list that does what a click does.
fn press_index(actions: &[Action]) -> Option<i32> {
    const PRESS: [&str; 7] = ["click", "press", "activate", "jump", "open", "push", "select"];
    PRESS.iter().find_map(|name| actions.iter().position(|a| a.name.to_lowercase().contains(name))).map(|i| i as i32)
}

async fn proxy<'a>(bus: &'a zbus::Connection, of: &ObjectRefOwned) -> Result<AccessibleProxy<'a>> {
    let name = of.name().ok_or(Trouble::Gone)?.to_owned();
    AccessibleProxy::builder(bus)
        .destination(name)
        .and_then(|b| b.path(of.path().to_owned()))
        .map_err(trouble)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
        .map_err(trouble)
}

/// A control as it is now, without an id yet.
async fn node(bus: &zbus::Connection, of: &ObjectRefOwned, window: Handle, depth: u16) -> Result<Node> {
    let it = proxy(bus, of).await?;
    let (kind, states, name, faces) =
        tokio::join!(it.get_role(), it.get_state(), it.name(), it.get_interfaces());
    let (kind, state) = (kind.map_err(trouble)?, states.map_err(trouble)?);
    if state.contains(State::Defunct) {
        return Err(Trouble::Gone);
    }
    let faces = faces.unwrap_or_default();
    let mut name = name.unwrap_or_default();
    if name.is_empty() {
        name = it.description().await.unwrap_or_default();
    }
    let mut role = role(kind);
    let password = kind == Role::PasswordText;
    let editable = state.contains(State::Editable) && faces.contains(Interface::EditableText);
    if role == "text" && editable {
        role = "edit";
    }
    let faced = it.proxies().await.map_err(trouble)?;

    let offers = match faces.contains(Interface::Action) {
        true => match faced.action().await {
            Ok(action) => action.get_actions().await.unwrap_or_default(),
            Err(_) => vec![],
        },
        false => vec![],
    };
    let presses = press_index(&offers).is_some();
    let enabled = state.contains(State::Enabled) || state.contains(State::Sensitive);
    let toggles = role == "checkbox" || state.contains(State::Checkable) && role != "radio";
    let selects = state.contains(State::Selectable) || role == "radio";
    let mut states = vec![];
    if toggles {
        states.push(match (state.contains(State::Indeterminate), state.contains(State::Checked)) {
            (true, _) => "partly on",
            (_, true) => "on",
            _ => "off",
        });
    }
    if state.contains(State::Selected) || (role == "radio" && state.contains(State::Checked)) {
        states.push("selected");
    }
    if state.contains(State::Expandable) {
        states.push(if state.contains(State::Expanded) { "expanded" } else { "collapsed" });
    }
    let mut can = vec![];
    if enabled {
        if presses {
            can.push(if toggles { Do::Toggle } else { Do::Press });
        }
        let number = faces.contains(Interface::Value) && matches!(role, "slider" | "spinner");
        if !password && (editable || number) {
            can.push(Do::SetText);
        }
        if selects {
            can.push(Do::Select);
        }
        if state.contains(State::Expandable) && presses {
            can.extend([Do::Expand, Do::Collapse]);
        }
    } else {
        states.push("disabled");
    }
    if !state.contains(State::Showing) {
        states.push(OFF_SCREEN);
        if faces.contains(Interface::Component) {
            can.push(Do::ScrollTo);
        }
    }
    if state.contains(State::Focused) {
        states.push("focused");
    }
    let value = if password {
        None
    } else if faces.contains(Interface::Text) && matches!(role, "edit" | "document" | "text" | "combobox") {
        match faced.text().await {
            Ok(text) => text.get_text(0, 4_000).await.ok(),
            Err(_) => None,
        }
    } else if faces.contains(Interface::Value) {
        match faced.value().await {
            Ok(value) => value.current_value().await.ok().map(|v| v.to_string()),
            Err(_) => None,
        }
    } else {
        None
    };
    // Plain text is its own name, as on the other systems.
    let value = if role == "text" && name.is_empty() {
        name = value.unwrap_or_default();
        None
    } else {
        value.filter(|v| *v != name)
    };
    Ok(Node {
        control: Control { id: 0, window, role: role.into(), name },
        depth,
        value,
        states,
        actions: can,
        password,
    })
}

struct Branch {
    object: ObjectRefOwned,
    node: Node,
    children: Vec<usize>,
}

/// Reads level by level, so that many questions are on their way at once, and returns the
/// controls in reading order.
async fn tree(bus: &zbus::Connection, root: &ObjectRefOwned, window: Handle, limit: usize) -> Result<(Vec<(ObjectRefOwned, Node)>, bool)> {
    let first = soon(node(bus, root, window, 0)).await??;
    let mut all = vec![Branch { object: root.clone(), node: first, children: vec![] }];
    let mut level = vec![0usize];
    let mut truncated = false;
    let until = tokio::time::Instant::now() + Duration::from_secs(12);
    for depth in 1..60u16 {
        let parents: Vec<_> = level.iter().map(|i| (*i, all[*i].object.clone())).collect();
        let children: Vec<(usize, Vec<ObjectRefOwned>)> = stream::iter(parents)
            .map(|(i, object)| async move {
                let list = async { proxy(bus, &object).await?.get_children().await.map_err(trouble) };
                (i, soon(list).await.and_then(|l| l).unwrap_or_default())
            })
            .buffered(AT_ONCE)
            .collect()
            .await;
        let mut wanted: Vec<(usize, ObjectRefOwned)> =
            children.into_iter().flat_map(|(i, list)| list.into_iter().filter(|o| !o.is_null()).map(move |o| (i, o))).collect();
        if wanted.is_empty() {
            break;
        }
        let room = limit.saturating_sub(all.len());
        if wanted.len() > room || tokio::time::Instant::now() > until {
            truncated = true;
            wanted.truncate(if tokio::time::Instant::now() > until { 0 } else { room });
        }
        let read: Vec<_> = stream::iter(wanted)
            .map(|(parent, object)| async move {
                let read = soon(node(bus, &object, window, depth)).await.and_then(|n| n);
                (parent, object, read)
            })
            .buffered(AT_ONCE)
            .collect()
            .await;
        level.clear();
        for (parent, object, read) in read {
            // One control that went away meanwhile is no reason to give up on the rest.
            let Ok(node) = read else { continue };
            let here = all.len();
            all.push(Branch { object, node, children: vec![] });
            all[parent].children.push(here);
            level.push(here);
        }
        if truncated {
            break;
        }
    }
    let mut order = vec![];
    let mut next = vec![0usize];
    while let Some(i) = next.pop() {
        order.push(i);
        next.extend(all[i].children.iter().rev());
    }
    Ok((order.into_iter().map(|i| (all[i].object.clone(), all[i].node.clone())).collect(), truncated))
}

impl Books {
    fn start() -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .inspect_err(|e| tracing::error!("companion: accessibility did not start: {e}"))
            .ok();
        Self { runtime, bus: None, known: HashMap::new(), next: 0, switched: false }
    }

    fn block<T, F: Future<Output = Result<T>>>(&mut self, f: impl FnOnce(zbus::Connection, HashMap<u64, ObjectRefOwned>) -> F) -> Result<T> {
        let Some(runtime) = &self.runtime else { return Err(Trouble::Failed("accessibility did not start".into())) };
        if self.bus.is_none() {
            let none = |_| Trouble::NotAllowed("this desktop has no accessibility service (at-spi2-core)".into());
            let (bus, switched) = runtime.block_on(async {
                let was_on = ::atspi::connection::read_session_accessibility().await.unwrap_or(true);
                if !was_on {
                    let _ = ::atspi::connection::set_session_accessibility(true).await;
                }
                Ok::<_, Trouble>((AccessibilityConnection::new().await.map_err(none)?, !was_on))
            })?;
            self.bus = Some(bus);
            self.switched = switched;
        }
        let Some(bus) = &self.bus else { return Err(Trouble::Gone) };
        runtime.block_on(f(bus.connection().clone(), self.known.clone()))
    }

    fn object(&self, id: u64) -> Result<ObjectRefOwned> {
        self.known.get(&id).cloned().ok_or(Trouble::Gone)
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self(Worker::new("companion-reader", Books::start))
    }
}

impl Reader {
    /// Every window of every program that describes itself, without Vizier's.
    pub fn tops(&self) -> Result<Vec<Top>> {
        self.0.ask(|books| {
            let Some(_) = books.runtime else { return Err(Trouble::Gone) };
            books.block(|bus, _| async move {
                let registry = AccessibleProxy::builder(&bus)
                    .destination("org.a11y.atspi.Registry")
                    .and_then(|b| b.path("/org/a11y/atspi/accessible/root"))
                    .map_err(trouble)?
                    .build()
                    .await
                    .map_err(trouble)?;
                let apps = soon(registry.get_children()).await?.map_err(trouble)?;
                let bus = &bus;
                let found: Vec<Vec<Top>> = stream::iter(apps)
                    .map(|app| async move { soon(windows_of(bus, app)).await.and_then(|w| w).unwrap_or_default() })
                    .buffered(AT_ONCE)
                    .collect()
                    .await;
                Ok(found.into_iter().flatten().collect())
            })
        })?
    }

    pub fn read(&self, top: &Top, window: Handle, within: Option<u64>, limit: usize) -> Result<Reading> {
        let top = top.object.clone();
        self.0.ask(move |books| {
            if books.known.len() > 60_000 {
                books.known.clear();
            }
            let root = match within {
                Some(id) => books.object(id)?,
                None => top,
            };
            let (nodes, truncated) = books.block(|bus, _| async move { tree(&bus, &root, window, limit).await })?;
            let nodes = nodes
                .into_iter()
                .map(|(object, mut node)| {
                    books.next += 1;
                    node.control.id = books.next;
                    books.known.insert(books.next, object);
                    node
                })
                .collect();
            Ok(Reading { nodes, truncated })
        })?
    }

    pub fn again(&self, control: &Control) -> Result<Node> {
        let control = control.clone();
        self.0.ask(move |books| {
            let object = books.object(control.id)?;
            let (window, id) = (control.window, control.id);
            let mut node = books.block(|bus, _| async move { soon(node(&bus, &object, window, 0)).await? })?;
            node.control.id = id;
            Ok(node)
        })?
    }

    pub fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()> {
        let (on, text) = (on.clone(), text.unwrap_or_default().to_owned());
        self.0.ask(move |books| {
            let object = books.object(on.id)?;
            books.block(|bus, _| async move { act(&bus, &object, action, &text).await })
        })?
    }

    pub fn focus(&self, id: u64) -> Result<()> {
        self.0.ask(move |books| {
            let object = books.object(id)?;
            books.block(|bus, _| async move {
                let it = proxy(&bus, &object).await?;
                let component = it.proxies().await.map_err(trouble)?.component().await.map_err(|_| Trouble::CannotAct)?;
                let took = soon(component.grab_focus()).await?.map_err(trouble)?;
                if took { Ok(()) } else { Err(Trouble::CannotAct) }
            })
        })?
    }

    /// Where a control is, counted from the top left of its window.
    pub fn place(&self, id: u64) -> Option<Rect> {
        self.0
            .ask(move |books| {
                let object = books.object(id)?;
                books.block(|bus, _| async move {
                    let it = proxy(&bus, &object).await?;
                    if !it.get_state().await.map_err(trouble)?.contains(State::Showing) {
                        return Err(Trouble::Gone);
                    }
                    let component = it.proxies().await.map_err(trouble)?.component().await.map_err(trouble)?;
                    let (x, y, w, h) = soon(component.get_extents(CoordType::Window)).await?.map_err(trouble)?;
                    Ok(Rect::new(x, y, w, h))
                })
            })
            .ok()?
            .ok()
            .filter(|r| !r.is_empty())
    }

    /// The control of a window that has the keyboard.
    pub fn focused(&self, top: &Top, window: Handle) -> Option<Node> {
        self.read(top, window, None, 4_000).ok()?.nodes.into_iter().rev().find(|n| n.states.contains(&"focused"))
    }

    /// The innermost control at a point of a window.
    pub fn at(&self, top: &Top, window: Handle, x: i32, y: i32) -> Option<Node> {
        let top = top.object.clone();
        self.0
            .ask(move |books| {
                books.block(|bus, _| async move {
                    let mut here = top;
                    for _ in 0..40 {
                        let it = proxy(&bus, &here).await?;
                        let Ok(faces) = it.proxies().await else { break };
                        let Ok(component) = faces.component().await else { break };
                        match soon(component.get_accessible_at_point(x, y, CoordType::Window)).await? {
                            Ok(inner) if !inner.is_null() && inner != here => here = inner,
                            _ => break,
                        }
                    }
                    soon(node(&bus, &here, window, 0)).await?
                })
            })
            .ok()?
            .ok()
    }

    pub fn locked(&self) -> bool {
        self.0
            .ask(|books| {
                books.block(|_, _| async {
                    let system = zbus::Connection::system().await.map_err(trouble)?;
                    let session = zbus::Proxy::new(
                        &system,
                        "org.freedesktop.login1",
                        "/org/freedesktop/login1/session/auto",
                        "org.freedesktop.login1.Session",
                    )
                    .await
                    .map_err(trouble)?;
                    session.get_property::<bool>("LockedHint").await.map_err(trouble)
                })
            })
            .is_ok_and(|locked| locked == Ok(true))
    }

    pub fn let_go(&self, controls: Vec<u64>) {
        let _ = self.0.ask(move |books| {
            for id in &controls {
                books.known.remove(id);
            }
        });
    }

    pub fn forget(&self) {
        let _ = self.0.ask(|books| {
            books.known.clear();
            books.bus = None;
            if std::mem::take(&mut books.switched)
                && let Some(runtime) = &books.runtime
            {
                let _ = runtime.block_on(::atspi::connection::set_session_accessibility(false));
            }
        });
    }
}

async fn windows_of(bus: &zbus::Connection, app: ObjectRefOwned) -> Result<Vec<Top>> {
    let name = app.name().ok_or(Trouble::Gone)?.to_owned();
    let dbus = zbus::fdo::DBusProxy::new(bus).await.map_err(trouble)?;
    let pid = dbus.get_connection_unix_process_id(name.into()).await.unwrap_or(0);
    if pid == std::process::id() {
        return Ok(vec![]);
    }
    let it = proxy(bus, &app).await?;
    let program = it.name().await.unwrap_or_default();
    let mut out = vec![];
    for object in it.get_children().await.map_err(trouble)?.into_iter().filter(|o| !o.is_null()) {
        let window = proxy(bus, &object).await?;
        let (role, state, title) = tokio::join!(window.get_role(), window.get_state(), window.name());
        let (Ok(role), Ok(state), Ok(title)) = (role, state, title) else { continue };
        if matches!(role, Role::Frame | Role::Dialog | Role::Window) && !title.is_empty() {
            let visible = state.contains(State::Showing) && !state.contains(State::Iconified);
            out.push(Top { object, pid, title, app: program.clone(), active: state.contains(State::Active), visible });
        }
    }
    Ok(out)
}

async fn act(bus: &zbus::Connection, on: &ObjectRefOwned, action: Do, text: &str) -> Result<()> {
    let it = proxy(bus, on).await?;
    let faces = it.proxies().await.map_err(trouble)?;
    let state = it.get_state().await.map_err(trouble)?;
    let done = match action {
        Do::Expand if state.contains(State::Expanded) => true,
        Do::Collapse if !state.contains(State::Expanded) => true,
        Do::Press | Do::Toggle | Do::Expand | Do::Collapse => {
            let actions = faces.action().await.map_err(trouble)?;
            let list = actions.get_actions().await.map_err(trouble)?;
            let index = press_index(&list).ok_or(Trouble::CannotAct)?;
            // A button that opens a dialog may answer only once the dialog is closed.
            match tokio::time::timeout(ANSWER, actions.do_action(index)).await {
                Ok(done) => done.map_err(trouble)?,
                Err(_) => true,
            }
        }
        Do::SetText => match faces.editable_text().await {
            Ok(field) => soon(field.set_text_contents(text)).await?.map_err(trouble)?,
            Err(_) => {
                let number = text.trim().parse::<f64>().map_err(|_| Trouble::Failed("that control takes a number".into()))?;
                faces.value().await.map_err(trouble)?.set_current_value(number).await.map_err(trouble)?;
                true
            }
        },
        Do::Select => {
            let index = it.get_index_in_parent().await.map_err(trouble)?;
            let parent = proxy(bus, &it.parent().await.map_err(trouble)?).await?;
            match parent.proxies().await.map_err(trouble)?.selection().await {
                Ok(selection) => selection.select_child(index).await.map_err(trouble)?,
                Err(_) => faces.action().await.map_err(trouble)?.do_action(0).await.map_err(trouble)?,
            }
        }
        Do::ScrollTo => faces.component().await.map_err(trouble)?.scroll_to(ScrollType::Anywhere).await.map_err(trouble)?,
    };
    if done { Ok(()) } else { Err(Trouble::CannotAct) }
}
