//! The bus node restarts with nothing: what a node that was connected sees.

mod common;

use std::time::Duration;

use vizier_bus_vizier::server::BusServer;
use vizier_schema::{ConnectionState, LeaseEvent, StateEvent};

async fn reconnected(bus: &vizier_schema::Bus) {
    tokio::time::sleep(Duration::from_millis(10)).await;
    for _ in 0..400 {
        if bus.connection_state().state == ConnectionState::Connected {
            // Give the catch-up a moment to run.
            tokio::time::sleep(Duration::from_millis(200)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("did not reconnect");
}

fn restart(pipes: &common::Pipes) {
    pipes.down();
    pipes.serve(BusServer::new(common::token()));
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn lease_tokens_keep_rising_across_a_restart() {
    let (pipes, bus) = common::pair().await;
    let mut before = Vec::new();
    for _ in 0..5 {
        let lease = bus.leases.acquire("agent.alpha", Duration::from_secs(15)).await.unwrap();
        before.push(lease.token);
        bus.leases.release(lease).await.unwrap();
    }
    // A real restart takes far longer than the microsecond tokens are counted in.
    std::thread::sleep(Duration::from_millis(2));
    restart(&pipes);
    reconnected(&bus).await;
    let after = bus.leases.acquire("agent.alpha", Duration::from_secs(15)).await.unwrap();
    assert!(before.iter().all(|t| *t < after.token), "{before:?} then {:?}", after.token);
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_emptied_bus_reads_as_deletions_and_new_keys_as_puts() {
    let (pipes, bus) = common::pair().await;
    let mut watch = bus.state.watch("node.").await.unwrap();
    bus.state.put("node.a", vec![1]).await.unwrap();
    bus.state.put("node.b", vec![2]).await.unwrap();
    for _ in 0..2 {
        assert!(matches!(watch.recv().await, Some(StateEvent::Put { .. })));
    }

    restart(&pipes);
    // Something is written on the new bus before this node is back.
    let other = common::client(&pipes).await.unwrap();
    other.state.put("node.c", vec![3]).await.unwrap();
    reconnected(&bus).await;

    let mut deleted = Vec::new();
    let mut put = Vec::new();
    while let Some(event) = watch.try_recv() {
        match event {
            StateEvent::Delete { key } => deleted.push(key),
            StateEvent::Put { key, .. } => put.push(key),
        }
    }
    deleted.sort();
    assert_eq!(deleted, ["node.a", "node.b"]);
    assert_eq!(put, ["node.c"]);
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_held_lease_reads_as_expired_after_a_restart() {
    let (pipes, bus) = common::pair().await;
    let mut watch = bus.leases.watch("leader").await.unwrap();
    let _lease = bus.leases.acquire("leader", Duration::from_secs(15)).await.unwrap();
    assert!(matches!(watch.recv().await, Some(LeaseEvent::Acquired { .. })));

    restart(&pipes);
    reconnected(&bus).await;
    assert_eq!(watch.try_recv(), Some(LeaseEvent::Expired));
}
