//! Ends a running browser call from outside: Stop, or remote mode turned off.
//!
//! A call is cancelled only where it waits. Input checks before it is sent and is then carried
//! through, so a mouse button or a key is never left down and a half-built window is still closed.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::watch;

use super::{Key, tools::Fail};

fn cancelled() -> Fail {
    Fail::new("cancelled", "the call was stopped")
}

/// One call's end. The default is never cancelled.
#[derive(Debug, Clone)]
pub struct Cancel(watch::Receiver<bool>, #[allow(dead_code)] Option<Arc<watch::Sender<bool>>>);

impl Default for Cancel {
    fn default() -> Self {
        let (tx, rx) = watch::channel(false);
        // Kept, because a dropped sender reads as a closed channel.
        Self(rx, Some(Arc::new(tx)))
    }
}

impl Cancel {
    /// Fails once the call is cancelled. Asked before anything is sent to the page.
    pub fn check(&self) -> Result<(), Fail> {
        if *self.0.borrow() { Err(cancelled()) } else { Ok(()) }
    }

    /// `waiting`, given up as soon as the call is cancelled.
    pub async fn race<T>(&self, waiting: impl Future<Output = T>) -> Result<T, Fail> {
        let mut flag = self.0.clone();
        tokio::select! {
            biased;
            Ok(_) = flag.wait_for(|cancelled| *cancelled) => Err(cancelled()),
            done = waiting => Ok(done),
        }
    }
}

/// By conversation and call id.
type UnderWay = HashMap<(Key, String), Arc<watch::Sender<bool>>>;

/// The calls under way.
#[derive(Default)]
pub struct Calls(Mutex<UnderWay>);

impl Calls {
    fn map(&self) -> std::sync::MutexGuard<'_, UnderWay> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Note a call. It is forgotten when the returned guard is dropped.
    pub fn begin(&self, key: &Key, call_id: &str) -> (Cancel, Running<'_>) {
        let (tx, rx) = watch::channel(false);
        let tx = Arc::new(tx);
        let id = (key.clone(), call_id.to_string());
        self.map().insert(id.clone(), tx.clone());
        (Cancel(rx, Some(tx)), Running { calls: self, id })
    }

    /// Cancel every call.
    pub fn cancel_all(&self) {
        for call in self.map().values() {
            let _ = call.send(true);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.map().is_empty()
    }

    /// Cancel a call. One that is over, or never was, is no error.
    pub fn cancel(&self, key: &Key, call_id: &str) {
        if let Some(call) = self.map().get(&(key.clone(), call_id.to_string())) {
            let _ = call.send(true);
        }
    }
}

pub struct Running<'a> {
    calls: &'a Calls,
    id: (Key, String),
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.calls.map().remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn key(topic: &str) -> Key {
        Key { agent_id: "a".into(), topic_id: topic.into() }
    }

    #[tokio::test]
    async fn a_cancelled_wait_ends_at_once_and_only_its_own() {
        let calls = Calls::default();
        let (cancel, _running) = calls.begin(&key("t"), "c1");
        calls.cancel(&key("other"), "c1");
        calls.cancel(&key("t"), "c2");
        assert!(cancel.check().is_ok());

        let wait = cancel.race(tokio::time::sleep(Duration::from_secs(30)));
        let (ended, ()) = tokio::join!(wait, async { calls.cancel(&key("t"), "c1") });
        assert_eq!(ended.unwrap_err().code, "cancelled");
        assert_eq!(cancel.check().unwrap_err().code, "cancelled");
        // Nothing that waits later starts.
        assert!(cancel.race(async {}).await.is_err());
    }

    #[tokio::test]
    async fn every_call_can_be_ended_at_once() {
        let calls = Calls::default();
        let (one, first) = calls.begin(&key("t"), "c1");
        let (other, second) = calls.begin(&key("other"), "c1");
        calls.cancel_all();
        assert!(one.check().is_err() && other.check().is_err());
        assert!(!calls.is_empty(), "still under way until each has noticed");
        drop((first, second));
        assert!(calls.is_empty());
    }

    #[tokio::test]
    async fn a_call_that_is_over_is_forgotten() {
        let calls = Calls::default();
        let (cancel, running) = calls.begin(&key("t"), "c1");
        drop(running);
        calls.cancel(&key("t"), "c1");
        assert_eq!(cancel.race(async { 1 }).await.unwrap(), 1);
        assert_eq!(Cancel::default().race(async { 2 }).await.unwrap(), 2);
    }
}
