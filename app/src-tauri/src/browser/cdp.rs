//! One DevTools protocol session per agent window, inside the process: no port is opened.
//!
//! Every message comes back raw and is read here, because the runtime's classified events drop
//! the `sessionId` that tells an out-of-process frame's traffic from the page's. Message ids come
//! from the runtime's allocator only: the runtime drives the same browser over this channel, and
//! a made-up id could take one of its answers.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde_json::{Value, json};
use tokio::sync::{broadcast, oneshot};

use super::tools::Fail;

/// How long a call is given unless it says otherwise.
pub const CALL_LIMIT: Duration = Duration::from_secs(10);
const EVENT_BACKLOG: usize = 1024;
/// The screencast sends its next frame only once the last is acknowledged, so few wait.
const FRAME_BACKLOG: usize = 8;
const SCREENCAST_FRAME: &str = "Page.screencastFrame";

/// An event of the page (`session` is `None`) or of one of its out-of-process frames.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub session: Option<String>,
    pub method: String,
    pub params: Value,
}

/// Puts a message on the wire. It waits for the event loop, so it is never called on a
/// runtime worker directly.
pub type Wire = Arc<dyn Fn(Vec<u8>) -> Result<(), String> + Send + Sync>;
/// Hands out message ids.
pub type Ids = Arc<dyn Fn() -> Option<i32> + Send + Sync>;

type Answer = Result<Value, Fail>;

pub struct Cdp {
    wire: Wire,
    ids: Ids,
    pending: Mutex<HashMap<i32, oneshot::Sender<Answer>>>,
    events: broadcast::Sender<Event>,
    /// The page's screencast frames, apart from the other events: a busy page's network
    /// events could push a frame out of the backlog, and a frame never acknowledged ends the
    /// screencast.
    frames: broadcast::Sender<Event>,
    closed: AtomicBool,
}

impl Cdp {
    pub fn new(wire: Wire, ids: Ids) -> Arc<Self> {
        Arc::new(Self {
            wire,
            ids,
            pending: Mutex::default(),
            events: broadcast::channel(EVENT_BACKLOG).0,
            frames: broadcast::channel(FRAME_BACKLOG).0,
            closed: AtomicBool::new(false),
        })
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, HashMap<i32, oneshot::Sender<Answer>>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn frames(&self) -> broadcast::Receiver<Event> {
        self.frames.subscribe()
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Call `method` on the page, or on a frame's `session`, and wait for its result.
    pub async fn call(&self, method: &str, params: Value, session: Option<&str>) -> Answer {
        self.call_within(method, params, session, CALL_LIMIT).await
    }

    pub async fn call_within(&self, method: &str, params: Value, session: Option<&str>, limit: Duration) -> Answer {
        if self.is_closed() {
            return Err(closed());
        }
        let id = (self.ids)().ok_or_else(|| Fail::new("unsupported", "the browser ran out of message ids"))?;
        let (tx, rx) = oneshot::channel();
        self.pending().insert(id, tx);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let wire = self.wire.clone();
        let bytes = message.to_string().into_bytes();
        let sent = tokio::task::spawn_blocking(move || wire(bytes))
            .await
            .map_err(|e| e.to_string())
            .and_then(|sent| sent);
        if let Err(e) = sent {
            self.pending().remove(&id);
            return Err(Fail::new("no_browser", format!("the browser did not take the request: {e}")));
        }
        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err(closed()),
            Err(_) => {
                // A late answer finds nobody waiting and is dropped.
                self.pending().remove(&id);
                Err(Fail::new("timeout", format!("the page did not answer {method}")))
            }
        }
    }

    /// Read one raw protocol message from the browser. Called on the browser's own thread, so it
    /// only routes and never waits.
    pub fn deliver(&self, raw: &[u8]) {
        let Ok(mut message) = serde_json::from_slice::<Value>(raw) else { return };
        if let Some(id) = message.get("id").and_then(Value::as_i64) {
            // An id this session did not hand out answers someone else.
            let Some(tx) = i32::try_from(id).ok().and_then(|id| self.pending().remove(&id)) else { return };
            let answer = match message.get_mut("error") {
                Some(error) => Err(Fail::new(
                    "unsupported",
                    error.get("message").and_then(Value::as_str).unwrap_or("the browser refused").to_string(),
                )),
                None => Ok(message.get_mut("result").map(Value::take).unwrap_or(Value::Null)),
            };
            let _ = tx.send(answer);
            return;
        }
        let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_string) else { return };
        let event = Event {
            session: message.get("sessionId").and_then(Value::as_str).map(str::to_string),
            params: message.get_mut("params").map(Value::take).unwrap_or(Value::Null),
            method,
        };
        let channel = if event.session.is_none() && event.method == SCREENCAST_FRAME { &self.frames } else { &self.events };
        // Nobody listening is fine.
        let _ = channel.send(event);
    }

    /// The window is gone: every call still waiting fails, and later calls fail at once.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        for (_, tx) in self.pending().drain() {
            let _ = tx.send(Err(closed()));
        }
    }
}

fn closed() -> Fail {
    Fail::new("no_browser", "the browser closed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicI32;

    /// A session whose wire records what was sent, with ids counting from 1.
    fn session() -> (Arc<Cdp>, Arc<Mutex<Vec<Value>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let next = Arc::new(AtomicI32::new(1));
        let cdp = Cdp::new(
            Arc::new(move |bytes| {
                log.lock().unwrap().push(serde_json::from_slice(&bytes).unwrap());
                Ok(())
            }),
            Arc::new(move || Some(next.fetch_add(1, Ordering::Relaxed))),
        );
        (cdp, sent)
    }

    async fn sent_id(sent: &Mutex<Vec<Value>>, n: usize) -> i64 {
        for _ in 0..200 {
            if let Some(message) = sent.lock().unwrap().get(n) {
                return message["id"].as_i64().unwrap();
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("nothing was sent");
    }

    #[tokio::test]
    async fn a_call_gets_its_own_result_and_ignores_others() {
        let (cdp, sent) = session();
        let call = tokio::spawn({
            let cdp = cdp.clone();
            async move { cdp.call("Page.getNavigationHistory", json!({}), Some("frame-1")).await }
        });
        let id = sent_id(&sent, 0).await;
        assert_eq!(sent.lock().unwrap()[0]["sessionId"], "frame-1");
        cdp.deliver(json!({ "id": 9999, "result": { "theirs": true } }).to_string().as_bytes());
        cdp.deliver(json!({ "id": id, "result": { "ours": true } }).to_string().as_bytes());
        assert_eq!(call.await.unwrap().unwrap(), json!({ "ours": true }));
    }

    #[tokio::test]
    async fn a_protocol_error_is_the_calls_failure() {
        let (cdp, sent) = session();
        let call = tokio::spawn({
            let cdp = cdp.clone();
            async move { cdp.call("DOM.focus", json!({ "backendNodeId": 4 }), None).await }
        });
        let id = sent_id(&sent, 0).await;
        cdp.deliver(json!({ "id": id, "error": { "code": -32000, "message": "No node with given id found" } }).to_string().as_bytes());
        let fail = call.await.unwrap().unwrap_err();
        assert_eq!(fail.message, "No node with given id found");
    }

    #[tokio::test]
    async fn a_late_answer_after_the_limit_is_dropped() {
        let (cdp, sent) = session();
        let fail = cdp.call_within("Page.reload", json!({}), None, Duration::from_millis(20)).await.unwrap_err();
        assert_eq!(fail.code, "timeout");
        let id = sent_id(&sent, 0).await;
        assert!(cdp.pending().is_empty());
        cdp.deliver(json!({ "id": id, "result": {} }).to_string().as_bytes());
    }

    #[tokio::test]
    async fn closing_fails_waiting_and_later_calls() {
        let (cdp, sent) = session();
        let call = tokio::spawn({
            let cdp = cdp.clone();
            async move { cdp.call("Page.enable", json!({}), None).await }
        });
        sent_id(&sent, 0).await;
        cdp.close();
        assert_eq!(call.await.unwrap().unwrap_err().code, "no_browser");
        assert_eq!(cdp.call("Page.enable", json!({}), None).await.unwrap_err().code, "no_browser");
    }

    #[tokio::test]
    async fn events_reach_every_listener_with_their_session() {
        let (cdp, _) = session();
        let mut first = cdp.events();
        let mut second = cdp.events();
        cdp.deliver(json!({ "method": "Page.loadEventFired", "params": { "timestamp": 1 } }).to_string().as_bytes());
        cdp.deliver(
            json!({ "method": "Page.frameNavigated", "params": {}, "sessionId": "frame-2" })
                .to_string()
                .as_bytes(),
        );
        for listener in [&mut first, &mut second] {
            let page = listener.recv().await.unwrap();
            assert_eq!((page.method.as_str(), page.session), ("Page.loadEventFired", None));
            let frame = listener.recv().await.unwrap();
            assert_eq!(frame.session.as_deref(), Some("frame-2"));
        }
    }
    #[tokio::test]
    async fn screencast_frames_are_not_pushed_out_by_a_busy_page() {
        let (cdp, _) = session();
        let mut frames = cdp.frames();
        let mut events = cdp.events();
        let frame = json!({ "method": SCREENCAST_FRAME, "params": { "sessionId": 1 } }).to_string();
        cdp.deliver(frame.as_bytes());
        for n in 0..EVENT_BACKLOG * 2 {
            cdp.deliver(json!({ "method": "Network.dataReceived", "params": { "n": n } }).to_string().as_bytes());
        }
        let got = frames.recv().await.unwrap();
        assert_eq!((got.method.as_str(), got.params["sessionId"].clone()), (SCREENCAST_FRAME, json!(1)));
        assert!(matches!(events.recv().await, Err(broadcast::error::RecvError::Lagged(_))), "the frame is not an ordinary event");
    }
}
