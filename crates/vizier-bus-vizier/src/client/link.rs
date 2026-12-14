//! A node's link to the bus: the open connection (when there is one), the calls waiting on it,
//! and the subscriptions and watches that outlive any one connection.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};
use vizier_schema::{
    BusConnection, BusError, ConnectionState, Delivery, LeaseEvent, StateEvent, SubscriptionSender,
    WatchSender,
};

use crate::frame::{self, Frame};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every critical section is a single map operation, so a poisoned map is still consistent.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) struct SubEntry {
    pub pattern: String,
    pub tx: SubscriptionSender,
}

pub(crate) struct LeaseWatchEntry {
    pub name: String,
    pub tx: WatchSender<LeaseEvent>,
    /// Whether the last event reported a holder, so a catch-up knows to report the loss.
    pub held: bool,
}

pub(crate) struct StateWatchEntry {
    pub prefix: String,
    pub tx: WatchSender<StateEvent>,
    /// The revision of every key this watch has reported present.
    pub known: HashMap<String, u64>,
}

/// Why a call got no answer.
pub(crate) enum Unanswered {
    /// The connection went away (or there was none); the bus may or may not have acted.
    Lost,
    Timeout,
}

pub(crate) struct Link {
    out: Mutex<Option<mpsc::Sender<Frame>>>,
    calls: Mutex<HashMap<u64, oneshot::Sender<Frame>>>,
    next_call: AtomicU64,
    next_handle: AtomicU64,
    pub subs: Mutex<HashMap<u64, SubEntry>>,
    pub lease_watches: Mutex<HashMap<u64, LeaseWatchEntry>>,
    pub state_watches: Mutex<HashMap<u64, StateWatchEntry>>,
    pub status: watch::Sender<BusConnection>,
}

impl Link {
    pub fn new() -> Self {
        Self {
            out: Mutex::new(None),
            calls: Mutex::new(HashMap::new()),
            next_call: AtomicU64::new(1),
            next_handle: AtomicU64::new(1),
            subs: Mutex::new(HashMap::new()),
            lease_watches: Mutex::new(HashMap::new()),
            state_watches: Mutex::new(HashMap::new()),
            status: watch::channel(BusConnection::now(ConnectionState::Connecting)).0,
        }
    }

    pub fn handle_id(&self) -> u64 {
        self.next_handle.fetch_add(1, Ordering::Relaxed)
    }

    pub fn connected(&self, out: mpsc::Sender<Frame>) {
        *lock(&self.out) = Some(out);
        self.status.send_replace(BusConnection::now(ConnectionState::Connected));
    }

    /// The connection is gone: waiting calls get no answer, and frames wait for the next one.
    pub fn disconnected(&self) {
        *lock(&self.out) = None;
        lock(&self.calls).clear();
        self.status.send_replace(BusConnection::now(ConnectionState::Disconnected));
    }

    /// Queue a frame that expects no answer. `Closed` while disconnected.
    pub async fn send(&self, frame: Frame) -> Result<(), BusError> {
        let out = lock(&self.out).clone().ok_or(BusError::Closed)?;
        out.send(frame).await.map_err(|_| BusError::Closed)
    }

    /// Send the frame `make` builds around a fresh call id, and wait up to `wait` for its answer.
    pub async fn call(&self, make: impl FnOnce(u64) -> Frame, wait: Duration) -> Result<Frame, Unanswered> {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        let out = {
            let out = lock(&self.out).clone();
            let Some(out) = out else { return Err(Unanswered::Lost) };
            lock(&self.calls).insert(call, tx);
            out
        };
        if out.send(make(call)).await.is_err() {
            lock(&self.calls).remove(&call);
            return Err(Unanswered::Lost);
        }
        match tokio::time::timeout(wait, rx).await {
            Ok(Ok(answer)) => Ok(answer),
            Ok(Err(_)) => Err(Unanswered::Lost),
            Err(_) => {
                lock(&self.calls).remove(&call);
                Err(Unanswered::Timeout)
            }
        }
    }

    /// Route one frame from the bus: an answer to its call, or a push to its handle.
    pub fn dispatch(&self, frame: Frame) {
        if let Some(call) = frame.answers() {
            if let Some(tx) = lock(&self.calls).remove(&call) {
                let _ = tx.send(frame);
            }
            return;
        }
        match frame {
            Frame::Deliver { sub, subject, envelope } => {
                let Ok(subject) = frame::subject(subject) else { return };
                let mut subs = lock(&self.subs);
                if let Some(entry) = subs.get(&sub)
                    && entry.tx.deliver(&subject, &envelope) == Delivery::Closed
                {
                    subs.remove(&sub);
                }
            }
            Frame::Lagged { sub, count } => {
                if let Some(entry) = lock(&self.subs).get(&sub) {
                    entry.tx.add_lagged(count);
                }
            }
            Frame::LeaseEvent { watch, event } => {
                let event: LeaseEvent = event.into();
                let mut watches = lock(&self.lease_watches);
                if let Some(entry) = watches.get_mut(&watch) {
                    entry.held = matches!(event, LeaseEvent::Acquired { .. });
                    if !entry.tx.send(event) {
                        watches.remove(&watch);
                    }
                }
            }
            Frame::StateEvent { watch, event } => {
                let event: StateEvent = event.into();
                let mut watches = lock(&self.state_watches);
                if let Some(entry) = watches.get_mut(&watch) {
                    match &event {
                        StateEvent::Put { key, value } => {
                            entry.known.insert(key.clone(), value.revision.0);
                        }
                        StateEvent::Delete { key } => {
                            entry.known.remove(key);
                        }
                    }
                    if !entry.tx.send(event) {
                        watches.remove(&watch);
                    }
                }
            }
            _ => {}
        }
    }

    /// Count a message published while disconnected as lost to every subscriber here.
    pub fn lost_while_disconnected(&self) {
        for entry in lock(&self.subs).values() {
            entry.tx.add_lagged(1);
        }
    }

    /// Ids of handles whose owner dropped them, removed from the tables; the bus is told to stop.
    pub fn sweep(&self) -> Vec<u64> {
        let mut gone = Vec::new();
        lock(&self.subs).retain(|id, e| keep(id, !e.tx.is_closed(), &mut gone));
        lock(&self.lease_watches).retain(|id, e| keep(id, !e.tx.is_closed(), &mut gone));
        lock(&self.state_watches).retain(|id, e| keep(id, !e.tx.is_closed(), &mut gone));
        gone
    }
}

fn keep(id: &u64, alive: bool, gone: &mut Vec<u64>) -> bool {
    if !alive {
        gone.push(*id);
    }
    alive
}

pub(crate) fn lock_map<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    lock(m)
}
