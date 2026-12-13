//! Lease-backed answers to the runtime's "may I run?".

use std::sync::Arc;
use std::time::Duration;

use vizier_core::runtime::Gate;
use vizier_schema::{FencingToken, Leases};

use crate::lease::LeaseKeeper;

/// The lease the control leader holds.
pub const LEADER_LEASE: &str = "lease.leader";

/// Open only while this node holds `lease.leader`, so the scheduler and the other leader-only
/// work run on one control node at a time.
#[derive(Debug, Clone)]
pub struct LeaderGate {
    keeper: Arc<LeaseKeeper>,
}

impl LeaderGate {
    /// Start competing for leadership with `ttl`. Must be called inside a tokio runtime.
    pub fn start(leases: Arc<dyn Leases>, ttl: Duration) -> Self {
        Self::new(Arc::new(LeaseKeeper::start(leases, LEADER_LEASE, ttl)))
    }

    /// A gate over a keeper the caller already runs on [`LEADER_LEASE`].
    pub fn new(keeper: Arc<LeaseKeeper>) -> Self {
        Self { keeper }
    }

    /// The keeper, for the token to fence leader writes with and to watch for leadership changes.
    pub fn keeper(&self) -> &Arc<LeaseKeeper> {
        &self.keeper
    }

    pub fn token(&self) -> Option<FencingToken> {
        self.keeper.held()
    }
}

impl Gate for LeaderGate {
    fn may_run(&self) -> bool {
        self.keeper.held().is_some()
    }
}
