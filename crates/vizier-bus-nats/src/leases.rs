//! `Leases` over the `vizier_leases` KV bucket, one key per lease with a per-key TTL.
//!
//! The fencing token is the revision of the acquiring write. Revisions are the bucket stream's
//! sequence, so they only grow, across holders and expiry takeovers alike. A renew writes again
//! and moves the revision, which the returned [`Lease`] carries in `revision` while the token
//! stays fixed. Expiry is the server's: nothing here compares clocks between nodes.

use std::time::Duration;

use async_nats::jetstream::kv::Operation;
use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use serde_json::{Value, json};
use tokio::time::Instant;
use vizier_schema::{BusError, FencingToken, Lease, LeaseEvent, LeaseWatch, Leases, Watch};

use crate::keys;
use crate::kv::{Bucket, Write, WriteError, closed};
use crate::state::closed_watcher;

/// The leases half of the NATS bus.
#[derive(Clone)]
pub struct NatsLeases {
    bucket: Bucket,
}

impl NatsLeases {
    pub(crate) fn new(bucket: Bucket) -> Self {
        Self { bucket }
    }
}

/// The record of an acquisition names no token: the server assigns the revision as it stores
/// it. A renewal carries the token, so a watcher that starts mid-hold still reports the right one.
fn record(holder: &str, ttl: Duration, token: Option<FencingToken>) -> Bytes {
    let mut v = json!({ "holder": holder, "ttl_ms": ttl.as_millis() as u64 });
    if let Some(token) = token {
        v["token"] = json!(token.0);
    }
    Bytes::from(v.to_string())
}

struct Record {
    holder: String,
    token: Option<FencingToken>,
}

fn parse(value: &[u8]) -> Option<Record> {
    let v: Value = serde_json::from_slice(value).ok()?;
    Some(Record {
        holder: v.get("holder")?.as_str()?.to_string(),
        token: v.get("token").and_then(Value::as_u64).map(FencingToken),
    })
}

#[async_trait]
impl Leases for NatsLeases {
    async fn acquire(&self, name: &str, ttl: Duration) -> Result<Lease, BusError> {
        // Taken before the write, so the holder's idea of its deadline is never later than the
        // server's.
        let started = Instant::now();
        let holder = uuid::Uuid::new_v4().simple().to_string();
        let revision = match self.bucket.create(&keys::encode(name), record(&holder, ttl, None), Some(ttl)).await {
            Ok(revision) => revision,
            Err(WriteError::WrongRevision) => return Err(BusError::LeaseHeld),
            Err(WriteError::Other(e)) => return Err(e),
        };
        Ok(Lease {
            name: name.to_string(),
            holder,
            token: FencingToken(revision),
            ttl,
            expires_at: started + ttl,
            revision,
        })
    }

    async fn renew(&self, lease: &Lease) -> Result<Lease, BusError> {
        let started = Instant::now();
        let w = Write { expected: Some(lease.revision), ttl: Some(lease.ttl), delete: false };
        let value = record(&lease.holder, lease.ttl, Some(lease.token));
        match self.bucket.write(&keys::encode(&lease.name), value, w).await {
            Ok(revision) => Ok(Lease { expires_at: started + lease.ttl, revision, ..lease.clone() }),
            Err(WriteError::WrongRevision) => Err(BusError::LeaseLost),
            Err(WriteError::Other(e)) => Err(e),
        }
    }

    async fn release(&self, lease: Lease) -> Result<(), BusError> {
        let w = Write { expected: Some(lease.revision), ttl: None, delete: true };
        match self.bucket.write(&keys::encode(&lease.name), Bytes::new(), w).await {
            Ok(_) | Err(WriteError::WrongRevision) => Ok(()),
            Err(WriteError::Other(e)) => Err(e),
        }
    }

    async fn watch(&self, name: &str) -> Result<LeaseWatch, BusError> {
        let mut entries = self
            .bucket
            .store
            .watch(keys::encode(name))
            .await
            .map_err(|e| closed("kv watch", e))?;
        let (tx, rx) = Watch::channel();
        tokio::spawn(async move {
            // A renewal is a write too; only a change of holder is an acquisition.
            let mut holder: Option<String> = None;
            loop {
                let entry = tokio::select! {
                    entry = entries.next() => entry,
                    () = closed_watcher(&tx) => return,
                };
                let entry = match entry {
                    Some(Ok(entry)) => entry,
                    Some(Err(e)) => {
                        tracing::warn!(error = %e, "nats: lease watch stopped");
                        return;
                    }
                    None => return,
                };
                let event = match entry.operation {
                    Operation::Put => {
                        let Some(record) = parse(&entry.value) else { continue };
                        if holder.as_deref() == Some(record.holder.as_str()) {
                            continue;
                        }
                        holder = Some(record.holder.clone());
                        LeaseEvent::Acquired {
                            holder: record.holder,
                            token: record.token.unwrap_or(FencingToken(entry.revision)),
                        }
                    }
                    Operation::Delete => {
                        holder = None;
                        LeaseEvent::Released
                    }
                    Operation::Purge => {
                        holder = None;
                        LeaseEvent::Expired
                    }
                };
                if !tx.send(event) {
                    return;
                }
            }
        });
        Ok(rx)
    }
}
