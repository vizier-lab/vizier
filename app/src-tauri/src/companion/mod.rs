//! Companion mode: an agent in a small island over the person's other programs, which sees only
//! what they share, shows them where to look, and clicks and types for them once allowed.
//!
//! The rules are kept here, in the app, and not in the island's page or by the agent. The
//! session ([`session`]), what is asked first ([`rules`]), the tools ([`tools`]), what is read
//! ([`outline`]) and drawn ([`overlay`]) are plain Rust, tested against a made-up desktop. The
//! system's part is behind [`platform::Desktop`]. The island's window is behind the `shell` feature.

pub mod changes;
pub mod find;
pub mod outline;
pub mod overlay;
pub mod platform;
pub mod rules;
pub mod session;
pub mod steps;
pub mod tools;

#[cfg(feature = "shell")]
pub mod commands;
#[cfg(feature = "shell")]
#[cfg(feature = "shell")]
pub mod window;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{
    browser::{Key, tools::Fail},
};
use platform::{Desktop, Handle, Piece, Rect, Window};
use session::{Answer, Consent, Session};

/// What the person allows agents to do with what is shared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allowed {
    pub click_and_type: bool,
    pub borrow_input: bool,
}

impl Allowed {
    pub const NOTHING: Self = Self { click_and_type: false, borrow_input: false };
}

/// What the windows are told.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The status changed.
    Changed(Value),
    /// The marks moved; the island keeps clear of them.
    Marked(Vec<Rect>),
    Ended,
}

/// One call of the agent, while it runs.
pub(crate) struct Running {
    cancelled: AtomicBool,
    /// The question it waits on, or 0.
    question: AtomicU64,
    /// Something was done to the computer in the step it is on.
    begun: AtomicBool,
    /// When the person's time to answer is over, however many questions there are.
    until: Instant,
}

impl Running {
    fn new(patience: Duration) -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            question: AtomicU64::new(0),
            begun: AtomicBool::new(false),
            until: Instant::now() + patience,
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }
}

pub struct Companion {
    desktop: Arc<dyn Desktop>,
    session: Mutex<Option<Session>>,
    allowed: Mutex<Allowed>,
    agent_name: Mutex<String>,
    /// Held while something is being done to the person's computer.
    acting: Mutex<()>,
    /// One step of the agent at a time, questions included.
    turn: tokio::sync::Mutex<()>,
    /// The agent's calls under way, by the server's id.
    running: Mutex<HashMap<String, Arc<Running>>>,
    drawn: Mutex<Vec<Piece>>,
    /// The windows the person was last offered, by the number the island knows them by.
    offered: Mutex<Vec<(u64, Window)>>,
    tell: Box<dyn Fn(Event) + Send + Sync>,
    patience: Duration,
    poll: Duration,
    /// Between two borrowed events.
    pace: Duration,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

impl Companion {
    pub fn new(desktop: Arc<dyn Desktop>, tell: Box<dyn Fn(Event) + Send + Sync>) -> Arc<Self> {
        Self::timed(desktop, tell, tools::PATIENCE, Duration::from_millis(400), Duration::from_millis(15))
    }

    /// With its own waits, for tests.
    pub fn timed(
        desktop: Arc<dyn Desktop>,
        tell: Box<dyn Fn(Event) + Send + Sync>,
        patience: Duration,
        poll: Duration,
        pace: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            desktop,
            session: Mutex::new(None),
            allowed: Mutex::new(Allowed::NOTHING),
            agent_name: Mutex::default(),
            acting: Mutex::new(()),
            turn: tokio::sync::Mutex::new(()),
            running: Mutex::default(),
            drawn: Mutex::default(),
            offered: Mutex::default(),
            tell,
            patience,
            poll,
            pace,
        })
    }

    pub fn desktop(&self) -> &Arc<dyn Desktop> {
        &self.desktop
    }

    fn with<T>(&self, f: impl FnOnce(&mut Session) -> T) -> Result<T, Fail> {
        held(&self.session).as_mut().map(f).ok_or_else(|| Fail::new("ended", "companion mode has ended"))
    }

    fn acting(&self) -> MutexGuard<'_, ()> {
        held(&self.acting)
    }

    pub fn settings(&self) -> Allowed {
        *held(&self.allowed)
    }

    pub fn set_allowed(&self, allowed: Allowed) {
        *held(&self.allowed) = allowed;
        self.changed();
    }

    /// The person changed what is allowed. Returns once nothing it no longer covers can happen: a
    /// step under way asks again before each thing it does.
    pub fn limit(&self, allowed: Allowed) {
        self.set_allowed(allowed);
        drop(self.acting());
    }

    pub fn key(&self) -> Option<Key> {
        held(&self.session).as_ref().map(|s| s.key.clone())
    }

    pub fn is_sharing(&self) -> bool {
        held(&self.session).as_ref().is_some_and(|s| !s.shared.is_empty())
    }

    /// Opens a session on this conversation. An open one on it is kept. Another conversation with
    /// the same agent takes over what is shared and allowed; anything else ends the open one.
    pub fn open(self: &Arc<Self>, key: Key, account: String, agent_name: String, allowed: Allowed) {
        let same = held(&self.session).as_ref().is_some_and(|s| s.key == key && s.account == account);
        if !same && !self.move_to(&key, &account) {
            self.close();
            *held(&self.session) = Some(Session::new(key, account));
        }
        *held(&self.agent_name) = agent_name;
        self.set_allowed(allowed);
        if !same {
            self.tend();
        }
    }

    /// Whether the open session went on in this conversation.
    fn move_to(&self, key: &Key, account: &str) -> bool {
        let goes_on = |s: &Session| s.key.agent_id == key.agent_id && s.account == account;
        if !held(&self.session).as_ref().is_some_and(goes_on) {
            return false;
        }
        // What the conversation being left still does here ends first.
        let _ = self.with(Session::halt);
        drop(self.acting());
        self.with(|s| goes_on(s) && { s.move_to(key.clone()); true }).unwrap_or(false)
    }

    /// Ends the session and everything in it. Returns once nothing more can be done.
    pub fn end(&self) {
        if self.close() {
            (self.tell)(Event::Ended);
            self.changed();
        }
    }

    fn close(&self) -> bool {
        let Some(mut session) = held(&self.session).take() else { return false };
        session.halt();
        drop(self.acting());
        held(&self.drawn).clear();
        held(&self.offered).clear();
        self.desktop.draw(&[]);
        self.desktop.forget();
        true
    }

    /// Stops the work. Returns once nothing more can be done.
    pub fn stop(&self) {
        let _ = self.with(Session::halt);
        drop(self.acting());
        self.changed();
    }

    /// Nobody waits for this call any more. Returns once nothing more of it can happen. The
    /// session goes on, so the agent's next call works.
    pub fn cancel(&self, call: &str) {
        let Some(run) = held(&self.running).get(call).cloned() else { return };
        run.cancelled.store(true, Ordering::SeqCst);
        // Under the session's lock, as the question is asked, so it cannot be asked after this.
        let _ = self.with(|s| s.answer(run.question.load(Ordering::SeqCst), Answer::Stopped));
        drop(self.acting());
        self.changed();
    }

    /// The person asked for something.
    pub fn resume(&self) {
        let _ = self.with(Session::resume);
        self.changed();
    }

    pub fn answer(&self, question: u64, yes: bool) -> bool {
        let taken = self.with(|s| s.answer(question, if yes { Answer::Yes } else { Answer::No })).unwrap_or(false);
        self.changed();
        taken
    }

    /// The person asks for the work after all; the agent's next step asks again.
    pub fn ask_control_again(&self) {
        let _ = self.with(|s| {
            if s.control == Consent::Refused {
                s.control = Consent::None;
            }
        });
        self.changed();
    }

    /// What can be shared. A window keeps its number while it stays open.
    pub async fn choices(&self) -> Result<Vec<Value>, Fail> {
        let mut windows = self.on_desktop(|d| d.windows()).await?.map_err(tools::fail)?;
        windows.retain(|w| w.visible);
        let shared: Vec<Handle> = self.with(|s| s.shared.iter().map(|i| i.handle).collect())?;
        let mut offered = held(&self.offered);
        let mut next = offered.iter().map(|(id, _)| id + 1).max().unwrap_or(1);
        let mut list = vec![(0, Window { handle: Handle::Screen, title: "Entire screen".into(), app: String::new(), visible: true })];
        for window in windows {
            let id = offered.iter().find(|(_, w)| w.handle == window.handle).map(|(id, _)| *id).unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            list.push((id, window));
        }
        let out = list
            .iter()
            .map(|(id, w)| json!({ "id": id, "title": w.title, "app": w.app, "screen": w.handle == Handle::Screen, "shared": shared.contains(&w.handle) }))
            .collect();
        *offered = list;
        Ok(out)
    }

    /// A small picture of one of the choices, for the person only, as a `data:` address.
    pub async fn thumbnail(&self, id: u64) -> Result<Option<String>, Fail> {
        let Some(handle) = held(&self.offered).iter().find(|(known, _)| *known == id).map(|(_, w)| w.handle) else {
            return Ok(None);
        };
        self.on_desktop(move |d| {
            if !d.can().previews {
                return None;
            }
            d.picture(handle).ok().and_then(tools::thumbnail)
        })
        .await
    }

    /// Shares exactly the choices with these numbers.
    pub async fn share_chosen(self: &Arc<Self>, ids: &[u64]) -> Result<(), Fail> {
        let windows = held(&self.offered).iter().filter(|(id, _)| ids.contains(id)).map(|(_, w)| w.clone()).collect();
        self.share(windows).await
    }

    pub async fn share(self: &Arc<Self>, windows: Vec<Window>) -> Result<(), Fail> {
        self.with(|s| s.share(windows))?;
        self.redraw().await;
        self.changed();
        Ok(())
    }

    pub async fn unshare(self: &Arc<Self>, id: &str) -> Result<(), Fail> {
        self.with(|s| s.unshare(id))?;
        self.redraw().await;
        self.changed();
        Ok(())
    }

    fn drop_item(&self, id: &str) {
        let _ = self.with(|s| s.unshare(id));
        self.changed();
    }

    /// Titles and what is still open.
    async fn refresh_items(&self) -> Result<(), Fail> {
        let handles: Vec<Handle> = self.with(|s| s.shared.iter().map(|i| i.handle).filter(|h| *h != Handle::Screen).collect())?;
        let now = self.on_desktop(move |d| handles.into_iter().map(|h| (h, d.window(h))).collect::<Vec<_>>()).await?;
        let changed = self.with(|s| {
            let before = s.shared.clone();
            for (handle, window) in now {
                match window {
                    None => {
                        let ids: Vec<String> = s.shared.iter().filter(|i| i.handle == handle).map(|i| i.id.clone()).collect();
                        ids.iter().for_each(|id| s.unshare(id));
                    }
                    Some(window) => {
                        if let Some(item) = s.shared.iter_mut().find(|i| i.handle == handle) {
                            (item.title, item.visible) = (window.title, window.visible);
                        }
                    }
                }
            }
            before != s.shared
        })?;
        if changed {
            self.changed();
        }
        Ok(())
    }

    fn wanted(&self) -> overlay::Wanted {
        let agent = held(&self.agent_name).clone();
        self.with(|s| overlay::Wanted {
            shared: s.shared.iter().map(|i| i.handle).collect(),
            marks: s.marks.iter().map(|m| (m.control.clone(), m.label.clone())).collect(),
            cursor: s.cursor.clone(),
            agent,
        })
        .unwrap_or_default()
    }

    /// Draws what the session wants where it is now.
    async fn redraw(self: &Arc<Self>) {
        let me = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let (pieces, marked) = overlay::pieces(&*me.desktop, &me.wanted());
            // Ended meanwhile: what `end` cleared stays cleared.
            let session = held(&me.session);
            if session.is_none() {
                return;
            }
            let mut drawn = held(&me.drawn);
            if *drawn != pieces {
                me.desktop.draw(&pieces);
                *drawn = pieces;
                drop(drawn);
                drop(session);
                (me.tell)(Event::Marked(marked));
            }
        })
        .await;
    }

    /// Keeps the frames and marks on their windows, notices closed ones, and ends the session
    /// when the screen is locked.
    fn tend(self: &Arc<Self>) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let me = Arc::downgrade(self);
        let key = self.key();
        runtime.spawn(async move {
            for tick in 0u64.. {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let Some(me) = me.upgrade() else { return };
                if me.key() != key || key.is_none() {
                    return;
                }
                if tick % 5 == 0 {
                    if me.on_desktop(|d| d.locked()).await.unwrap_or(false) {
                        me.end();
                        return;
                    }
                    let _ = me.refresh_items().await;
                    me.drop_lost_marks().await;
                }
                if !me.wanted().is_empty() || !held(&me.drawn).is_empty() {
                    me.redraw().await;
                }
            }
        });
    }

    async fn drop_lost_marks(&self) {
        let Ok(marks) = self.with(|s| s.marks.iter().map(|m| m.control.clone()).collect::<Vec<_>>()) else { return };
        if marks.is_empty() {
            return;
        }
        let lost = self
            .on_desktop(move |d| marks.into_iter().filter(|c| d.again(c) == Err(platform::Trouble::Gone)).map(|c| c.id).collect::<Vec<_>>())
            .await
            .unwrap_or_default();
        let _ = self.with(|s| s.marks.retain(|m| !lost.contains(&m.control.id)));
    }

    /// What the island and the main window show.
    pub fn status(&self) -> Value {
        let allowed = self.settings();
        held(&self.session).as_ref().map_or(json!({ "open": false }), |s| {
            json!({
                "open": true,
                "agent_id": s.key.agent_id,
                "topic_id": s.key.topic_id,
                "shared": s.shared,
                "control": s.control,
                "borrowing": s.borrowing,
                "borrowed_now": s.borrowed_now,
                "stopped": s.halted,
                "marks": s.marks.len(),
                "question": s.question,
                "click_and_type": allowed.click_and_type,
                "borrow_input": allowed.click_and_type && allowed.borrow_input,
            })
        })
    }

    fn changed(&self) {
        (self.tell)(Event::Changed(self.status()));
    }
}

#[cfg(test)]
mod tests;
