//! A made-up desktop for tests: windows and controls that are set up in advance, and a record
//! of everything that was done to them.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use super::*;

#[derive(Debug, Default)]
pub struct State {
    pub windows: Vec<Window>,
    pub nodes: HashMap<u64, Vec<Node>>,
    pub done: Vec<String>,
    pub drawn: Vec<Piece>,
    /// Controls whose program refuses to be acted on.
    pub refuses: Vec<u64>,
    /// The person acts after this many borrowed events.
    pub person_acts_after: Option<usize>,
    /// Another window is in the way from this many borrowed events on.
    pub wrong_window_after: Option<usize>,
    pub focused: Option<Node>,
    pub at: Option<Node>,
    pub can_place: bool,
    pub held: Vec<String>,
    pub sent: usize,
    pub put_back: usize,
    pub locked: bool,
    /// What the program does once something was done to it.
    pub reactions: Vec<Reaction>,
    /// Reactions under way, with the readings left until they show.
    coming: Vec<Coming>,
    /// This control says something else in every reading.
    pub restless: Option<u64>,
    /// Controls get a new id in every reading, as on macOS.
    pub fresh_ids: bool,
    ids: HashMap<u64, u64>,
    pub reads: u64,
}

type Coming = (usize, fn(&mut State));

/// `then` shows after `readings` readings, once `to` was done: an entry of [`State::done`].
#[derive(Debug, Clone)]
pub struct Reaction {
    pub to: &'static str,
    pub readings: usize,
    pub then: fn(&mut State),
}

/// Ids given to readings start here, above those of the controls themselves.
const FRESH: u64 = 1_000_000;

impl State {
    fn did(&mut self, what: String) {
        let coming: Vec<_> = self.reactions.iter().filter(|r| r.to == what).map(|r| (r.readings, r.then)).collect();
        self.done.push(what);
        self.coming.extend(coming);
        self.show(0);
    }

    fn show(&mut self, read: usize) {
        let coming = std::mem::take(&mut self.coming).into_iter().map(|(n, then)| (n.saturating_sub(read), then));
        let (now, later): (Vec<Coming>, _) = coming.partition(|(n, _)| *n == 0);
        self.coming = later;
        now.into_iter().for_each(|(_, then)| then(self));
    }

    /// The control itself, whichever reading its id is from.
    fn own(&self, id: u64) -> Option<u64> {
        if id < FRESH { Some(id) } else { self.ids.get(&id).copied() }
    }

    /// Adds a control to a window.
    pub fn add(&mut self, window: u64, id: u64, role: &str, name: &str, actions: &[Do]) {
        self.nodes.entry(window).or_default().push(node(window, id, role, name, actions));
    }
}

fn node(window: u64, id: u64, role: &str, name: &str, actions: &[Do]) -> Node {
    Node {
        control: Control { id, window: Handle::Window(window), role: role.into(), name: name.into() },
        depth: 0,
        value: actions.contains(&Do::SetText).then(String::new),
        states: vec![],
        actions: actions.to_vec(),
        password: role == "password",
    }
}

#[derive(Clone)]
pub struct Fake(Arc<Mutex<State>>);

impl Default for Fake {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(State { can_place: true, ..Default::default() })))
    }
}

impl Fake {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A window with these controls: role, name and what each allows.
    pub fn window(&self, id: u64, title: &str, controls: &[(&str, &str, &[Do])]) {
        let handle = Handle::Window(id);
        let nodes = controls
            .iter()
            .enumerate()
            .map(|(i, (role, name, actions))| node(id, id * 100 + i as u64, role, name, actions))
            .collect();
        let mut state = self.state();
        state.windows.push(Window { handle, title: title.into(), app: "Test".into(), visible: true });
        state.nodes.insert(id, nodes);
    }

    pub fn close(&self, id: u64) {
        let mut state = self.state();
        state.windows.retain(|w| w.handle != Handle::Window(id));
        state.nodes.remove(&id);
    }

    pub fn done(&self) -> Vec<String> {
        self.state().done.clone()
    }

    fn find(&self, control: &Control) -> Result<Node> {
        let state = self.state();
        let own = state.own(control.id).ok_or(Trouble::Gone)?;
        let mut node = state.nodes.values().flatten().find(|n| n.control.id == own).cloned().ok_or(Trouble::Gone)?;
        node.control.id = control.id;
        Ok(node)
    }
}

impl Desktop for Fake {
    fn can(&self) -> Abilities {
        Abilities {
            read: Ability::Yes,
            pictures: Ability::Yes,
            place: if self.state().can_place { Ability::Yes } else { Ability::no("made up") },
            borrow: Ability::Yes,
            previews: true,
        }
    }

    fn windows(&self) -> Result<Vec<Window>> {
        Ok(self.state().windows.clone())
    }

    fn window(&self, of: Handle) -> Option<Window> {
        self.state().windows.iter().find(|w| w.handle == of).cloned()
    }

    fn bounds(&self, _of: Handle) -> Option<Rect> {
        Some(Rect::new(100, 100, 800, 600))
    }

    fn picture(&self, _of: Handle) -> Result<Picture> {
        Ok(Picture { width: 80, height: 60, rgba: vec![200; 80 * 60 * 4], area: Rect::new(100, 100, 800, 600) })
    }

    fn read(&self, of: Handle, within: Option<&Control>, limit: usize) -> Result<Reading> {
        let mut state = self.state();
        state.reads += 1;
        state.show(1);
        let id = match of {
            Handle::Window(id) => id,
            Handle::Screen => match state.windows.first().map(|w| w.handle) {
                Some(Handle::Window(id)) => id,
                _ => return Err(Trouble::Gone),
            },
        };
        let within = within.map(|w| state.own(w.id));
        let all = state.nodes.get(&id).ok_or(Trouble::Gone)?;
        let mut nodes: Vec<Node> = all.iter().filter(|n| within.is_none_or(|w| w == Some(n.control.id))).take(limit).cloned().collect();
        let truncated = within.is_none() && nodes.len() < all.len();
        for node in &mut nodes {
            if state.restless == Some(node.control.id) {
                node.value = Some(state.reads.to_string());
            }
            if state.fresh_ids {
                let id = FRESH + state.ids.len() as u64 + state.reads * 1_000;
                state.ids.insert(id, node.control.id);
                node.control.id = id;
            }
        }
        Ok(Reading { truncated, nodes })
    }

    fn again(&self, control: &Control) -> Result<Node> {
        self.find(control)
    }

    fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()> {
        let mut state = self.state();
        let own = state.own(on.id).ok_or(Trouble::Gone)?;
        if state.refuses.contains(&own) {
            return Err(Trouble::CannotAct);
        }
        if let Some(text) = text
            && let Some(node) = state.nodes.values_mut().flatten().find(|n| n.control.id == own)
        {
            node.value = Some(text.into());
        }
        state.did(match text {
            Some(text) => format!("{} {} {text}", action.word(), on.name),
            None => format!("{} {}", action.word(), on.name),
        });
        Ok(())
    }

    fn focus(&self, on: &Control) -> Result<()> {
        let node = self.find(on)?;
        let mut state = self.state();
        if state.own(on.id).is_some_and(|own| state.refuses.contains(&own)) {
            return Err(Trouble::CannotAct);
        }
        state.focused = Some(node);
        state.did(format!("focus {}", on.name));
        Ok(())
    }

    fn place(&self, of: &Control) -> Option<Rect> {
        let state = self.state();
        let own = state.own(of.id)?;
        (state.can_place && state.nodes.values().flatten().any(|n| n.control.id == own))
            .then(|| Rect::new(100 + (own % 100) as i32 * 50, 200, 40, 20))
    }

    fn at(&self, _of: Handle, _x: i32, _y: i32) -> Option<Node> {
        self.state().at.clone()
    }

    fn focused(&self, _of: Handle) -> Option<Node> {
        self.state().focused.clone()
    }

    fn borrow(&self, _of: Handle) -> Result<Box<dyn Borrowed>> {
        self.state().sent = 0;
        Ok(Box::new(Lent(self.clone())))
    }

    fn draw(&self, pieces: &[Piece]) {
        self.state().drawn = pieces.to_vec();
    }

    fn ask_permission(&self, _which: Permission) {}

    fn let_go(&self, controls: Vec<u64>) {
        self.state().ids.retain(|id, _| !controls.contains(id));
    }

    fn locked(&self) -> bool {
        self.state().locked
    }
}

struct Lent(Fake);

impl Borrowed for Lent {
    fn has_keyboard(&self) -> bool {
        let state = self.0.state();
        state.wrong_window_after.is_none_or(|n| state.sent < n)
    }

    fn send(&mut self, input: &Input) -> Result<()> {
        let mut state = self.0.state();
        if state.wrong_window_after.is_some_and(|n| state.sent >= n) {
            return Err(Trouble::WrongWindow);
        }
        state.sent += 1;
        let held = match input {
            Input::Button { button, down } => Some((format!("{button:?}"), *down)),
            Input::Key { key, down } => Some((format!("{key:?}"), *down)),
            _ => None,
        };
        match held {
            Some((what, true)) => state.held.push(what),
            Some((what, false)) => state.held.retain(|h| *h != what),
            None => {}
        }
        state.did(format!("input {input:?}"));
        Ok(())
    }

    fn person_acted(&mut self) -> bool {
        let state = self.0.state();
        state.person_acts_after.is_some_and(|n| state.sent >= n)
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.held.clear();
        state.put_back += 1;
    }
}
