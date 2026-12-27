//! One WebSocket connection's side of the client tool calls made to it.
//!
//! A call's frame is written straight to the socket, never through the session-event
//! broadcast, which may drop frames when a subscriber lags. Answers are looked up in this
//! connection's own `pending` map, so an answer from any other socket is "not pending" by
//! construction.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use tokio::sync::{mpsc, oneshot};

/// A file named on an answer: an upload the adapter has already checked.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClientFile {
    pub file_id: String,
    pub filename: String,
    pub size: u64,
    /// Show it to the model in its next step.
    pub see: bool,
}

/// How a call ended on the client's side. Serialisable, because a worker may wait for it on
/// another node.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ClientAnswer {
    Ok {
        result: serde_json::Value,
        files: Vec<ClientFile>,
    },
    Err(String),
    /// The connection closed before it answered.
    Disconnected,
}

impl ClientAnswer {
    /// A result with no files.
    pub fn ok(result: serde_json::Value) -> Self {
        Self::Ok {
            result,
            files: vec![],
        }
    }
}

/// What a lent call is answered with once the person turned remote mode off.
pub const REMOTE_OFF: &str = "remote_off: the person turned remote mode off";

/// Why a lent call was not taken; nothing was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LentRefused {
    Closed,
    /// The connection lends nothing, or no longer.
    NotLending,
}

struct Pending {
    answer: oneshot::Sender<ClientAnswer>,
    /// Made for a message from another device.
    lent: bool,
}

pub struct ClientConnection {
    pub id: String,
    /// One complete client frame per value, written by the adapter that owns the socket.
    /// Taken on `close`, so the socket's writer task can finish once the socket ends even
    /// while queued requests still hold this connection.
    outbound: Mutex<Option<mpsc::Sender<serde_json::Value>>>,
    pending: Mutex<HashMap<String, Pending>>,
    closed: AtomicBool,
    /// Whether the person's other devices may use this connection's tools.
    lending: AtomicBool,
}

impl ClientConnection {
    pub fn new(outbound: mpsc::Sender<serde_json::Value>) -> Arc<Self> {
        Arc::new(Self {
            id: uuid::Uuid::new_v4().to_string(),
            outbound: Mutex::new(Some(outbound)),
            pending: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
            lending: AtomicBool::new(false),
        })
    }

    pub fn is_open(&self) -> bool {
        !self.closed.load(Ordering::SeqCst)
    }

    /// Wait for an answer to `call_id`; `None` once the connection has closed.
    pub fn register(&self, call_id: &str) -> Option<oneshot::Receiver<ClientAnswer>> {
        let mut pending = self.pending.lock().ok()?;
        // Checked under the lock `close` drains, so a call can't slip in after the drain.
        if !self.is_open() {
            return None;
        }
        let (answer, rx) = oneshot::channel();
        pending.insert(call_id.to_string(), Pending { answer, lent: false });
        Some(rx)
    }

    /// [`ClientConnection::register`] for a call made for a message from another device.
    pub fn register_lent(&self, call_id: &str) -> Result<oneshot::Receiver<ClientAnswer>, LentRefused> {
        let mut pending = self.pending.lock().map_err(|_| LentRefused::Closed)?;
        // Both checked under the lock `close` and `revoke` drain.
        if !self.is_open() {
            return Err(LentRefused::Closed);
        }
        if !self.lending.load(Ordering::SeqCst) {
            return Err(LentRefused::NotLending);
        }
        let (answer, rx) = oneshot::channel();
        pending.insert(call_id.to_string(), Pending { answer, lent: true });
        Ok(rx)
    }

    /// Let the person's other devices use this connection's tools.
    pub fn lend(&self) {
        self.lending.store(true, Ordering::SeqCst);
    }

    /// Stop lending: waiting lent calls end, their client is told, and later ones are refused.
    /// The connection's own calls go on.
    pub fn revoke(&self) {
        let ended: Vec<_> = match self.pending.lock() {
            Ok(mut pending) => {
                self.lending.store(false, Ordering::SeqCst);
                pending.extract_if(|_, call| call.lent).collect()
            }
            Err(_) => {
                self.lending.store(false, Ordering::SeqCst);
                vec![]
            }
        };
        for (call_id, call) in ended {
            let _ = call.answer.send(ClientAnswer::Err(REMOTE_OFF.into()));
            self.send(cancelled_frame(&call_id));
        }
    }

    /// Deliver an answer; `false` when the call is not pending on this connection.
    pub fn answer(&self, call_id: &str, answer: ClientAnswer) -> bool {
        let waiter = self.pending.lock().ok().and_then(|mut p| p.remove(call_id));
        match waiter {
            Some(call) => call.answer.send(answer).is_ok(),
            None => false,
        }
    }

    /// Stop waiting for `call_id` and tell the client.
    pub fn cancel(&self, call_id: &str) {
        let removed = self.pending.lock().ok().and_then(|mut p| p.remove(call_id));
        if removed.is_some() {
            self.send(cancelled_frame(call_id));
        }
    }

    /// Write one frame to the socket without waiting; `false` if it could not be queued.
    pub fn send(&self, frame: serde_json::Value) -> bool {
        let Ok(outbound) = self.outbound.lock() else {
            return false;
        };
        match outbound.as_ref() {
            Some(tx) => tx.try_send(frame).is_ok(),
            None => false,
        }
    }

    /// Write one frame, waiting for room: for what may not be lost. `false` once the socket is gone.
    pub async fn deliver(&self, frame: serde_json::Value) -> bool {
        let outbound = self.outbound.lock().ok().and_then(|tx| tx.clone());
        match outbound {
            Some(tx) => tx.send(frame).await.is_ok(),
            None => false,
        }
    }

    /// The socket ended: every waiting call is answered `Disconnected`, and nothing more is
    /// written.
    pub fn close(&self) {
        let drained: Vec<_> = match self.pending.lock() {
            Ok(mut pending) => {
                self.closed.store(true, Ordering::SeqCst);
                pending.drain().map(|(_, call)| call.answer).collect()
            }
            Err(_) => {
                self.closed.store(true, Ordering::SeqCst);
                vec![]
            }
        };
        for tx in drained {
            let _ = tx.send(ClientAnswer::Disconnected);
        }
        if let Ok(mut outbound) = self.outbound.lock() {
            outbound.take();
        }
    }
}

fn cancelled_frame(call_id: &str) -> serde_json::Value {
    crate::transport::frames::ServerFrame::ClientToolCancelled { call_id: call_id.to_string() }.to_value()
}

impl std::fmt::Debug for ClientConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientConnection")
            .field("id", &self.id)
            .field("open", &self.is_open())
            .finish()
    }
}

#[cfg(test)]
impl ClientConnection {
    /// A connection whose frames land in the returned receiver.
    pub fn for_tests() -> (Arc<Self>, mpsc::Receiver<serde_json::Value>) {
        let (tx, rx) = mpsc::channel(64);
        (Self::new(tx), rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_answer_resolves_the_waiting_call() {
        let (conn, _rx) = ClientConnection::for_tests();
        let waiter = conn.register("c1").unwrap();
        assert!(conn.answer("c1", ClientAnswer::ok(serde_json::json!(1))));
        assert_eq!(waiter.await.unwrap(), ClientAnswer::ok(serde_json::json!(1)));
        // Answered once; a second answer is not pending.
        assert!(!conn.answer("c1", ClientAnswer::ok(serde_json::json!(2))));
    }

    #[test]
    fn an_unknown_call_is_not_pending() {
        let (conn, _rx) = ClientConnection::for_tests();
        assert!(!conn.answer("nope", ClientAnswer::Err("x".into())));
    }

    #[tokio::test]
    async fn closing_disconnects_every_waiter_and_refuses_new_calls() {
        let (conn, _rx) = ClientConnection::for_tests();
        let a = conn.register("a").unwrap();
        let b = conn.register("b").unwrap();
        conn.close();
        assert_eq!(a.await.unwrap(), ClientAnswer::Disconnected);
        assert_eq!(b.await.unwrap(), ClientAnswer::Disconnected);
        assert!(conn.register("c").is_none());
        assert!(!conn.is_open());
        assert!(!conn.send(serde_json::json!({})));
    }

    #[tokio::test]
    async fn revoking_ends_lent_calls_and_leaves_its_own() {
        let (conn, mut rx) = ClientConnection::for_tests();
        assert_eq!(conn.register_lent("early").unwrap_err(), LentRefused::NotLending);
        conn.lend();
        let lent = conn.register_lent("lent").unwrap();
        let mut own = conn.register("own").unwrap();

        conn.revoke();
        assert_eq!(lent.await.unwrap(), ClientAnswer::Err(REMOTE_OFF.into()));
        assert_eq!(rx.recv().await.unwrap()["client_tool_cancelled"]["call_id"], "lent");
        assert!(own.try_recv().is_err(), "its own call still waits");
        assert!(conn.answer("own", ClientAnswer::ok(serde_json::json!(1))));
        assert_eq!(conn.register_lent("late").unwrap_err(), LentRefused::NotLending);

        // Turned on again, it lends again; a closed one never does.
        conn.lend();
        assert!(conn.register_lent("again").is_ok());
        conn.close();
        assert_eq!(conn.register_lent("gone").unwrap_err(), LentRefused::Closed);
    }

    #[tokio::test]
    async fn cancelling_tells_the_client() {
        let (conn, mut rx) = ClientConnection::for_tests();
        let _waiter = conn.register("c1").unwrap();
        conn.cancel("c1");
        let frame = rx.recv().await.unwrap();
        assert_eq!(frame["client_tool_cancelled"]["call_id"], "c1");
        assert!(!conn.answer("c1", ClientAnswer::ok(serde_json::json!(null))));
    }
}
