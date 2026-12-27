//! One companion session: whose it is, what is shared, what the person allowed, and what the
//! agent has read. At most one exists, and ending it drops all of this.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::Serialize;
use tokio::sync::oneshot;

use super::outline::Ref;
use super::platform::{Control, Handle, Rect};
use super::rules::Asked;
use crate::browser::{Key, tools::Fail};

pub const MAX_MARKS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Consent {
    #[default]
    None,
    Allowed,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub app: String,
    pub visible: bool,
    #[serde(skip)]
    pub handle: Handle,
}

/// A control the agent was told about.
#[derive(Debug, Clone)]
pub struct Known {
    pub item: String,
    pub control: Control,
    pub password: bool,
    /// The program refused to be acted on here, so borrowing may be tried.
    pub cannot_act: bool,
    /// The only one of its kind and name when it was read, so it can be found again after the
    /// program has drawn it anew.
    pub only_one: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub item: String,
    pub reference: String,
    pub control: Control,
    pub label: String,
}

/// How the last picture of an item maps to the desktop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub area: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    Control,
    Borrow,
    Sends,
    Deletes,
    Unknown,
    Step,
}

impl From<Asked> for QuestionKind {
    fn from(asked: Asked) -> Self {
        match asked {
            Asked::Sends => Self::Sends,
            Asked::Deletes => Self::Deletes,
            Asked::Unknown => Self::Unknown,
        }
    }
}

/// What the island asks the person. The words are the island's; this names what it is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub id: u64,
    pub kind: QuestionKind,
    /// What would be done: `press`, `set_text`, `keys`, ….
    pub action: String,
    /// The control's name, or the keys or text.
    pub on: String,
    /// The window it is in.
    pub window: String,
    /// The agent's own words: a step for the person, or why it needs the mouse.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Stopped,
}

pub struct Session {
    pub key: Key,
    pub account: String,
    pub shared: Vec<Item>,
    /// Windows named to the agent while the entire screen is shared.
    pub on_screen: HashMap<String, Item>,
    pub control: Consent,
    pub borrowing: Consent,
    pub borrowed_now: bool,
    /// Stop was pressed, and the person has not asked for anything since.
    pub halted: bool,
    refs: HashMap<String, Known>,
    order: VecDeque<String>,
    pub next_ref: u64,
    next_item: u64,
    next_question: u64,
    pub marks: Vec<Mark>,
    pub cursor: Option<Control>,
    pub shots: HashMap<String, Shot>,
    /// What a cancelled list of steps had done, until the agent's next call is told.
    pub cut_off: Option<String>,
    pub question: Option<Question>,
    waiting: Option<oneshot::Sender<Answer>>,
}

/// Refs kept; older ones read as stale.
const MAX_REFS: usize = 4_000;

impl Session {
    pub fn new(key: Key, account: String) -> Self {
        Self {
            key,
            account,
            shared: vec![],
            on_screen: HashMap::new(),
            control: Consent::None,
            borrowing: Consent::None,
            borrowed_now: false,
            halted: false,
            refs: HashMap::new(),
            order: VecDeque::new(),
            next_ref: 1,
            next_item: 1,
            next_question: 1,
            marks: vec![],
            cursor: None,
            shots: HashMap::new(),
            cut_off: None,
            question: None,
            waiting: None,
        }
    }

    /// Goes on in another conversation, which knows nothing of what the last one read or drew. It
    /// stays halted until the person says something there, so no late step of the last one runs.
    pub fn move_to(&mut self, key: Key) {
        self.halt();
        self.key = key;
        self.refs.clear();
        self.order.clear();
        self.marks.clear();
        self.shots.clear();
        self.cut_off = None;
        self.on_screen.clear();
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.shared.iter().find(|i| i.id == id).or_else(|| self.on_screen.get(id))
    }

    pub fn shares_screen(&self) -> bool {
        self.shared.iter().any(|i| i.handle == Handle::Screen)
    }

    fn number(&mut self) -> String {
        let id = format!("w{}", self.next_item);
        self.next_item += 1;
        id
    }

    /// Makes exactly these the shared items. Ones already shared keep their id; the entire
    /// screen goes alone.
    pub fn share(&mut self, windows: Vec<super::platform::Window>) {
        let screen = windows.iter().any(|w| w.handle == Handle::Screen);
        let before = std::mem::take(&mut self.shared);
        for window in windows {
            if (window.handle == Handle::Screen) != screen || self.shared.iter().any(|i| i.handle == window.handle) {
                continue;
            }
            let kept = before.iter().find(|i| i.handle == window.handle).map(|i| i.id.clone());
            let id = match kept {
                Some(id) => id,
                None if screen => "screen".into(),
                None => self.number(),
            };
            self.shared.push(Item {
                id,
                kind: if screen { "screen" } else { "window" },
                title: window.title,
                app: window.app,
                visible: window.visible,
                handle: window.handle,
            });
        }
        self.drop_unshared();
    }

    pub fn unshare(&mut self, id: &str) {
        self.shared.retain(|i| i.id != id);
        self.drop_unshared();
    }

    /// Nothing about an item that is no longer shared is kept.
    fn drop_unshared(&mut self) {
        if !self.shares_screen() {
            self.on_screen.clear();
        }
        let left: HashSet<String> = self.shared.iter().map(|i| i.id.clone()).chain(self.on_screen.keys().cloned()).collect();
        self.refs.retain(|_, known| left.contains(&known.item));
        self.order.retain(|r| self.refs.contains_key(r));
        self.marks.retain(|m| left.contains(&m.item));
        self.shots.retain(|id, _| left.contains(id));
        if let Some(cursor) = &self.cursor
            && !self.shared.iter().chain(self.on_screen.values()).any(|i| i.handle == cursor.window)
        {
            self.cursor = None;
        }
    }

    /// The windows on a shared screen, under ids that stay the same while they are open.
    pub fn name_windows(&mut self, windows: Vec<super::platform::Window>) -> Vec<Item> {
        let mut named = HashMap::new();
        let mut order = vec![];
        for window in windows {
            let id = match self.on_screen.values().find(|i| i.handle == window.handle) {
                Some(item) => item.id.clone(),
                None => self.number(),
            };
            let item = Item { id: id.clone(), kind: "window", title: window.title, app: window.app, visible: window.visible, handle: window.handle };
            order.push(item.clone());
            named.insert(id, item);
        }
        self.on_screen = named;
        order
    }

    pub fn remember(&mut self, item: &str, refs: Vec<Ref>, next: u64) {
        self.next_ref = next;
        for Ref { reference, control, password, only_one } in refs {
            self.order.push_back(reference.clone());
            self.refs.insert(reference, Known { item: item.into(), control, password, cannot_act: false, only_one });
        }
        while self.order.len() > MAX_REFS {
            if let Some(oldest) = self.order.pop_front() {
                self.refs.remove(&oldest);
            }
        }
    }

    /// Leaves in `ids` only the controls the session has no use for.
    pub fn keep_known(&self, ids: &mut Vec<u64>) {
        let known = self.refs.values().map(|k| k.control.id);
        let shown = self.marks.iter().map(|m| m.control.id).chain(self.cursor.iter().map(|c| c.id));
        let used: HashSet<u64> = known.chain(shown).collect();
        ids.retain(|id| !used.contains(id));
    }

    pub fn known(&self, reference: &str) -> Result<Known, Fail> {
        let known = self
            .refs
            .get(reference)
            .ok_or_else(|| Fail::new("stale_ref", format!("{reference} is not a control you have read; look again")))?;
        if self.item(&known.item).is_none() {
            return Err(Fail::new("not_shared", "that window is no longer shared"));
        }
        Ok(known.clone())
    }

    pub fn note_cannot_act(&mut self, reference: &str) {
        if let Some(known) = self.refs.get_mut(reference) {
            known.cannot_act = true;
        }
    }

    pub fn mark(&mut self, mark: Mark) {
        self.marks.retain(|m| m.control.id != mark.control.id);
        self.marks.push(mark);
        if self.marks.len() > MAX_MARKS {
            self.marks.remove(0);
        }
    }

    pub fn ask(&mut self, kind: QuestionKind, action: &str, on: &str, window: &str, text: &str) -> (u64, oneshot::Receiver<Answer>) {
        let (tx, rx) = oneshot::channel();
        let id = self.next_question;
        self.next_question += 1;
        self.question = Some(Question { id, kind, action: action.into(), on: on.into(), window: window.into(), text: text.into() });
        self.waiting = Some(tx);
        (id, rx)
    }

    /// Passes the answer to the call that waits; `false` for a question that is gone.
    pub fn answer(&mut self, id: u64, answer: Answer) -> bool {
        if self.question.as_ref().is_none_or(|q| q.id != id) {
            return false;
        }
        self.question = None;
        self.waiting.take().is_some_and(|tx| tx.send(answer).is_ok())
    }

    pub fn halt(&mut self) {
        self.halted = true;
        self.cursor = None;
        self.question = None;
        if let Some(tx) = self.waiting.take() {
            let _ = tx.send(Answer::Stopped);
        }
    }

    /// The person asked for something, so the agent may work again and old marks go.
    pub fn resume(&mut self) {
        self.halted = false;
        self.marks.clear();
        self.cursor = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::platform::Window;

    fn session() -> Session {
        Session::new(Key { agent_id: "a".into(), topic_id: "t".into() }, "local".into())
    }

    fn window(id: u64) -> Window {
        Window { handle: Handle::Window(id), title: format!("W{id}"), app: "App".into(), visible: true }
    }

    fn screen() -> Window {
        Window { handle: Handle::Screen, title: "Entire screen".into(), app: String::new(), visible: true }
    }

    fn control(id: u64, window: u64) -> Control {
        Control { id, window: Handle::Window(window), role: "button".into(), name: "Go".into() }
    }

    fn seen(reference: &str, control: Control) -> Ref {
        Ref { reference: reference.into(), control, password: false, only_one: true }
    }

    fn ids(s: &Session) -> Vec<&str> {
        s.shared.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn the_screen_and_windows_exclude_each_other_and_ids_are_not_reused() {
        let mut s = session();
        s.share(vec![window(1), window(2)]);
        assert_eq!(ids(&s), ["w1", "w2"]);
        s.share(vec![window(2), window(3)]);
        assert_eq!(ids(&s), ["w2", "w3"], "one that stays shared keeps its id");
        s.share(vec![window(1), screen()]);
        assert_eq!(ids(&s), ["screen"]);
        s.share(vec![window(1)]);
        assert_eq!(ids(&s), ["w4"]);
    }

    #[test]
    fn what_was_read_goes_with_the_window() {
        let mut s = session();
        s.share(vec![window(1), window(2)]);
        s.remember("w1", vec![seen("c1", control(1, 1))], 2);
        s.remember("w2", vec![seen("c2", control(2, 2))], 3);
        s.mark(Mark { item: "w1".into(), reference: "c1".into(), control: control(1, 1), label: "x".into() });
        s.cursor = Some(control(1, 1));
        s.unshare("w1");
        assert_eq!(s.known("c1").unwrap_err().code, "stale_ref");
        assert!(s.known("c2").is_ok());
        assert!(s.marks.is_empty() && s.cursor.is_none());
    }

    #[test]
    fn windows_of_a_shared_screen_go_when_it_does() {
        let mut s = session();
        s.share(vec![screen()]);
        let named = s.name_windows(vec![window(1), window(2)]);
        assert_eq!(s.name_windows(vec![window(2)])[0].id, named[1].id, "same id while open");
        s.remember(&named[1].id, vec![seen("c1", control(1, 2))], 2);
        assert!(s.known("c1").is_ok());
        s.share(vec![window(9)]);
        assert!(s.known("c1").is_err() && s.on_screen.is_empty());
    }

    #[test]
    fn a_question_is_answered_once_and_stop_answers_it_too() {
        let mut s = session();
        let (id, mut rx) = s.ask(QuestionKind::Control, "", "", "", "");
        assert!(!s.answer(id + 1, Answer::Yes), "another question's answer");
        assert!(s.answer(id, Answer::Yes) && !s.answer(id, Answer::Yes));
        assert_eq!(rx.try_recv(), Ok(Answer::Yes));
        let (_, mut rx) = s.ask(QuestionKind::Step, "", "", "", "");
        s.control = Consent::Allowed;
        s.halt();
        assert_eq!(rx.try_recv(), Ok(Answer::Stopped));
        assert!(s.halted && s.question.is_none());
        assert_eq!(s.control, Consent::Allowed, "Stop takes nothing back");
        s.resume();
        assert!(!s.halted);
    }

    #[test]
    fn marks_are_few() {
        let mut s = session();
        for i in 0..8 {
            s.mark(Mark { item: "w1".into(), reference: format!("c{i}"), control: control(i, 1), label: String::new() });
        }
        assert_eq!(s.marks.len(), MAX_MARKS);
        assert_eq!(s.marks[0].control.id, 3);
    }
}
