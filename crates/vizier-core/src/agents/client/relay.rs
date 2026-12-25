//! Client tool calls across nodes, on `gateway.{node}.client`.
//!
//! A socket lives on the gateway node that accepted it, while the turn that calls its tools may
//! run on any worker. The binding names the socket's node, so a worker that does not hold the
//! socket reaches it through that node's subject: frames to write, calls to answer and calls to
//! cancel. The gateway serves its own subject only ([`serve`]), and one subscription per process
//! answers for every socket in it, so a call is never answered "not here" by a second
//! subscriber while the socket's holder is still waiting for the person.

use std::{sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use vizier_schema::{Bus, BusError, Envelope, Subject, SubjectPattern};

use super::{
    ClientAnswer, ClientConnection, ClientConnections,
    connection::{LentRefused, REMOTE_OFF},
};

const KIND_CLIENT_RELAY: &str = "client_relay";
const KIND_CLIENT_RELAY_REPLY: &str = "client_relay_reply";

/// How much longer than the call's own limit a worker waits for the gateway's reply: the gateway
/// times the person out itself and says so, so this only covers the trip.
const RELAY_MARGIN: Duration = Duration::from_secs(5);

/// What a worker asks of a socket on another node.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Relay {
    /// Write one frame to the socket.
    Frame { connection_id: String, frame: serde_json::Value },
    /// Write the call's frame and wait up to `timeout_ms` for the socket's answer.
    Call {
        connection_id: String,
        call_id: String,
        frame: serde_json::Value,
        timeout_ms: u64,
        /// Made for a message from another device.
        #[serde(default)]
        lent: bool,
    },
    /// Stop lending the socket's tools to the person's other devices.
    Revoke { connection_id: String },
    /// Stop waiting for `call_id` and tell the client.
    Cancel { connection_id: String, call_id: String },
}

/// The gateway's reply to [`Relay::Call`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RelayReply {
    Answered(ClientAnswer),
    /// The person did not answer within the call's limit; the socket was told it is cancelled.
    TimedOut,
    /// The socket is closed or gone: nothing was sent.
    Unreachable,
}

/// How one call to a client ended, wherever its socket is.
pub(super) enum CallEnd {
    /// The socket is closed or gone: nothing was sent.
    Unreachable,
    Answered(ClientAnswer),
    TimedOut,
}

/// Take a call on this node's socket, or say how it ends without being sent.
fn take(connection: &ClientConnection, call_id: &str, lent: bool) -> Result<oneshot::Receiver<ClientAnswer>, CallEnd> {
    if !lent {
        return connection.register(call_id).ok_or(CallEnd::Unreachable);
    }
    connection.register_lent(call_id).map_err(|refused| match refused {
        LentRefused::Closed => CallEnd::Unreachable,
        LentRefused::NotLending => CallEnd::Answered(ClientAnswer::Err(REMOTE_OFF.into())),
    })
}

/// The socket a turn's client tools answer from: in this process, or on another gateway node.
#[derive(Clone)]
pub enum ClientLink {
    Local(Arc<ClientConnection>),
    Remote(RemoteConnection),
}

impl From<Arc<ClientConnection>> for ClientLink {
    fn from(connection: Arc<ClientConnection>) -> Self {
        Self::Local(connection)
    }
}

impl std::fmt::Debug for ClientLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Local(connection) => f.debug_tuple("Local").field(&connection.id).finish(),
            Self::Remote(remote) => f
                .debug_struct("Remote")
                .field("subject", &remote.subject.as_str())
                .field("connection_id", &remote.connection_id)
                .finish(),
        }
    }
}

impl ClientLink {
    pub fn id(&self) -> &str {
        match self {
            Self::Local(connection) => &connection.id,
            Self::Remote(remote) => &remote.connection_id,
        }
    }

    /// Write one frame to the socket. Awaited, so frames reach a remote socket in order.
    pub async fn send(&self, frame: serde_json::Value) {
        match self {
            Self::Local(connection) => {
                connection.send(frame);
            }
            Self::Remote(remote) => {
                remote
                    .publish(Relay::Frame { connection_id: remote.connection_id.clone(), frame })
                    .await
            }
        }
    }

    /// Stop waiting for `call_id` and tell the client. Usable from `Drop`.
    pub fn cancel(&self, call_id: &str) {
        match self {
            Self::Local(connection) => connection.cancel(call_id),
            Self::Remote(remote) => {
                let Ok(runtime) = tokio::runtime::Handle::try_current() else {
                    return;
                };
                let remote = remote.clone();
                let message =
                    Relay::Cancel { connection_id: remote.connection_id.clone(), call_id: call_id.to_string() };
                runtime.spawn(async move { remote.publish(message).await });
            }
        }
    }

    /// Stop lending the socket's tools (`ClientConnection::revoke`).
    pub async fn revoke(&self) {
        match self {
            Self::Local(connection) => connection.revoke(),
            Self::Remote(remote) => {
                remote.publish(Relay::Revoke { connection_id: remote.connection_id.clone() }).await
            }
        }
    }

    /// Send the call's frame and wait up to `limit` for the answer. `sent` runs once the frame is
    /// on its way, before the wait.
    pub(super) async fn call(
        &self,
        call_id: &str,
        frame: serde_json::Value,
        limit: Duration,
        lent: bool,
        sent: impl FnOnce(),
    ) -> CallEnd {
        match self {
            Self::Local(connection) => {
                let answer = match take(connection, call_id, lent) {
                    Ok(answer) => answer,
                    Err(end) => return end,
                };
                connection.send(frame);
                sent();
                match tokio::time::timeout(limit, answer).await {
                    Ok(Ok(answer)) => CallEnd::Answered(answer),
                    Ok(Err(_)) => CallEnd::Answered(ClientAnswer::Disconnected),
                    Err(_) => {
                        connection.cancel(call_id);
                        CallEnd::TimedOut
                    }
                }
            }
            Self::Remote(remote) => {
                let message = Relay::Call {
                    connection_id: remote.connection_id.clone(),
                    call_id: call_id.to_string(),
                    frame,
                    timeout_ms: u64::try_from(limit.as_millis()).unwrap_or(u64::MAX),
                    lent,
                };
                let envelope = match Envelope::json(KIND_CLIENT_RELAY, &message) {
                    Ok(envelope) => envelope,
                    Err(e) => {
                        tracing::warn!(call_id, "a client tool call cannot go on the bus: {e}");
                        return CallEnd::Unreachable;
                    }
                };
                let reply = remote.bus.messaging.request(&remote.subject, envelope, limit + RELAY_MARGIN);
                sent();
                match reply.await {
                    Ok(reply) => match reply.decode::<RelayReply>() {
                        Ok(RelayReply::Answered(answer)) => CallEnd::Answered(answer),
                        Ok(RelayReply::TimedOut) => CallEnd::TimedOut,
                        Ok(RelayReply::Unreachable) => CallEnd::Unreachable,
                        Err(e) => {
                            tracing::warn!(call_id, "an undecodable client tool answer: {e}");
                            CallEnd::Answered(ClientAnswer::Disconnected)
                        }
                    },
                    // Nobody serves that node any more: its sockets are gone with it.
                    Err(BusError::NoResponders) => CallEnd::Unreachable,
                    Err(e) => {
                        tracing::warn!(call_id, subject = %remote.subject.as_str(), "a client tool call got no answer: {e}");
                        self.cancel(call_id);
                        CallEnd::Answered(ClientAnswer::Disconnected)
                    }
                }
            }
        }
    }
}

/// A socket on another gateway node, reached through its `gateway.{node}.client` subject.
#[derive(Clone)]
pub struct RemoteConnection {
    bus: Bus,
    subject: Subject,
    connection_id: String,
}

impl RemoteConnection {
    pub fn new(bus: Bus, node: &str, connection_id: impl Into<String>) -> Self {
        Self { bus, subject: Subject::gateway_client(node), connection_id: connection_id.into() }
    }

    async fn publish(&self, message: Relay) {
        let sent = match Envelope::json(KIND_CLIENT_RELAY, &message) {
            Ok(envelope) => self.bus.messaging.publish(&self.subject, envelope).await,
            Err(e) => Err(e),
        };
        if let Err(e) = sent {
            tracing::warn!(subject = %self.subject.as_str(), "could not reach a client socket on another node: {e}");
        }
    }
}

impl ClientConnections {
    /// The socket `binding` names: this process's own when the binding names this node (and the
    /// socket is still open), otherwise the node's socket reached over `bus`.
    pub fn link(&self, binding: &super::ClientBinding, bus: &Bus) -> Option<ClientLink> {
        if binding.node == self.node() {
            let connection = self.get(&binding.connection_id)?;
            return connection.is_open().then_some(ClientLink::Local(connection));
        }
        Some(ClientLink::Remote(RemoteConnection::new(bus.clone(), &binding.node, &binding.connection_id)))
    }
}

/// Subscribe to this node's `gateway.{node}.client`. Subscribed before it returns, so nothing
/// sent after is missed; [`ClientRelay::run`] then serves it until the bus closes it.
pub async fn serve(bus: Bus, connections: ClientConnections) -> crate::Result<ClientRelay> {
    let subject = Subject::gateway_client(connections.node());
    let subscription = bus
        .messaging
        .subscribe(SubjectPattern::from(&subject))
        .await
        .map_err(|e| crate::error::VizierError(format!("cannot serve {}: {e}", subject.as_str())))?;
    Ok(ClientRelay { bus, connections, subscription })
}

/// The serving end of this node's client tool subject.
pub struct ClientRelay {
    bus: Bus,
    connections: ClientConnections,
    subscription: vizier_schema::Subscription,
}

impl ClientRelay {
    pub async fn run(mut self) -> crate::Result<()> {
        while let Some((_, envelope)) = self.subscription.recv().await {
            let message = match envelope.decode::<Relay>() {
                Ok(message) => message,
                Err(e) => {
                    tracing::warn!("dropping an undecodable client relay message: {e}");
                    continue;
                }
            };
            match message {
                Relay::Frame { connection_id, frame } => {
                    if let Some(connection) = self.connections.get(&connection_id) {
                        connection.send(frame);
                    }
                }
                Relay::Cancel { connection_id, call_id } => {
                    if let Some(connection) = self.connections.get(&connection_id) {
                        connection.cancel(&call_id);
                    }
                }
                Relay::Revoke { connection_id } => {
                    if let Some(connection) = self.connections.get(&connection_id) {
                        connection.revoke();
                    }
                }
                Relay::Call { connection_id, call_id, frame, timeout_ms, lent } => {
                    // Registered and written here, in arrival order; only the wait is spawned.
                    let answer = self
                        .connections
                        .get(&connection_id)
                        .ok_or(CallEnd::Unreachable)
                        .and_then(|connection| take(&connection, &call_id, lent).map(|answer| (connection, answer)));
                    let bus = self.bus.clone();
                    let (connection, answer) = match answer {
                        Ok(taken) => taken,
                        Err(CallEnd::Answered(answer)) => {
                            reply(&bus, &envelope, RelayReply::Answered(answer)).await;
                            continue;
                        }
                        Err(_) => {
                            reply(&bus, &envelope, RelayReply::Unreachable).await;
                            continue;
                        }
                    };
                    connection.send(frame);
                    tokio::spawn(async move {
                        let outcome =
                            match tokio::time::timeout(Duration::from_millis(timeout_ms), answer).await {
                                Ok(Ok(answer)) => RelayReply::Answered(answer),
                                Ok(Err(_)) => RelayReply::Answered(ClientAnswer::Disconnected),
                                Err(_) => {
                                    connection.cancel(&call_id);
                                    RelayReply::TimedOut
                                }
                            };
                        reply(&bus, &envelope, outcome).await;
                    });
                }
            }
        }
        Err(crate::error::VizierError("the client relay subscription closed".into()))
    }
}

async fn reply(bus: &Bus, request: &Envelope, outcome: RelayReply) {
    match Envelope::json(KIND_CLIENT_RELAY_REPLY, &outcome) {
        Ok(out) => {
            if let Err(e) = vizier_schema::reply(bus.messaging.as_ref(), request, out).await {
                tracing::warn!("could not return a client tool answer: {e}");
            }
        }
        Err(e) => tracing::warn!("a client tool answer cannot go on the bus: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn binding(node: &str, connection_id: &str) -> super::super::ClientBinding {
        super::super::ClientBinding {
            node: node.into(),
            connection_id: connection_id.into(),
            tools: vec![],
            categories: vec![],
        }
    }

    #[tokio::test]
    async fn a_call_from_another_node_is_answered_by_the_socket_that_declared_it() {
        let bus = vizier_schema::InProcess::new().bus();
        let gateway = ClientConnections::for_node("gw-a");
        let (connection, mut frames) = ClientConnection::for_tests();
        let bound = gateway.bind(&connection, vec![], vec![]);
        assert_eq!(bound.node, "gw-a");
        tokio::spawn(serve(bus.clone(), gateway).await.unwrap().run());

        let worker = ClientConnections::for_node("worker-1");
        let link = worker.link(&bound, &bus).expect("a remote socket is assumed open");
        assert!(matches!(link, ClientLink::Remote(_)));
        link.send(json!({ "hello": 1 })).await;
        assert_eq!(frames.recv().await.unwrap(), json!({ "hello": 1 }));

        let call = tokio::spawn({
            let link = link.clone();
            async move { link.call("c1", json!({ "client_tool_call": {} }), Duration::from_secs(5), false, || {}).await }
        });
        assert_eq!(frames.recv().await.unwrap(), json!({ "client_tool_call": {} }));
        assert!(connection.answer("c1", ClientAnswer::ok(json!({ "hex": "#fff" }))));
        match call.await.unwrap() {
            CallEnd::Answered(answer) => assert_eq!(answer, ClientAnswer::ok(json!({ "hex": "#fff" }))),
            _ => panic!("expected an answer"),
        }
    }

    #[tokio::test]
    async fn a_socket_the_gateway_no_longer_holds_is_unreachable() {
        let bus = vizier_schema::InProcess::new().bus();
        let gateway = ClientConnections::for_node("gw-a");
        tokio::spawn(serve(bus.clone(), gateway).await.unwrap().run());
        let link = ClientConnections::for_node("w").link(&binding("gw-a", "gone"), &bus).unwrap();
        match link.call("c1", json!({}), Duration::from_secs(5), false, || {}).await {
            CallEnd::Unreachable => {}
            _ => panic!("expected unreachable"),
        }
        // A node nobody serves is gone with its sockets.
        let link = ClientConnections::for_node("w").link(&binding("gw-z", "x"), &bus).unwrap();
        assert!(matches!(
            link.call("c1", json!({}), Duration::from_secs(5), false, || {}).await,
            CallEnd::Unreachable
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn an_unanswered_remote_call_times_out_and_the_socket_is_told() {
        let bus = vizier_schema::InProcess::new().bus();
        let gateway = ClientConnections::for_node("gw-a");
        let (connection, mut frames) = ClientConnection::for_tests();
        let bound = gateway.bind(&connection, vec![], vec![]);
        tokio::spawn(serve(bus.clone(), gateway).await.unwrap().run());
        let link = ClientConnections::for_node("w").link(&bound, &bus).unwrap();
        let end = link.call("c1", json!({ "call": 1 }), Duration::from_secs(2), false, || {}).await;
        assert!(matches!(end, CallEnd::TimedOut));
        assert_eq!(frames.recv().await.unwrap(), json!({ "call": 1 }));
        assert_eq!(frames.recv().await.unwrap()["client_tool_cancelled"]["call_id"], "c1");
    }

    #[tokio::test]
    async fn revoking_from_another_node_ends_the_lent_call_there() {
        let bus = vizier_schema::InProcess::new().bus();
        let gateway = ClientConnections::for_node("gw-a");
        let (connection, mut frames) = ClientConnection::for_tests();
        let bound = gateway.bind(&connection, vec![], vec![]);
        connection.lend();
        tokio::spawn(serve(bus.clone(), gateway).await.unwrap().run());
        let link = ClientConnections::for_node("gw-b").link(&bound, &bus).unwrap();

        let call = tokio::spawn({
            let link = link.clone();
            async move { link.call("c1", json!({ "call": 1 }), Duration::from_secs(5), true, || {}).await }
        });
        assert_eq!(frames.recv().await.unwrap(), json!({ "call": 1 }));
        link.revoke().await;
        let off = |end| matches!(end, CallEnd::Answered(ClientAnswer::Err(e)) if e == REMOTE_OFF);
        assert!(off(call.await.unwrap()));
        assert_eq!(frames.recv().await.unwrap()["client_tool_cancelled"]["call_id"], "c1");
        assert!(off(link.call("c2", json!({}), Duration::from_secs(5), true, || {}).await), "a later one too");
    }

    #[test]
    fn a_binding_of_this_node_resolves_to_the_local_socket_or_to_nothing() {
        let bus = vizier_schema::InProcess::new().bus();
        let connections = ClientConnections::new();
        let (connection, _frames) = ClientConnection::for_tests();
        let bound = connections.bind(&connection, vec![], vec![]);
        assert_eq!(bound.node, super::super::LOCAL_NODE);
        assert!(matches!(connections.link(&bound, &bus), Some(ClientLink::Local(_))));
        connection.close();
        assert!(connections.link(&bound, &bus).is_none(), "a closed socket reads as closed");
        assert!(connections.link(&binding(super::super::LOCAL_NODE, "nope"), &bus).is_none());
    }
}
