//! The control role alone, with workers that exist only as heartbeats: what it decides is read
//! back from the placement records it writes.

#[path = "common/cluster.rs"]
mod cluster;

use std::time::Duration;

use cluster::{eventually, node_of, placed, scripted_worker, store_agent};
use vizier_fleet::placement::NO_WORKER;
use vizier_fleet::testing::Harness;

#[tokio::test]
async fn a_new_agent_goes_to_the_least_loaded_worker() {
    let harness = Harness::new().await.expect("harness");
    let _busy = scripted_worker(&harness, "w-busy", 7);
    let _idle = scripted_worker(&harness, "w-idle", 0);
    let control = harness.start_control("c1").await.expect("control");
    eventually("control to lead", || async { control.is_leader().then_some(()) }).await;

    store_agent(&harness, "alpha").await;
    let first = eventually("alpha to be placed", || node_of(&harness, "alpha")).await;
    assert_eq!(first, "w-idle", "equal agent counts: the worker running fewer turns wins");

    // Now each worker would hold one agent if the next goes to the busy one.
    store_agent(&harness, "beta").await;
    let second = eventually("beta to be placed", || node_of(&harness, "beta")).await;
    assert_eq!(second, "w-busy", "fewer placed agents wins before running turns");

    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn with_no_worker_an_agent_is_marked_unplaceable() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    let control = harness.start_control("c1").await.expect("control");

    let record = eventually("alpha's record", || placed(&harness, "alpha")).await;
    assert_eq!(record.node, None);
    assert_eq!(record.unplaceable.as_deref(), Some(NO_WORKER));

    // A worker arriving takes it.
    let _w = scripted_worker(&harness, "w1", 0);
    let node = eventually("alpha to be placed", || node_of(&harness, "alpha")).await;
    assert_eq!(node, "w1");
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_leaving_worker_has_its_agents_reassigned() {
    let harness = Harness::new().await.expect("harness");
    let w1 = scripted_worker(&harness, "w1", 0);
    let _w2 = scripted_worker(&harness, "w2", 0);
    for agent in ["a", "b"] {
        store_agent(&harness, agent).await;
    }
    let control = harness.start_control("c1").await.expect("control");
    eventually("both agents placed", || async {
        (node_of(&harness, "a").await.is_some() && node_of(&harness, "b").await.is_some()).then_some(())
    })
    .await;
    let on_w1 = if node_of(&harness, "a").await.as_deref() == Some("w1") { "a" } else { "b" };
    let epoch = placed(&harness, on_w1).await.expect("placed").epoch;

    // A crash: the heartbeat stops being renewed and runs out.
    drop(w1);
    let record = eventually("the orphan to move", || async {
        placed(&harness, on_w1).await.filter(|record| record.is_on("w2"))
    })
    .await;
    assert!(record.epoch > epoch, "a move raises the epoch");
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_joining_worker_is_given_agents_until_balanced_but_load_alone_moves_nothing() {
    let harness = Harness::new().await.expect("harness");
    let w1 = scripted_worker(&harness, "w1", 0);
    let agents = ["a", "b", "c", "d"];
    for agent in agents {
        store_agent(&harness, agent).await;
    }
    let control = harness.start_control("c1").await.expect("control");
    eventually("every agent on w1", || async {
        for agent in agents {
            if node_of(&harness, agent).await.as_deref() != Some("w1") {
                return None;
            }
        }
        Some(())
    })
    .await;

    // A busier w1 is not a reason to move anything while no worker joined.
    w1.set_load(vizier_fleet::NodeLoad { running_turns: 50, held_agents: 4 });
    tokio::time::sleep(Duration::from_millis(800)).await;
    for agent in agents {
        assert_eq!(node_of(&harness, agent).await.as_deref(), Some("w1"), "{agent} moved on load alone");
    }

    let _w2 = scripted_worker(&harness, "w2", 0);
    eventually("two agents on each worker", || async {
        let mut on_w2 = 0;
        for agent in agents {
            if node_of(&harness, agent).await.as_deref() == Some("w2") {
                on_w2 += 1;
            }
        }
        (on_w2 == 2).then_some(())
    })
    .await;
    // And it stops there.
    tokio::time::sleep(Duration::from_millis(800)).await;
    let mut on_w2 = 0;
    for agent in agents {
        if node_of(&harness, agent).await.as_deref() == Some("w2") {
            on_w2 += 1;
        }
    }
    assert_eq!(on_w2, 2);
    control.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_standby_takes_over_when_the_leader_stops() {
    let harness = Harness::new().await.expect("harness");
    let first = harness.start_control("c1").await.expect("first control");
    eventually("c1 to lead", || async { first.is_leader().then_some(()) }).await;
    let second = harness.start_control("c2").await.expect("second control");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!second.is_leader(), "one leader at a time");

    first.shutdown().await.expect("shutdown");
    eventually("c2 to lead", || async { second.is_leader().then_some(()) }).await;
    second.shutdown().await.expect("shutdown");
}
