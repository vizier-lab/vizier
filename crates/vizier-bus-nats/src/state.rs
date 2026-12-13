//! `SharedState` over the `vizier_state` KV bucket.
//!
//! Every write is one message on the key's subject and the bucket keeps one per key, so a write
//! without a TTL replaces one that had it: a plain `put` or `cas` clears an expiry, as the
//! contract asks, and a fresh `put_ttl` restarts it. Expiry leaves a marker the watch reports.

use std::time::Duration;

use async_nats::jetstream::kv::Operation;
use async_trait::async_trait;
use bytes::Bytes;
use futures::StreamExt;
use vizier_schema::{BusError, Revision, SharedState, StateEvent, StateWatch, Versioned, Watch};

use crate::keys;
use crate::kv::{Bucket, Write, closed};

/// The shared-state half of the NATS bus.
#[derive(Clone)]
pub struct NatsState {
    bucket: Bucket,
}

impl NatsState {
    pub(crate) fn new(bucket: Bucket) -> Self {
        Self { bucket }
    }
}

#[async_trait]
impl SharedState for NatsState {
    async fn get(&self, key: &str) -> Result<Option<Versioned>, BusError> {
        Ok(self
            .bucket
            .live(&keys::encode(key))
            .await?
            .map(|e| Versioned { revision: Revision(e.revision), value: e.value.to_vec() }))
    }

    async fn put(&self, key: &str, value: Vec<u8>) -> Result<Revision, BusError> {
        let revision = self.bucket.write(&keys::encode(key), Bytes::from(value), Write::default()).await?;
        Ok(Revision(revision))
    }

    async fn put_ttl(&self, key: &str, value: Vec<u8>, ttl: Duration) -> Result<Revision, BusError> {
        let w = Write { ttl: Some(ttl), ..Write::default() };
        let revision = self.bucket.write(&keys::encode(key), Bytes::from(value), w).await?;
        Ok(Revision(revision))
    }

    async fn cas(
        &self,
        key: &str,
        expected: Option<Revision>,
        value: Vec<u8>,
    ) -> Result<Revision, BusError> {
        let key = keys::encode(key);
        let value = Bytes::from(value);
        let revision = match expected {
            None => self.bucket.create(&key, value, None).await?,
            Some(Revision(r)) => {
                self.bucket.write(&key, value, Write { expected: Some(r), ..Write::default() }).await?
            }
        };
        Ok(Revision(revision))
    }

    async fn delete(&self, key: &str) -> Result<(), BusError> {
        let key = keys::encode(key);
        // Deleting a key that is not there writes nothing, as in-process, so watchers see no
        // `Delete` for a key they never saw put.
        if self.bucket.live(&key).await?.is_none() {
            return Ok(());
        }
        let w = Write { delete: true, ..Write::default() };
        self.bucket.write(&key, Bytes::new(), w).await?;
        Ok(())
    }

    async fn watch(&self, prefix: &str) -> Result<StateWatch, BusError> {
        let mut entries = self
            .bucket
            .store
            .watch(keys::watch_filter(prefix))
            .await
            .map_err(|e| closed("kv watch", e))?;
        let (tx, rx) = Watch::channel();
        let prefix = prefix.to_string();
        tokio::spawn(async move {
            loop {
                let entry = tokio::select! {
                    entry = entries.next() => entry,
                    () = closed_watcher(&tx) => return,
                };
                let Some(entry) = entry else { return };
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        interrupted("shared-state", &e).await;
                        continue;
                    }
                };
                let Some(key) = keys::decode(&entry.key) else { continue };
                if !key.starts_with(&prefix) {
                    continue;
                }
                let event = match entry.operation {
                    Operation::Put => StateEvent::Put {
                        key,
                        value: Versioned { revision: Revision(entry.revision), value: entry.value.to_vec() },
                    },
                    Operation::Delete | Operation::Purge => StateEvent::Delete { key },
                };
                if !tx.send(event) {
                    return;
                }
            }
        });
        Ok(rx)
    }
}

/// A watch error is not its end: after a missed heartbeat (the process or its connection
/// stalled) or a reconnect, the ordered consumer underneath recreates itself from the last
/// revision it delivered, so reading on misses nothing. The pause keeps a run of errors from
/// spinning.
pub(crate) async fn interrupted(what: &str, error: &impl std::fmt::Display) {
    tracing::warn!(%error, "nats: {what} watch interrupted; resuming");
    tokio::time::sleep(Duration::from_millis(250)).await;
}

/// Resolves once nobody holds the watch any more, so its task stops on a quiet key too.
pub(crate) async fn closed_watcher<T>(tx: &vizier_schema::WatchSender<T>) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        if tx.is_closed() {
            return;
        }
    }
}
