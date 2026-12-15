//! A node whose connection drops keeps its subscriptions and watches, and catches up.

mod common;

use std::time::Duration;

use vizier_schema::{BusError, ConnectionState, Envelope, StateEvent, Subject, SubjectPattern};

fn msg(byte: u8) -> Envelope {
    Envelope::new("t", vec![byte]).unwrap()
}

/// Wait (on the paused clock) until the client is connected again.
async fn reconnected(bus: &vizier_schema::Bus) {
    for _ in 0..200 {
        if bus.connection_state().state == ConnectionState::Connected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("did not reconnect");
}

async fn disconnected(bus: &vizier_schema::Bus) {
    for _ in 0..200 {
        if bus.connection_state().state == ConnectionState::Disconnected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never noticed the cut");
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn handles_survive_a_cut_and_report_the_gap_as_lag() {
    let (pipes, bus) = common::pair().await;
    let publisher = common::client(&pipes).await.unwrap();
    let mut sub = bus.messaging.subscribe(SubjectPattern::parse("t.x").unwrap()).await.unwrap();
    let mut watch = bus.state.watch("k.").await.unwrap();
    let subject = Subject::parse("t.x").unwrap();

    publisher.messaging.publish(&subject, msg(1)).await.unwrap();
    assert_eq!(sub.recv().await.unwrap().1.payload, vec![1]);

    pipes.cut();
    disconnected(&bus).await;
    // Published from the side that is away: lost, and counted.
    bus.messaging.publish(&subject, msg(2)).await.unwrap();
    assert!(sub.lagged() >= 1, "a message lost while away shows as lag");
    assert_eq!(bus.state.get("k.a").await.unwrap_err(), BusError::Closed);

    reconnected(&bus).await;
    reconnected(&publisher).await;
    // The subscription is registered again: new messages flow.
    tokio::time::sleep(Duration::from_millis(100)).await;
    publisher.messaging.publish(&subject, msg(3)).await.unwrap();
    assert_eq!(sub.recv().await.unwrap().1.payload, vec![3]);

    publisher.state.put("k.a", vec![7]).await.unwrap();
    match watch.recv().await.unwrap() {
        StateEvent::Put { key, value } => assert_eq!((key.as_str(), value.value), ("k.a", vec![7])),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_request_in_flight_when_the_link_drops_times_out() {
    let (pipes, bus) = common::pair().await;
    let _silent = bus.messaging.subscribe(SubjectPattern::parse("svc.slow").unwrap()).await.unwrap();
    let asking = {
        let bus = bus.clone();
        tokio::spawn(async move {
            bus.messaging.request(&Subject::parse("svc.slow").unwrap(), msg(0), Duration::from_secs(60)).await
        })
    };
    tokio::time::sleep(Duration::from_millis(10)).await;
    pipes.cut();
    let result = tokio::time::timeout(Duration::from_secs(5), asking).await.expect("does not hang").unwrap();
    assert_eq!(result.unwrap_err(), BusError::Timeout);
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_lease_cannot_be_renewed_while_away() {
    let (pipes, bus) = common::pair().await;
    let lease = bus.leases.acquire("work", Duration::from_secs(15)).await.unwrap();
    pipes.down();
    disconnected(&bus).await;
    assert!(bus.leases.renew(&lease).await.is_err(), "an unrenewable lease is lost to its holder");
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_connection_state_is_reported() {
    let (pipes, bus) = common::pair().await;
    assert_eq!(bus.connection_state().state, ConnectionState::Connected);
    pipes.down();
    disconnected(&bus).await;
    let since = bus.connection_state().since;
    pipes.serve(vizier_bus_vizier::server::BusServer::new(common::token()));
    reconnected(&bus).await;
    assert!(bus.connection_state().since >= since);
}
