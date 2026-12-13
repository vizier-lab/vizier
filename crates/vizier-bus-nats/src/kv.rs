//! KV writes with headers `async-nats` does not combine for us: an expected revision together
//! with a per-key TTL on every path, a create that also takes over a deleted or expired key, and
//! a delete with an expected revision.

use std::time::Duration;

use async_nats::HeaderMap;
use async_nats::header::{NATS_EXPECTED_LAST_SUBJECT_SEQUENCE, NATS_MESSAGE_TTL};
use async_nats::jetstream::context::PublishErrorKind;
use async_nats::jetstream::kv::{Entry, Operation, Store};
use async_nats::jetstream::{self};
use bytes::Bytes;
use vizier_schema::BusError;

/// A bucket handle plus the JetStream context to publish into it.
#[derive(Clone)]
pub(crate) struct Bucket {
    pub(crate) store: Store,
    pub(crate) js: jetstream::Context,
}

/// Why a write was not stored.
#[derive(Debug)]
pub(crate) enum WriteError {
    /// The key's last revision was not the expected one.
    WrongRevision,
    Other(BusError),
}

impl From<WriteError> for BusError {
    fn from(e: WriteError) -> Self {
        match e {
            WriteError::WrongRevision => BusError::Conflict,
            WriteError::Other(e) => e,
        }
    }
}

/// What a write asks of the server besides the value.
#[derive(Default, Clone, Copy)]
pub(crate) struct Write {
    /// `Some(0)`: the key must have no messages at all.
    pub(crate) expected: Option<u64>,
    pub(crate) ttl: Option<Duration>,
    pub(crate) delete: bool,
}

/// The server counts TTLs in whole seconds with a floor of one; rounding up never expires a key
/// early.
fn ttl_header(ttl: Duration) -> String {
    let secs = ttl.as_secs() + u64::from(ttl.subsec_nanos() > 0);
    secs.max(1).to_string()
}

/// A transport failure: the contract has no backend-specific error, and a caller treats a bus it
/// cannot reach as closed.
pub(crate) fn closed(what: &str, err: impl std::fmt::Display) -> BusError {
    tracing::debug!(error = %err, "nats: {what} failed");
    BusError::Closed
}

impl Bucket {
    fn subject(&self, key: &str) -> String {
        format!("{}{key}", self.store.put_prefix.as_ref().unwrap_or(&self.store.prefix))
    }

    pub(crate) async fn write(&self, key: &str, value: Bytes, w: Write) -> Result<u64, WriteError> {
        let mut headers = HeaderMap::new();
        if let Some(expected) = w.expected {
            headers.insert(NATS_EXPECTED_LAST_SUBJECT_SEQUENCE, expected.to_string().as_str());
        }
        if let Some(ttl) = w.ttl {
            headers.insert(NATS_MESSAGE_TTL, ttl_header(ttl).as_str());
        }
        if w.delete {
            headers.insert("KV-Operation", "DEL");
        }
        let ack = self
            .js
            .publish_with_headers(self.subject(key), headers, value)
            .await
            .map_err(|e| WriteError::Other(closed("kv publish", e)))?
            .await;
        match ack {
            Ok(ack) => Ok(ack.sequence),
            Err(e) if e.kind() == PublishErrorKind::WrongLastSequence => Err(WriteError::WrongRevision),
            Err(e) => Err(WriteError::Other(closed("kv publish ack", e))),
        }
    }

    /// The key's last message, whatever its operation.
    pub(crate) async fn last(&self, key: &str) -> Result<Option<Entry>, BusError> {
        self.store.entry(key).await.map_err(|e| closed("kv get", e))
    }

    /// The key's live value: `None` when it never existed, was deleted or expired.
    pub(crate) async fn live(&self, key: &str) -> Result<Option<Entry>, BusError> {
        Ok(self.last(key).await?.filter(|e| e.operation == Operation::Put))
    }

    /// Write `value` only if the key has no live value. A delete or expiry marker still counts
    /// as a message on the server, so a create over one names the marker's revision.
    pub(crate) async fn create(
        &self,
        key: &str,
        value: Bytes,
        ttl: Option<Duration>,
    ) -> Result<u64, WriteError> {
        let mut expected = 0;
        // A marker can itself expire between the read and the write; a few rounds settle it.
        for _ in 0..4 {
            match self.write(key, value.clone(), Write { expected: Some(expected), ttl, delete: false }).await {
                Err(WriteError::WrongRevision) => {}
                other => return other,
            }
            match self.last(key).await.map_err(WriteError::Other)? {
                Some(entry) if entry.operation == Operation::Put => return Err(WriteError::WrongRevision),
                Some(marker) => expected = marker.revision,
                None => expected = 0,
            }
        }
        Err(WriteError::WrongRevision)
    }
}
