//! One node's connection to the bus.

use std::collections::HashMap;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use vizier_schema::{FLEET_PROTOCOL, Leases, Messaging, SharedState, WIRE_VERSION};

use super::Shared;
use crate::frame::{
    self, BoxIo, Frame, HANDSHAKE_TIMEOUT, LeaseWire, PROTO, RefuseReason, Wire, WireError,
};

/// A node that sends nothing for this long is gone; nodes ping well inside it.
const IDLE: Duration = Duration::from_secs(30);

/// Frames waiting to be written to one node. A node that falls behind makes its own
/// subscriptions lose messages on the bus side, never slows a publisher.
const OUT_DEPTH: usize = 8192;

pub(super) async fn run(shared: Arc<Shared>, io: BoxIo, peer: String) {
    let mut wire = Wire::new(io);
    let client = match tokio::time::timeout(HANDSHAKE_TIMEOUT, wire.recv()).await {
        Ok(Ok(Frame::Hello { proto, wire: wire_version, fleet, token, client })) => {
            let refusal = if proto != PROTO {
                Some(RefuseReason::ProtoMismatch { have: PROTO })
            } else if wire_version != WIRE_VERSION {
                Some(RefuseReason::WireMismatch { have: WIRE_VERSION })
            } else if fleet != FLEET_PROTOCOL {
                Some(RefuseReason::FleetMismatch { have: FLEET_PROTOCOL })
            } else if !shared.token.matches(&token) {
                Some(RefuseReason::BadToken)
            } else {
                None
            };
            if let Some(reason) = refusal {
                tracing::warn!(%peer, %reason, "bus: refused a node");
                let _ = wire.send(&Frame::Refused { reason }).await;
                return;
            }
            client
        }
        Ok(Ok(_)) => {
            tracing::warn!(%peer, "bus: closed a connection that did not start with hello");
            return;
        }
        Ok(Err(fault)) => {
            tracing::debug!(%peer, %fault, "bus: a connection closed before hello");
            return;
        }
        Err(_) => {
            tracing::warn!(%peer, "bus: closed a connection that sent no hello in time");
            return;
        }
    };
    if wire.send(&Frame::Welcome { instance: shared.instance, fleet: FLEET_PROTOCOL }).await.is_err() {
        return;
    }
    tracing::info!(%peer, %client, "bus: node connected");

    let (mut writer, mut reader) = wire.split();
    let (out, mut queued) = mpsc::channel::<Frame>(OUT_DEPTH);
    // Held for the life of this future, so a connection stopped from outside closes for real.
    let _writing = AbortOnDrop(tokio::spawn(async move {
        while let Some(frame) = queued.recv().await {
            if writer.send(&frame).await.is_err() {
                break;
            }
        }
    }));

    let mut conn = Conn { shared, out, handles: HashMap::new() };
    let why = loop {
        match tokio::time::timeout(IDLE, reader.recv()).await {
            Ok(Ok(frame)) => {
                if !conn.handle(frame).await {
                    break "its queue closed".to_string();
                }
            }
            Ok(Err(fault)) => break fault.to_string(),
            Err(_) => break "it went quiet".to_string(),
        }
    };
    // Its subscriptions and watches go with it (when `conn` drops). Its leases do not: they run
    // out by their TTL, so ownership never moves sooner than a lease allows.
    drop(conn);
    tracing::info!(%peer, %client, reason = %why, "bus: node disconnected");
}

struct Conn {
    shared: Arc<Shared>,
    out: mpsc::Sender<Frame>,
    /// Subscription and watch forwarders, by the node's id for them.
    handles: HashMap<u64, JoinHandle<()>>,
}

struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        for (_, handle) in self.handles.drain() {
            handle.abort();
        }
    }
}

impl Conn {
    async fn send(&self, frame: Frame) -> bool {
        self.out.send(frame).await.is_ok()
    }

    /// Act on one frame; `false` once nothing more can be written to the node.
    async fn handle(&mut self, frame: Frame) -> bool {
        let bus = &self.shared.bus;
        match frame {
            Frame::Ping => self.send(Frame::Pong).await,
            // Applied here, in arrival order, so one node's messages keep their order.
            Frame::Publish { subject, envelope } => {
                if let Ok(subject) = frame::subject(subject) {
                    let _ = bus.publish(&subject, envelope).await;
                }
                true
            }
            Frame::Request { call, subject, envelope, timeout_ms } => {
                let subject = match frame::subject(subject) {
                    Ok(subject) => subject,
                    Err(e) => return self.send(Frame::Reply { call, result: Err(e.into()) }).await,
                };
                let bus = bus.clone();
                let mut asking = Box::pin(async move {
                    bus.request(&subject, envelope, Duration::from_millis(timeout_ms)).await
                });
                // The first poll routes the request, so it keeps its place among this node's
                // publishes; only the wait for the answer runs apart.
                match futures::poll!(&mut asking) {
                    Poll::Ready(result) => {
                        self.send(Frame::Reply { call, result: result.map_err(WireError::from) }).await
                    }
                    Poll::Pending => {
                        let out = self.out.clone();
                        tokio::spawn(async move {
                            let result = asking.await.map_err(WireError::from);
                            let _ = out.send(Frame::Reply { call, result }).await;
                        });
                        true
                    }
                }
            }
            Frame::Subscribe { call, sub, pattern } => {
                let pattern = match frame::pattern(pattern) {
                    Ok(pattern) => pattern,
                    Err(e) => return self.send(Frame::Done { call, result: Err(e.into()) }).await,
                };
                let result = match bus.subscribe(pattern).await {
                    Ok(mut subscription) => {
                        let out = self.out.clone();
                        let task = tokio::spawn(async move {
                            while let Some((subject, envelope)) = subscription.recv().await {
                                let lost = subscription.lagged();
                                if lost > 0 && out.send(Frame::Lagged { sub, count: lost }).await.is_err() {
                                    return;
                                }
                                let deliver = Frame::Deliver { sub, subject: subject.to_string(), envelope };
                                if out.send(deliver).await.is_err() {
                                    return;
                                }
                            }
                        });
                        self.replace(sub, task);
                        Ok(())
                    }
                    Err(e) => Err(e.into()),
                };
                self.send(Frame::Done { call, result }).await
            }
            Frame::Unsubscribe { sub } | Frame::Unwatch { watch: sub } => {
                if let Some(task) = self.handles.remove(&sub) {
                    task.abort();
                }
                true
            }

            Frame::Acquire { call, name, ttl_ms } => {
                let result = bus.acquire(&name, Duration::from_millis(ttl_ms)).await;
                let result = result.map(|lease| LeaseWire::from_lease(&lease)).map_err(WireError::from);
                self.send(Frame::LeaseReply { call, result }).await
            }
            Frame::Renew { call, lease } => {
                let lease = lease.into_lease(tokio::time::Instant::now());
                let result = bus.renew(&lease).await;
                let result = result.map(|lease| LeaseWire::from_lease(&lease)).map_err(WireError::from);
                self.send(Frame::LeaseReply { call, result }).await
            }
            Frame::Release { call, lease } => {
                let result = bus.release(lease.into_lease(tokio::time::Instant::now())).await;
                self.send(Frame::Done { call, result: result.map_err(WireError::from) }).await
            }
            Frame::WatchLease { call, watch, name } => {
                let result = match Leases::watch(bus, &name).await {
                    Ok(mut events) => {
                        let out = self.out.clone();
                        let task = tokio::spawn(async move {
                            while let Some(event) = events.recv().await {
                                if out.send(Frame::LeaseEvent { watch, event: event.into() }).await.is_err() {
                                    return;
                                }
                            }
                        });
                        self.replace(watch, task);
                        Ok(())
                    }
                    Err(e) => Err(e.into()),
                };
                self.send(Frame::Done { call, result }).await
            }
            Frame::LeaseHolder { call, name } => {
                let holder = bus.lease_holder(&name).map(|(holder, token)| (holder, token.0));
                self.send(Frame::Holder { call, holder }).await
            }

            Frame::Get { call, key } => {
                let result = bus.get(&key).await.map(|v| v.map(Into::into)).map_err(WireError::from);
                self.send(Frame::Value { call, result }).await
            }
            Frame::Put { call, key, value } => {
                let result = bus.put(&key, value).await.map(|r| r.0).map_err(WireError::from);
                self.send(Frame::Rev { call, result }).await
            }
            Frame::PutTtl { call, key, value, ttl_ms } => {
                let result = bus.put_ttl(&key, value, Duration::from_millis(ttl_ms)).await;
                self.send(Frame::Rev { call, result: result.map(|r| r.0).map_err(WireError::from) }).await
            }
            Frame::Cas { call, key, expected, value } => {
                let result = bus.cas(&key, expected.map(vizier_schema::Revision), value).await;
                self.send(Frame::Rev { call, result: result.map(|r| r.0).map_err(WireError::from) }).await
            }
            Frame::Delete { call, key } => {
                let result = bus.delete(&key).await.map_err(WireError::from);
                self.send(Frame::Done { call, result }).await
            }
            Frame::WatchState { call, watch, prefix } => {
                let result = match SharedState::watch(bus, &prefix).await {
                    Ok(mut events) => {
                        let out = self.out.clone();
                        let task = tokio::spawn(async move {
                            while let Some(event) = events.recv().await {
                                if out.send(Frame::StateEvent { watch, event: event.into() }).await.is_err() {
                                    return;
                                }
                            }
                        });
                        self.replace(watch, task);
                        Ok(())
                    }
                    Err(e) => Err(e.into()),
                };
                self.send(Frame::Done { call, result }).await
            }
            Frame::Snapshot { call, prefix } => {
                let entries = bus.snapshot(&prefix).into_iter().map(|(k, v)| (k, v.into())).collect();
                self.send(Frame::Entries { call, entries }).await
            }

            // Frames only the bus sends, or a second hello: ignored, as a node never sends them.
            other => {
                tracing::debug!(frame = ?std::mem::discriminant(&other), "bus: ignored an unexpected frame");
                true
            }
        }
    }

    fn replace(&mut self, id: u64, task: JoinHandle<()>) {
        if let Some(old) = self.handles.insert(id, task) {
            old.abort();
        }
    }
}
