//! The NATS backend of the Fleet bus contract (`vizier-schema`).
//!
//! Messaging maps onto NATS core subjects; leases and shared state onto two JetStream KV
//! buckets (`vizier_leases`, `vizier_state`). Callers only ever see a [`vizier_schema::Bus`],
//! built by [`connect()`].

pub mod connect;
mod keys;
mod kv;
pub mod leases;
pub mod messaging;
pub mod state;

pub use connect::{
    ConnectError, LEASES_BUCKET, MIN_MAX_PAYLOAD, MIN_SERVER_VERSION, NatsConfig, NatsCredentials,
    NatsTls, STATE_BUCKET, connect, redact_url,
};
