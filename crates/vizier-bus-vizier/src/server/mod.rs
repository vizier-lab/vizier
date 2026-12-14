//! The `bus` role: one in-process bus, served to the nodes that connect.

mod conn;
mod listen;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use vizier_schema::{Bus, InProcess};

use crate::token::BusToken;

pub use listen::{ListenOptions, Listening, ServerError};

/// A bus to serve, and the secret a node must present to use it.
#[derive(Clone)]
pub struct BusServer {
    inner: Arc<Shared>,
}

struct Shared {
    bus: InProcess,
    token: BusToken,
    /// Random per start, so a node that reconnects can tell the bus restarted.
    instance: u128,
}

/// Microseconds since the Unix epoch: the lease token floor. The bus keeps nothing across a
/// restart, and storage refuses a lease token it has seen beaten, so tokens follow the clock.
fn clock_floor() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

impl BusServer {
    pub fn new(token: BusToken) -> Self {
        Self {
            inner: Arc::new(Shared {
                bus: InProcess::with_token_floor(clock_floor),
                token,
                instance: uuid::Uuid::new_v4().as_u128(),
            }),
        }
    }

    /// The served bus as this process uses it: directly, never over the network.
    pub fn bus(&self) -> Bus {
        self.inner.bus.bus()
    }

    pub fn instance(&self) -> u128 {
        self.inner.instance
    }

    /// Serve one connection until it closes. `peer` names it in logs.
    pub fn serve(&self, io: crate::frame::BoxIo, peer: String) -> tokio::task::JoinHandle<()> {
        let inner = self.inner.clone();
        tokio::spawn(async move { conn::run(inner, io, peer).await })
    }
}
