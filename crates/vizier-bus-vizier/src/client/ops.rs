//! The three bus traits, each call forwarded to the bus node.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::time::Instant;
use vizier_schema::{
    BusError, Envelope, Lease, LeaseWatch, Leases, Messaging, Revision, SUBSCRIPTION_DEPTH,
    SharedState, StateWatch, Subject, SubjectPattern, Subscription, Versioned, Watch,
};

use super::link::{LeaseWatchEntry, StateWatchEntry, SubEntry, Unanswered, lock_map};
use super::run::Client;
use crate::frame::{Frame, LeaseWire, millis};

/// How long a lease or state call waits for the bus. Well inside a lease's TTL, so a renewal
/// that gets no answer still fails while the holder can act on it.
const CALL_WAIT: Duration = Duration::from_secs(5);

/// Extra time a request waits beyond its own timeout, which the bus enforces.
const REQUEST_SLACK: Duration = Duration::from_secs(5);

pub(crate) struct Ops {
    pub client: Arc<Client>,
}

/// A lease or state call that got no answer: the holder must treat it as failed.
fn unanswered(_: Unanswered) -> BusError {
    BusError::Closed
}

fn unexpected() -> BusError {
    BusError::Decode("an unexpected answer from the bus".into())
}

impl Ops {
    async fn call(&self, make: impl FnOnce(u64) -> Frame) -> Result<Frame, BusError> {
        self.client.link.call(make, CALL_WAIT).await.map_err(unanswered)
    }
}

fn done(frame: Frame) -> Result<(), BusError> {
    match frame {
        Frame::Done { result, .. } => result.map_err(BusError::from),
        _ => Err(unexpected()),
    }
}

fn lease(frame: Frame, sent: Instant) -> Result<Lease, BusError> {
    match frame {
        Frame::LeaseReply { result, .. } => result.map(|wire| wire.into_lease(sent)).map_err(BusError::from),
        _ => Err(unexpected()),
    }
}

fn revision(frame: Frame) -> Result<Revision, BusError> {
    match frame {
        Frame::Rev { result, .. } => result.map(Revision).map_err(BusError::from),
        _ => Err(unexpected()),
    }
}

#[async_trait]
impl Messaging for Ops {
    async fn publish(&self, subject: &Subject, envelope: Envelope) -> Result<(), BusError> {
        envelope.check_size()?;
        let link = &self.client.link;
        if link.send(Frame::Publish { subject: subject.to_string(), envelope }).await.is_err() {
            // At most once: a message published while the bus is away is lost, and says so.
            link.lost_while_disconnected();
        }
        Ok(())
    }

    async fn request(&self, subject: &Subject, envelope: Envelope, timeout: Duration) -> Result<Envelope, BusError> {
        envelope.check_size()?;
        let subject = subject.to_string();
        let timeout_ms = millis(timeout);
        let asked = self
            .client
            .link
            .call(|call| Frame::Request { call, subject, envelope, timeout_ms }, timeout + REQUEST_SLACK)
            .await;
        match asked {
            Ok(Frame::Reply { result, .. }) => result.map_err(BusError::from),
            Ok(_) => Err(unexpected()),
            // A request never hangs and fails only two ways; a lost link is a timeout.
            Err(_) => Err(BusError::Timeout),
        }
    }

    async fn subscribe(&self, pattern: SubjectPattern) -> Result<Subscription, BusError> {
        let link = &self.client.link;
        let sub = link.handle_id();
        let (tx, rx) = Subscription::channel(SUBSCRIPTION_DEPTH);
        let text = pattern.to_string();
        lock_map(&link.subs).insert(sub, SubEntry { pattern: text.clone(), tx });
        match link.call(|call| Frame::Subscribe { call, sub, pattern: text }, CALL_WAIT).await {
            Ok(Frame::Done { result: Ok(()), .. }) => Ok(rx),
            Ok(Frame::Done { result: Err(e), .. }) => {
                lock_map(&link.subs).remove(&sub);
                Err(BusError::from(e))
            }
            Ok(_) => {
                lock_map(&link.subs).remove(&sub);
                Err(unexpected())
            }
            // Kept: the next connection registers it.
            Err(_) => Ok(rx),
        }
    }
}

#[async_trait]
impl Leases for Ops {
    async fn acquire(&self, name: &str, ttl: Duration) -> Result<Lease, BusError> {
        let sent = Instant::now();
        let name = name.to_string();
        lease(self.call(|call| Frame::Acquire { call, name, ttl_ms: millis(ttl) }).await?, sent)
    }

    async fn renew(&self, held: &Lease) -> Result<Lease, BusError> {
        let sent = Instant::now();
        let wire = LeaseWire::from_lease(held);
        lease(self.call(|call| Frame::Renew { call, lease: wire }).await?, sent)
    }

    async fn release(&self, held: Lease) -> Result<(), BusError> {
        let wire = LeaseWire::from_lease(&held);
        done(self.call(|call| Frame::Release { call, lease: wire }).await?)
    }

    async fn watch(&self, name: &str) -> Result<LeaseWatch, BusError> {
        let link = &self.client.link;
        let watch = link.handle_id();
        let (tx, rx) = Watch::channel();
        let name = name.to_string();
        lock_map(&link.lease_watches).insert(watch, LeaseWatchEntry { name: name.clone(), tx, held: false });
        register(link.call(|call| Frame::WatchLease { call, watch, name }, CALL_WAIT).await, || {
            lock_map(&link.lease_watches).remove(&watch);
        })?;
        Ok(rx)
    }
}

#[async_trait]
impl SharedState for Ops {
    async fn get(&self, key: &str) -> Result<Option<Versioned>, BusError> {
        let key = key.to_string();
        match self.call(|call| Frame::Get { call, key }).await? {
            Frame::Value { result, .. } => result.map(|v| v.map(Into::into)).map_err(BusError::from),
            _ => Err(unexpected()),
        }
    }

    async fn put(&self, key: &str, value: Vec<u8>) -> Result<Revision, BusError> {
        let key = key.to_string();
        revision(self.call(|call| Frame::Put { call, key, value }).await?)
    }

    async fn put_ttl(&self, key: &str, value: Vec<u8>, ttl: Duration) -> Result<Revision, BusError> {
        let key = key.to_string();
        revision(self.call(|call| Frame::PutTtl { call, key, value, ttl_ms: millis(ttl) }).await?)
    }

    async fn cas(&self, key: &str, expected: Option<Revision>, value: Vec<u8>) -> Result<Revision, BusError> {
        let key = key.to_string();
        let expected = expected.map(|r| r.0);
        revision(self.call(|call| Frame::Cas { call, key, expected, value }).await?)
    }

    async fn delete(&self, key: &str) -> Result<(), BusError> {
        let key = key.to_string();
        done(self.call(|call| Frame::Delete { call, key }).await?)
    }

    async fn watch(&self, prefix: &str) -> Result<StateWatch, BusError> {
        let link = &self.client.link;
        let watch = link.handle_id();
        let (tx, rx) = Watch::channel();
        let prefix = prefix.to_string();
        let entry = StateWatchEntry { prefix: prefix.clone(), tx, known: HashMap::new() };
        lock_map(&link.state_watches).insert(watch, entry);
        register(link.call(|call| Frame::WatchState { call, watch, prefix }, CALL_WAIT).await, || {
            lock_map(&link.state_watches).remove(&watch);
        })?;
        Ok(rx)
    }
}

/// The outcome of registering a watch. One the bus refused is removed; one that got no answer
/// stays, for the next connection to register.
fn register(answer: Result<Frame, Unanswered>, forget: impl FnOnce()) -> Result<(), BusError> {
    match answer {
        Ok(Frame::Done { result: Ok(()), .. }) | Err(_) => Ok(()),
        Ok(Frame::Done { result: Err(e), .. }) => {
            forget();
            Err(BusError::from(e))
        }
        Ok(_) => {
            forget();
            Err(unexpected())
        }
    }
}
