//! `LeaseKeeper` on the in-process bus with a paused clock: lease TTLs cost nothing.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::time::Instant;
use vizier_fleet::{LeaderGate, LeaseKeeper, LeaseState};
use vizier_schema::{BusError, FencingToken, InProcess, Lease, LeaseWatch, Leases};
use vizier_core::runtime::Gate;

const TTL: Duration = Duration::from_secs(15);
const NAME: &str = "lease.leader";

#[derive(Clone, Copy)]
enum Mode {
    Normal,
    /// Renews never answer, as on a partitioned node.
    Hang,
    /// Renews fail with this error.
    Fail(fn() -> BusError),
}

/// The in-process leases, with renews that can be told to hang or fail.
struct Faulty {
    inner: InProcess,
    mode: Mutex<Mode>,
}

impl Faulty {
    fn new(inner: InProcess) -> Arc<Self> {
        Arc::new(Self { inner, mode: Mutex::new(Mode::Normal) })
    }

    fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }
}

#[async_trait]
impl Leases for Faulty {
    async fn acquire(&self, name: &str, ttl: Duration) -> Result<Lease, BusError> {
        self.inner.acquire(name, ttl).await
    }

    async fn renew(&self, lease: &Lease) -> Result<Lease, BusError> {
        let mode = *self.mode.lock().unwrap();
        match mode {
            Mode::Normal => self.inner.renew(lease).await,
            Mode::Hang => std::future::pending().await,
            Mode::Fail(error) => Err(error()),
        }
    }

    async fn release(&self, lease: Lease) -> Result<(), BusError> {
        self.inner.release(lease).await
    }

    async fn watch(&self, name: &str) -> Result<LeaseWatch, BusError> {
        self.inner.watch(name).await
    }
}

async fn held(keeper: &LeaseKeeper) -> FencingToken {
    let mut rx = keeper.watch();
    let state = tokio::time::timeout(TTL * 4, rx.wait_for(|s| matches!(s, LeaseState::Held(_))))
        .await
        .expect("the keeper acquires")
        .expect("the keeper runs");
    state.token().expect("held")
}

async fn lost(keeper: &LeaseKeeper, within: Duration) {
    let mut rx = keeper.watch();
    tokio::time::timeout(within, rx.wait_for(|s| *s == LeaseState::Lost))
        .await
        .expect("the keeper reports the loss in time")
        .expect("the keeper runs");
    assert_eq!(keeper.held(), None);
}

#[tokio::test(start_paused = true)]
async fn a_free_lease_is_acquired() {
    let bus = InProcess::new();
    let keeper = LeaseKeeper::start(Arc::new(bus), NAME, TTL);
    let token = held(&keeper).await;
    assert_eq!(keeper.held(), Some(token));
    assert!(keeper.is_held());
}

#[tokio::test(start_paused = true)]
async fn a_held_lease_is_renewed_past_its_ttl() {
    let bus = InProcess::new();
    let keeper = LeaseKeeper::start(Arc::new(bus.clone()), NAME, TTL);
    let token = held(&keeper).await;

    tokio::time::sleep(TTL * 5).await;
    assert_eq!(keeper.held(), Some(token), "renewed, so still held with the same token");
    assert_eq!(bus.acquire(NAME, TTL).await.unwrap_err(), BusError::LeaseHeld);
}

#[tokio::test(start_paused = true)]
async fn a_refused_renew_loses_the_lease_at_once() {
    let faulty = Faulty::new(InProcess::new());
    let keeper = LeaseKeeper::start(faulty.clone(), NAME, TTL);
    held(&keeper).await;

    faulty.set(Mode::Fail(|| BusError::LeaseLost));
    // The next renew is due within ttl/3; the loss is reported on that answer.
    lost(&keeper, TTL / 3 + Duration::from_millis(10)).await;
}

#[tokio::test(start_paused = true)]
async fn stalled_renews_lose_the_lease_before_the_backend_frees_it() {
    let bus = InProcess::new();
    let faulty = Faulty::new(bus.clone());
    let keeper = LeaseKeeper::start(faulty.clone(), NAME, TTL);
    held(&keeper).await;
    let last_good = Instant::now();

    faulty.set(Mode::Hang);
    lost(&keeper, TTL).await;
    let lost_after = last_good.elapsed();
    assert!(lost_after <= TTL - TTL / 4, "lost after {lost_after:?}");

    // The backend still holds the old grant: no one else could have taken over yet.
    assert_eq!(bus.acquire(NAME, TTL).await.unwrap_err(), BusError::LeaseHeld);
}

#[tokio::test(start_paused = true)]
async fn failing_renews_lose_the_lease_by_the_safety_window() {
    let faulty = Faulty::new(InProcess::new());
    let keeper = LeaseKeeper::start(faulty.clone(), NAME, TTL);
    held(&keeper).await;
    let last_good = Instant::now();

    faulty.set(Mode::Fail(|| BusError::Closed));
    lost(&keeper, TTL).await;
    assert!(last_good.elapsed() <= TTL - TTL / 4);
}

#[tokio::test(start_paused = true)]
async fn a_second_keeper_acquires_only_after_the_first_lease_expires() {
    let bus = InProcess::new();
    let faulty = Faulty::new(bus.clone());
    let first = LeaseKeeper::start(faulty.clone(), NAME, TTL);
    let first_token = held(&first).await;
    let second = LeaseKeeper::start(Arc::new(bus.clone()), NAME, TTL);

    tokio::time::sleep(TTL * 2).await;
    assert_eq!(second.held(), None, "the first keeper is renewing");

    faulty.set(Mode::Hang);
    let stalled_at = Instant::now();
    // Never both held at once, step by step until the second one takes over.
    let second_token = loop {
        assert!(first.held().is_none() || second.held().is_none(), "two holders at once");
        if let Some(token) = second.held() {
            break token;
        }
        assert!(stalled_at.elapsed() < TTL * 3, "the second keeper never acquired");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(stalled_at.elapsed() >= TTL - TTL / 3, "taken over before the old grant could expire");
    assert!(second_token > first_token);
}

#[tokio::test(start_paused = true)]
async fn tokens_strictly_increase_across_holders() {
    let bus = InProcess::new();
    let mut last = FencingToken(0);
    for _ in 0..3 {
        let keeper = LeaseKeeper::start(Arc::new(bus.clone()), NAME, TTL);
        let token = held(&keeper).await;
        assert!(token > last, "{token:?} after {last:?}");
        last = token;
        keeper.stop().await;
    }
}

#[tokio::test(start_paused = true)]
async fn dropping_a_keeper_releases_its_lease() {
    let bus = InProcess::new();
    let first = LeaseKeeper::start(Arc::new(bus.clone()), NAME, TTL);
    held(&first).await;
    let second = LeaseKeeper::start(Arc::new(bus.clone()), NAME, TTL);

    let dropped_at = Instant::now();
    drop(first);
    held(&second).await;
    assert!(dropped_at.elapsed() < TTL / 2, "released, not left to expire");
}

#[tokio::test(start_paused = true)]
async fn the_leader_gate_opens_only_while_the_lease_is_held() {
    let faulty = Faulty::new(InProcess::new());
    let gate = LeaderGate::start(faulty.clone(), TTL);
    assert!(!gate.may_run(), "closed until the lease is won");

    held(gate.keeper()).await;
    assert!(gate.may_run());
    assert!(gate.token().is_some());

    faulty.set(Mode::Hang);
    lost(gate.keeper(), TTL).await;
    assert!(!gate.may_run());
}
