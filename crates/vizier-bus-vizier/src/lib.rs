//! Vizier's own Fleet bus.
//!
//! The `bus` role ([`server`]) holds an in-process bus and serves it over TCP, optionally inside
//! TLS. Other nodes reach it through [`client::connect`], which implements the three bus traits
//! by forwarding every call. Every rule of the contract (ordering, request/reply, lag, leases,
//! expiry, watches) is therefore the in-process bus's own; this crate adds only what the network
//! needs: frames, the shared secret, reconnecting and catching up after a reconnect.

pub mod frame;
mod tls;
pub mod token;

#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "server")]
pub mod server;

pub use token::{BusToken, TOKEN_ENV, TOKEN_FILE_ENV, TokenError};
