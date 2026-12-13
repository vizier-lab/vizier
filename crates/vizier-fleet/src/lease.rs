//! Holding one lease for as long as this node can prove it holds it.
//!
//! A [`LeaseKeeper`] competes for a lease name, renews it every `ttl / 3`, and reports it lost at
//! the first of: a renew answered `LeaseLost`, or `ttl − ttl/4` passing since the start of the
//! last renew that succeeded. The second case is what keeps a partitioned node honest: it stops
//! the leased work before the backend can let another node take the lease, because the backend
//! only frees it a full `ttl` after the last renew it saw.
//!
//! [`LeaseKeeper::held`] is a synchronous read for tick loops and gates, and it checks the safety
//! deadline itself, so a starved background task never leaves it saying "held" past the window.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use vizier_schema::{BusError, FencingToken, Lease, Leases};

/// What a [`LeaseKeeper`] knows about its lease. Anything but `Held` means "do not do the work".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseState {
    /// Never held yet; trying to acquire.
    Competing,
    /// Held, with the token every write it protects is fenced with.
    Held(FencingToken),
    /// Was held and is not any more; trying to acquire again.
    Lost,
}

impl LeaseState {
    pub fn token(&self) -> Option<FencingToken> {
        match self {
            Self::Held(token) => Some(*token),
            _ => None,
        }
    }
}

/// The part of a keeper the background task writes and readers read without a lock.
struct Shared {
    /// The held token, `0` when not held: tokens start at 1 on every backend.
    token: AtomicU64,
    /// Nanoseconds after `base` until which the lease is known to be held.
    safe_until: AtomicU64,
    base: Instant,
}

impl Shared {
    fn held(&self) -> Option<FencingToken> {
        let token = self.token.load(Ordering::Acquire);
        if token == 0 {
            return None;
        }
        let safe_until = self.base + Duration::from_nanos(self.safe_until.load(Ordering::Acquire));
        (Instant::now() < safe_until).then_some(FencingToken(token))
    }

    fn set_safe_until(&self, at: Instant) {
        let nanos = at.saturating_duration_since(self.base).as_nanos();
        self.safe_until.store(u64::try_from(nanos).unwrap_or(u64::MAX), Ordering::Release);
    }
}

/// Competes for, holds and renews one lease in the background.
///
/// Dropping the keeper stops it and releases the lease; [`LeaseKeeper::stop`] does the same and
/// waits until the release is done.
pub struct LeaseKeeper {
    name: String,
    ttl: Duration,
    shared: Arc<Shared>,
    state: watch::Receiver<LeaseState>,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for LeaseKeeper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LeaseKeeper")
            .field("name", &self.name)
            .field("ttl", &self.ttl)
            .field("held", &self.held())
            .finish_non_exhaustive()
    }
}

impl LeaseKeeper {
    /// Start competing for `name` with `ttl`. Must be called inside a tokio runtime.
    pub fn start(leases: Arc<dyn Leases>, name: impl Into<String>, ttl: Duration) -> Self {
        let name = name.into();
        let shared = Arc::new(Shared {
            token: AtomicU64::new(0),
            safe_until: AtomicU64::new(0),
            base: Instant::now(),
        });
        let (state_tx, state) = watch::channel(LeaseState::Competing);
        let (stop, stop_rx) = watch::channel(false);
        let run = Run { leases, name: name.clone(), ttl, shared: shared.clone(), state: state_tx };
        let span = tracing::info_span!("vizier.lease", vizier.lease = %name);
        let task = tokio::spawn(tracing::Instrument::instrument(run.run(stop_rx), span));
        Self { name, ttl, shared, state, stop, task: Some(task) }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// The token, while the lease is held and the safety window has not run out.
    pub fn held(&self) -> Option<FencingToken> {
        self.shared.held()
    }

    pub fn is_held(&self) -> bool {
        self.held().is_some()
    }

    /// The current state, and every change from now on.
    pub fn watch(&self) -> watch::Receiver<LeaseState> {
        self.state.clone()
    }

    /// [`Self::stop`] for a keeper that is shared, so cannot be consumed: something else may still
    /// hold it (a gate the engine keeps), and dropping this copy would not stop it. Returns once
    /// the lease is released.
    pub async fn halt(&self) {
        let _ = self.stop.send(true);
        let mut state = self.state.clone();
        // The task drops its sender when it ends, which also ends the wait.
        let _ = state.wait_for(|s| !matches!(s, LeaseState::Held(_))).await;
        while self.held().is_some() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Stop competing, release the lease if held, and wait for both.
    pub async fn stop(mut self) {
        let _ = self.stop.send(true);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for LeaseKeeper {
    fn drop(&mut self) {
        // The task sees this, releases the lease and ends on its own.
        let _ = self.stop.send(true);
    }
}

/// The background half of a keeper.
struct Run {
    leases: Arc<dyn Leases>,
    name: String,
    ttl: Duration,
    shared: Arc<Shared>,
    state: watch::Sender<LeaseState>,
}

impl Run {
    fn renew_every(&self) -> Duration {
        self.ttl / 3
    }

    /// How long after the start of a good renew the lease still counts as held.
    fn safe_for(&self) -> Duration {
        self.ttl - self.ttl / 4
    }

    /// A pause between failed attempts that still leaves room for several before the window ends.
    fn retry_after(&self) -> Duration {
        (self.ttl / 12).max(Duration::from_millis(1))
    }

    async fn run(self, mut stop: watch::Receiver<bool>) {
        let mut held: Option<Lease> = None;
        loop {
            if *stop.borrow() {
                break;
            }
            let next = match held.take() {
                None => self.compete().await,
                Some(lease) => self.keep(lease).await,
            };
            let wait = match next {
                Step::Hold(lease, wait) => {
                    held = Some(lease);
                    wait
                }
                Step::Idle(wait) => wait,
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = stop.changed() => {}
            }
        }
        if let Some(lease) = held {
            self.lose(LeaseState::Lost);
            if let Err(error) = self.leases.release(lease).await {
                tracing::warn!(lease = %self.name, %error, "could not release the lease; it will expire");
            }
        }
    }

    async fn compete(&self) -> Step {
        let started = Instant::now();
        // An acquire that never answers must not stall the keeper; if it did go through, the
        // lease simply expires unrenewed.
        match tokio::time::timeout(self.safe_for(), self.leases.acquire(&self.name, self.ttl)).await {
            Ok(Ok(lease)) => {
                self.shared.set_safe_until(started + self.safe_for());
                self.shared.token.store(lease.token.0, Ordering::Release);
                tracing::info!(lease = %self.name, token = lease.token.0, "lease acquired");
                self.state.send_replace(LeaseState::Held(lease.token));
                let wait = (started + self.renew_every()).saturating_duration_since(Instant::now());
                Step::Hold(lease, wait)
            }
            Ok(Err(BusError::LeaseHeld)) => Step::Idle(self.renew_every()),
            Ok(Err(error)) => {
                tracing::warn!(lease = %self.name, %error, "could not compete for the lease");
                Step::Idle(self.renew_every())
            }
            Err(_) => Step::Idle(self.retry_after()),
        }
    }

    /// Renew once, racing the safety deadline.
    async fn keep(&self, lease: Lease) -> Step {
        let deadline = self.shared.base + Duration::from_nanos(self.shared.safe_until.load(Ordering::Acquire));
        let started = Instant::now();
        let outcome = tokio::select! {
            result = self.leases.renew(&lease) => Some(result),
            _ = tokio::time::sleep_until(deadline) => None,
        };
        match outcome {
            Some(Ok(renewed)) => {
                vizier_core::telemetry::metrics::lease_renewed(&self.name);
                // Measured from before the request: the backend may have stamped the renew any
                // time after that.
                self.shared.set_safe_until(started + self.safe_for());
                let wait = (started + self.renew_every()).saturating_duration_since(Instant::now());
                Step::Hold(renewed, wait)
            }
            Some(Err(BusError::LeaseLost)) => {
                tracing::warn!(lease = %self.name, "lease lost: the backend refused the renew");
                self.lose(LeaseState::Lost);
                Step::Idle(Duration::ZERO)
            }
            Some(Err(error)) if Instant::now() < deadline => {
                tracing::warn!(lease = %self.name, %error, "lease renew failed; retrying");
                Step::Hold(lease, self.retry_after().min(deadline.saturating_duration_since(Instant::now())))
            }
            Some(Err(_)) | None => {
                tracing::warn!(lease = %self.name, "lease lost: no successful renew within the safety window");
                self.lose(LeaseState::Lost);
                // Our grant may still be live on the backend; competing right away would only
                // be refused until it expires.
                Step::Idle(self.renew_every())
            }
        }
    }

    fn lose(&self, state: LeaseState) {
        if self.shared.token.load(Ordering::Acquire) != 0 {
            vizier_core::telemetry::metrics::lease_lost(&self.name);
        }
        self.shared.token.store(0, Ordering::Release);
        self.state.send_replace(state);
    }
}

enum Step {
    /// Holding `Lease`; act again after the wait.
    Hold(Lease, Duration),
    /// Not holding; compete again after the wait.
    Idle(Duration),
}
