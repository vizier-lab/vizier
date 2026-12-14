//! Workers on the vizier bus: served by one node, joined over real TCP by the others, with the
//! shared secret. Placement, leases and the hand-over work exactly as on any other bus.

#[path = "common/cluster.rs"]
mod cluster;

use cluster::{eventually, place, store_agent};
use vizier_bus_vizier::BusToken;
use vizier_bus_vizier::client::{self, ClientOptions};
use vizier_bus_vizier::server::{BusServer, ListenOptions, Listening};
use vizier_fleet::Worker;
use vizier_fleet::testing::Harness;
use vizier_schema::Bus;

const SECRET: &str = "fleet-test-secret-5d1c";

async fn holds(worker: &Worker, agent: &str) -> Option<()> {
    worker.held().await.iter().any(|held| held == agent).then_some(())
}

/// A served bus, as the master runs it: the harness (the master's side) uses it in-process.
async fn serve() -> (BusServer, Listening) {
    let server = BusServer::new(BusToken::new(SECRET).expect("token"));
    let listening = server
        .listen(ListenOptions { listen: "127.0.0.1:0".into(), tls: None, allow_insecure_network: false })
        .await
        .expect("listening");
    (server, listening)
}

/// A node joining the served bus over TCP.
async fn join(listening: &Listening, name: &str) -> Bus {
    let options = ClientOptions {
        url: format!("vizier://127.0.0.1:{}", listening.addr.port()),
        tls: None,
        client_name: name.into(),
    };
    client::connect(options, BusToken::new(SECRET).expect("token")).await.expect("joined")
}

async fn worker(harness: &Harness, bus: Bus, node: &str) -> Worker {
    Worker::start_with(bus, harness.node_config(node).expect("config"), node, harness.node_options())
        .await
        .expect("worker")
}

#[tokio::test(flavor = "multi_thread")]
async fn workers_joining_the_vizier_bus_take_agents_and_hand_them_over() {
    let (server, listening) = serve().await;
    let harness = Harness::with_bus(server.bus()).await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;

    let w1 = worker(&harness, join(&listening, "w1").await, "w1").await;
    eventually("w1 to hold alpha over TCP", || holds(&w1, "alpha")).await;

    // A second worker joins at any time; a planned move hands the agent over.
    let w2 = worker(&harness, join(&listening, "w2").await, "w2").await;
    place(&harness, "alpha", "w2", 2).await;
    eventually("w2 to hold alpha", || holds(&w2, "alpha")).await;
    assert!(w1.held().await.is_empty(), "never two owners at once");

    // A worker that leaves gracefully lets its agent go to the one that is placed next.
    w2.shutdown().await.expect("shutdown");
    place(&harness, "alpha", "w1", 3).await;
    eventually("w1 to hold alpha again", || holds(&w1, "alpha")).await;
    w1.shutdown().await.expect("shutdown");
    listening.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_with_the_wrong_secret_is_refused() {
    let (_server, listening) = serve().await;
    let options = ClientOptions {
        url: format!("vizier://127.0.0.1:{}", listening.addr.port()),
        tls: None,
        client_name: "intruder".into(),
    };
    let refused = client::connect(options, BusToken::new("not-the-secret").expect("token")).await;
    assert!(matches!(refused, Err(client::ConnectError::Refused(_))), "{:?}", refused.err());
    listening.stop();
}
