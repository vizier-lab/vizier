//! The shared conformance suite against a live NATS server at `NATS_URL`.
//!
//! The server needs JetStream and `max_payload` of at least 2 MiB, set in its config file
//! (`max_payload: 2MB`; it has no command-line flag). TTL checks wait on the real clock (a
//! paused tokio clock cannot pause the server's), so the run takes a few minutes.

use std::time::Duration;

use vizier_bus_nats::{LEASES_BUCKET, NatsConfig, NatsCredentials, STATE_BUCKET, connect};
use vizier_schema::Bus;
use vizier_schema::conformance::{self, Outcome};

/// A bus over freshly emptied buckets, as every in-process check starts from a new bus.
async fn fresh_bus(url: &str) -> Bus {
    let client = async_nats::connect(url).await.expect("NATS_URL is reachable");
    let js = async_nats::jetstream::new(client);
    for bucket in [LEASES_BUCKET, STATE_BUCKET] {
        let _ = js.delete_key_value(bucket).await;
    }
    let config = NatsConfig {
        urls: vec![url.to_string()],
        tls: None,
        replicas: 1,
        client_name: "vizier/conformance".to_string(),
    };
    connect(config, NatsCredentials::None).await.expect("connect to NATS_URL")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nats_backend_passes_the_conformance_suite() {
    let Ok(url) = std::env::var("NATS_URL") else {
        eprintln!("skipped: NATS_URL is not set (point it at a NATS 2.11+ server with JetStream)");
        return;
    };

    // `conformance::run` asks for each bus synchronously.
    let make = || {
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(fresh_bus(&url)))
    };
    let report = tokio::time::timeout(Duration::from_secs(900), conformance::run(make))
        .await
        .expect("the suite finished within fifteen minutes");

    eprintln!("{report}");
    let skipped: Vec<_> =
        report.results.iter().filter(|r| matches!(r.outcome, Outcome::Skipped(_))).map(|r| r.name).collect();
    assert!(skipped.is_empty(), "the NATS bus advertises every capability, yet skipped {skipped:?}");
    assert!(report.is_ok(), "{report}");
    eprintln!("{} of {} checks passed", report.passed(), report.results.len());
}
