//! Keeping a node connected: the handshake, reading and writing, and reconnecting with backoff,
//! then catching every subscription and watch up with what changed meanwhile.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use vizier_schema::{FLEET_PROTOCOL, LeaseEvent, StateEvent, WIRE_VERSION};

use super::link::{Link, lock_map};
use super::{ConnectError, Dial};
use crate::frame::{Frame, HANDSHAKE_TIMEOUT, PROTO, RefuseReason, Wire, WireReader};
use crate::token::BusToken;

/// How often an otherwise quiet node shows it is alive, and sweeps handles dropped here.
const PING_EVERY: Duration = Duration::from_secs(5);
/// Silence from the bus for this long means the connection is dead.
const SILENCE: Duration = Duration::from_secs(15);
/// Frames queued for the bus before a sender waits.
const OUT_DEPTH: usize = 8192;
const BACKOFF_FIRST: Duration = Duration::from_millis(100);
const BACKOFF_MAX: Duration = Duration::from_secs(5);
/// How long a catch-up call may take before the next reconnect retries it.
const CATCH_UP_WAIT: Duration = Duration::from_secs(10);

/// A running client. Dropping it stops reconnecting.
pub(crate) struct Client {
    pub link: Arc<Link>,
    task: JoinHandle<()>,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.task.abort();
        self.link.disconnected();
    }
}

struct Hello {
    dial: Arc<dyn Dial>,
    token: BusToken,
    client: String,
}

enum Failed {
    Unreachable(String),
    Refused(RefuseReason),
}

impl Hello {
    /// Open a stream and shake hands; the bus's instance id on success.
    async fn establish(&self) -> Result<(Wire, u128), Failed> {
        let attempt = async {
            let io = self.dial.dial().await.map_err(|e| Failed::Unreachable(e.kind().to_string()))?;
            let mut wire = Wire::new(io);
            let hello = Frame::Hello {
                proto: PROTO,
                wire: WIRE_VERSION,
                fleet: FLEET_PROTOCOL,
                token: self.token.expose().to_string(),
                client: self.client.clone(),
            };
            wire.send(&hello).await.map_err(|e| Failed::Unreachable(e.to_string()))?;
            match wire.recv().await {
                Ok(Frame::Welcome { instance, .. }) => Ok((wire, instance)),
                Ok(Frame::Refused { reason }) => Err(Failed::Refused(reason)),
                Ok(_) => Err(Failed::Unreachable("an unexpected answer to hello".into())),
                Err(e) => Err(Failed::Unreachable(e.to_string())),
            }
        };
        match tokio::time::timeout(HANDSHAKE_TIMEOUT, attempt).await {
            Ok(result) => result,
            Err(_) => Err(Failed::Unreachable("timed out".into())),
        }
    }
}

/// Connect once, then keep the link up in the background.
pub(crate) async fn start(dial: Arc<dyn Dial>, token: BusToken, client: String) -> Result<Client, ConnectError> {
    let hello = Hello { dial, token, client };
    let (wire, instance) = hello.establish().await.map_err(|failed| match failed {
        Failed::Unreachable(why) => ConnectError::Unreachable(why),
        Failed::Refused(reason) => ConnectError::Refused(reason),
    })?;
    tracing::info!("connected to the vizier bus");
    let link = Arc::new(Link::new());
    // Attached before returning, so the first call made on the bus finds the connection.
    let attached = attach(&link, wire);
    let task = tokio::spawn(keep_up(link.clone(), hello, attached, instance));
    Ok(Client { link, task })
}

/// A connection in use: its reader, and the tasks that write to it and keep it alive.
struct Attached {
    reader: WireReader,
    tasks: Vec<AbortOnDrop>,
}

/// Stops its task when dropped, so stopping the client stops everything it started.
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn attach(link: &Arc<Link>, wire: Wire) -> Attached {
    let (mut writer, reader) = wire.split();
    let (out, mut queued) = mpsc::channel::<Frame>(OUT_DEPTH);
    let writing = tokio::spawn(async move {
        while let Some(frame) = queued.recv().await {
            if writer.send(&frame).await.is_err() {
                break;
            }
        }
    });
    link.connected(out);
    let pinging = tokio::spawn(ping(link.clone()));
    Attached { reader, tasks: vec![AbortOnDrop(writing), AbortOnDrop(pinging)] }
}

async fn keep_up(link: Arc<Link>, hello: Hello, mut attached: Attached, mut instance: u128) {
    loop {
        let why = read(&link, attached.reader).await;
        drop(attached.tasks);
        link.disconnected();
        tracing::warn!(reason = %why, "lost the vizier bus; reconnecting");

        let mut wait = BACKOFF_FIRST;
        let mut last_refusal: Option<RefuseReason> = None;
        let wire = loop {
            tokio::time::sleep(jitter(wait)).await;
            match hello.establish().await {
                Ok((wire, now)) => {
                    if now != instance {
                        tracing::warn!("the vizier bus restarted: its leases and shared state start empty");
                    }
                    tracing::info!("reconnected to the vizier bus");
                    instance = now;
                    break wire;
                }
                Err(Failed::Refused(reason)) => {
                    if last_refusal != Some(reason) {
                        tracing::error!(%reason, "the vizier bus refused this node; retrying");
                        last_refusal = Some(reason);
                    }
                }
                Err(Failed::Unreachable(why)) => tracing::debug!(%why, "vizier bus still unreachable"),
            }
            wait = (wait * 2).min(BACKOFF_MAX);
        };
        attached = attach(&link, wire);
        attached.tasks.push(AbortOnDrop(tokio::spawn(catch_up(link.clone()))));
    }
}

/// Dispatch frames until the connection fails; why it did.
async fn read(link: &Link, mut reader: WireReader) -> String {
    loop {
        match tokio::time::timeout(SILENCE, reader.recv()).await {
            Ok(Ok(frame)) => link.dispatch(frame),
            Ok(Err(fault)) => return fault.to_string(),
            Err(_) => return "the bus went quiet".into(),
        }
    }
}

async fn ping(link: Arc<Link>) {
    let mut every = tokio::time::interval(PING_EVERY);
    every.tick().await;
    loop {
        every.tick().await;
        for id in link.sweep() {
            let _ = link.send(Frame::Unwatch { watch: id }).await;
        }
        if link.send(Frame::Ping).await.is_err() {
            return;
        }
    }
}

/// After a reconnect: register every live handle again, then report what changed while away.
/// A bus that restarted comes back empty, which watchers hear as every key deleted.
async fn catch_up(link: Arc<Link>) {
    let subs: Vec<(u64, String)> =
        lock_map(&link.subs).iter().map(|(id, e)| (*id, e.pattern.clone())).collect();
    for (sub, pattern) in subs {
        let _ = link.call(|call| Frame::Subscribe { call, sub, pattern }, CATCH_UP_WAIT).await;
    }

    let leases: Vec<(u64, String)> =
        lock_map(&link.lease_watches).iter().map(|(id, e)| (*id, e.name.clone())).collect();
    for (watch, name) in leases {
        let registered = link.call(|call| Frame::WatchLease { call, watch, name: name.clone() }, CATCH_UP_WAIT);
        if registered.await.is_err() {
            return;
        }
        let Ok(Frame::Holder { holder, .. }) =
            link.call(|call| Frame::LeaseHolder { call, name: name.clone() }, CATCH_UP_WAIT).await
        else {
            return;
        };
        let mut watches = lock_map(&link.lease_watches);
        if let Some(entry) = watches.get_mut(&watch)
            && entry.held
            && holder.is_none()
        {
            entry.held = false;
            entry.tx.send(LeaseEvent::Expired);
        }
    }

    let states: Vec<(u64, String)> =
        lock_map(&link.state_watches).iter().map(|(id, e)| (*id, e.prefix.clone())).collect();
    for (watch, prefix) in states {
        let registered =
            link.call(|call| Frame::WatchState { call, watch, prefix: prefix.clone() }, CATCH_UP_WAIT);
        if registered.await.is_err() {
            return;
        }
        // Answered after every event queued before it, so the difference below is exact.
        let Ok(Frame::Entries { entries, .. }) =
            link.call(|call| Frame::Snapshot { call, prefix: prefix.clone() }, CATCH_UP_WAIT).await
        else {
            return;
        };
        let now: HashMap<String, _> = entries.into_iter().collect();
        let mut watches = lock_map(&link.state_watches);
        let Some(entry) = watches.get_mut(&watch) else { continue };
        let gone: Vec<String> = entry.known.keys().filter(|k| !now.contains_key(*k)).cloned().collect();
        for key in gone {
            entry.known.remove(&key);
            entry.tx.send(StateEvent::Delete { key });
        }
        for (key, value) in now {
            if entry.known.get(&key) != Some(&value.revision) {
                entry.known.insert(key.clone(), value.revision);
                entry.tx.send(StateEvent::Put { key, value: value.into() });
            }
        }
    }
}

/// `wait` give or take a fifth, so nodes that lost the bus together do not return in step.
fn jitter(wait: Duration) -> Duration {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let per_mille = 800 + u64::from(nanos % 401);
    wait * u32::try_from(per_mille).unwrap_or(1000) / 1000
}
