//! Lease-backed answers to the runtime's "may I run?".

use std::sync::Arc;
use std::time::Duration;

use vizier_core::runtime::{Gate, GateKey};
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

/// The lease a channels node holds to read one integration's bot.
pub fn reader_lease(integration_id: &str) -> String {
    format!("lease.reader.{integration_id}")
}

/// One lease per bot (`lease.reader.{id}`), so a token is read by one channels node at a time.
///
/// The node competes for an integration's lease the first time its readers ask about it; the
/// readers ask only about integrations they would run, so a kind this build lacks is never
/// competed for. Every lease won or lost ticks [`Gate::changes`], and the readers reconcile.
pub struct ReaderGate {
    leases: Arc<dyn Leases>,
    ttl: Duration,
    keepers: std::sync::Mutex<std::collections::HashMap<String, Arc<LeaseKeeper>>>,
    changes: tokio::sync::watch::Sender<u64>,
}

impl ReaderGate {
    pub fn new(leases: Arc<dyn Leases>, ttl: Duration) -> Self {
        Self {
            leases,
            ttl,
            keepers: std::sync::Mutex::new(std::collections::HashMap::new()),
            changes: tokio::sync::watch::channel(0).0,
        }
    }

    /// The integrations whose reader lease this node holds now, sorted.
    pub fn held(&self) -> Vec<String> {
        let keepers = self.keepers.lock().unwrap_or_else(|p| p.into_inner());
        let mut held: Vec<String> = keepers.iter().filter(|(_, k)| k.is_held()).map(|(id, _)| id.clone()).collect();
        held.sort();
        held
    }

    /// Let every reader lease go, so another channels node takes the bots at once.
    pub async fn release_all(&self) {
        let keepers: Vec<Arc<LeaseKeeper>> = {
            let keepers = self.keepers.lock().unwrap_or_else(|p| p.into_inner());
            keepers.values().cloned().collect()
        };
        for keeper in keepers {
            keeper.halt().await;
        }
    }

    fn keeper(&self, integration_id: &str) -> Arc<LeaseKeeper> {
        let mut keepers = self.keepers.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(keeper) = keepers.get(integration_id) {
            return keeper.clone();
        }
        let keeper = Arc::new(LeaseKeeper::start(self.leases.clone(), reader_lease(integration_id), self.ttl));
        let mut state = keeper.watch();
        let changes = self.changes.clone();
        tokio::spawn(async move {
            while state.changed().await.is_ok() {
                changes.send_modify(|n| *n = n.wrapping_add(1));
            }
        });
        keepers.insert(integration_id.to_string(), keeper.clone());
        keeper
    }
}

impl Gate for ReaderGate {
    fn may_run(&self) -> bool {
        true
    }

    fn may_run_for(&self, key: &GateKey) -> bool {
        match key {
            GateKey::Reader(id) => self.keeper(id).is_held(),
            _ => false,
        }
    }

    fn changes(&self) -> Option<tokio::sync::watch::Receiver<u64>> {
        Some(self.changes.subscribe())
    }
}
