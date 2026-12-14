//! Draining: a planned move lets the running turn finish on the old worker; a deleted agent and
//! a lost lease do not wait. That a running turn is waited for, and cut at the deadline, is
//! checked against a real model turn in vizier-core's dummyplug tests; here the worker's side.

#[path = "common/cluster.rs"]
mod cluster;

use std::time::Duration;

use cluster::{eventually, place, store_agent};
use vizier_fleet::Worker;
use vizier_fleet::drain;
use vizier_fleet::nodes::NodeRecord;
use vizier_fleet::placement::placement_key;
use vizier_fleet::testing::Harness;
use vizier_schema::StateEvent;

async fn holds(worker: &Worker, agent: &str) -> Option<()> {
    worker.held().await.iter().any(|held| held == agent).then_some(())
}

async fn worker(harness: &Harness, node: &str, deadline: Duration) -> Worker {
    let options = vizier_fleet::NodeOptions { drain_deadline: Some(deadline), ..harness.node_options() };
    Worker::start_with(harness.bus.clone(), harness.node_config(node).expect("config"), node, options)
        .await
        .expect("worker")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_idle_agent_moved_away_drains_at_once_and_the_new_owner_takes_it() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;
    let w1 = worker(&harness, "w1", Duration::from_secs(30)).await;
    let w2 = worker(&harness, "w2", Duration::from_secs(30)).await;
    eventually("w1 to hold alpha", || holds(&w1, "alpha")).await;

    let started = std::time::Instant::now();
    place(&harness, "alpha", "w2", 2).await;
    eventually("w2 to hold alpha", || holds(&w2, "alpha")).await;
    assert!(started.elapsed() < Duration::from_secs(10), "nothing ran, so nothing was waited for");
    assert!(w1.held().await.is_empty(), "never two owners at once");
    eventually("the drain record to go", || async {
        drain::read(harness.bus.state.as_ref(), "alpha").await.ok().flatten().is_none().then_some(())
    })
    .await;
    w1.shutdown().await.expect("shutdown");
    w2.shutdown().await.expect("shutdown");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_agent_is_released_at_once() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;
    let w1 = worker(&harness, "w1", Duration::from_secs(30)).await;
    eventually("w1 to hold alpha", || holds(&w1, "alpha")).await;

    harness.bus.state.delete(&placement_key("alpha")).await.expect("record removed");
    eventually("w1 to let alpha go", || async { w1.held().await.is_empty().then_some(()) }).await;
    assert_eq!(drain::read(harness.bus.state.as_ref(), "alpha").await.unwrap(), None, "no drain for a deleted agent");
    w1.shutdown().await.expect("shutdown");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_draining_off_a_move_hands_over_as_before() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;
    let w1 = worker(&harness, "w1", Duration::ZERO).await;
    let w2 = worker(&harness, "w2", Duration::ZERO).await;
    eventually("w1 to hold alpha", || holds(&w1, "alpha")).await;
    place(&harness, "alpha", "w2", 2).await;
    eventually("w2 to hold alpha", || holds(&w2, "alpha")).await;
    assert!(w1.held().await.is_empty());
    w1.shutdown().await.expect("shutdown");
    w2.shutdown().await.expect("shutdown");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_shutting_down_says_it_is_draining_and_lets_its_agents_go() {
    let harness = Harness::new().await.expect("harness");
    for agent in ["alpha", "beta", "gamma"] {
        store_agent(&harness, agent).await;
        place(&harness, agent, "w1", 1).await;
    }
    let w1 = worker(&harness, "w1", Duration::from_secs(30)).await;
    for agent in ["alpha", "beta", "gamma"] {
        eventually("w1 to hold its agents", || holds(&w1, agent)).await;
    }
    let mut nodes = harness.bus.state.watch("node.").await.expect("watch");

    let started = std::time::Instant::now();
    w1.shutdown().await.expect("shutdown");
    assert!(started.elapsed() < Duration::from_secs(10), "idle agents drain at once, in parallel");

    let mut said_draining = false;
    while let Some(event) = nodes.try_recv() {
        if let StateEvent::Put { value, .. } = event
            && serde_json::from_slice::<NodeRecord>(&value.value).is_ok_and(|record| record.draining)
        {
            said_draining = true;
        }
    }
    assert!(said_draining, "placement heard the node was draining before it left");
    assert_eq!(harness.bus.state.get("node.w1").await.unwrap(), None, "and then that it left");
}
