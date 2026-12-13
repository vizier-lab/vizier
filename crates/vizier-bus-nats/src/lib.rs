//! The NATS backend of the Fleet bus contract (`vizier-schema`).
//!
//! Messaging maps onto NATS core subjects; leases and shared state onto two JetStream KV
//! buckets (`vizier_leases`, `vizier_state`). Callers only ever see a [`vizier_schema::Bus`].
//! Nothing is implemented yet: the modules below are filled in one at a time, each passing the
//! shared conformance suite.

/// Connecting: server checks, credentials, and creating or binding the KV buckets.
pub mod connect {}

/// `Messaging` over NATS core: publish, request with a reply inbox, subscribe.
pub mod messaging {}

/// `Leases` over the `vizier_leases` KV bucket with per-key TTLs.
pub mod leases {}

/// `SharedState` over the `vizier_state` KV bucket.
pub mod state {}
