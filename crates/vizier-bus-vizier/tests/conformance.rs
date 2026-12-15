//! The shared conformance suite, each check against a fresh bus server reached through a client
//! over an in-memory pipe, on a paused clock: deterministic and quick.

mod common;

use std::sync::Mutex;

use vizier_schema::conformance::{self, Outcome};

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_vizier_bus_passes_the_conformance_suite() {
    // `run` asks for each bus synchronously, so they are connected up front.
    let mut buses = Vec::new();
    for _ in 0..32 {
        buses.push(common::pair().await);
    }
    let buses = Mutex::new(buses);
    let report = conformance::run(|| buses.lock().unwrap().pop().expect("enough buses").1).await;

    eprintln!("{report}");
    let skipped: Vec<_> =
        report.results.iter().filter(|r| matches!(r.outcome, Outcome::Skipped(_))).map(|r| r.name).collect();
    assert!(skipped.is_empty(), "the vizier bus advertises every capability, yet skipped {skipped:?}");
    assert!(report.is_ok(), "{report}");
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_served_bus_itself_passes_too() {
    let servers =
        Mutex::new((0..32).map(|_| vizier_bus_vizier::server::BusServer::new(common::token())).collect::<Vec<_>>());
    let report = conformance::run(|| servers.lock().unwrap().pop().expect("enough servers").bus()).await;
    assert!(report.is_ok(), "{report}");
}
