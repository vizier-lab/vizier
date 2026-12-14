//! Node heartbeats and the registry, on the in-process bus with a paused clock.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::broadcast;
use vizier_fleet::nodes::{self, HEARTBEAT_EVERY, NODE_TTL};
use vizier_fleet::{Heartbeat, NodeEvent, NodeLoad, NodeRecord, NodeRegistry};
use vizier_schema::{FLEET_PROTOCOL, InProcess, SharedState};

fn record(id: &str) -> NodeRecord {
    NodeRecord::new(id, vec!["worker".into()], "0042", vec!["b".into(), "a".into()], "0.0.0")
}

async fn next(events: &mut broadcast::Receiver<NodeEvent>, within: Duration) -> NodeEvent {
    tokio::time::timeout(within, events.recv()).await.expect("an event in time").expect("the registry runs")
}

#[tokio::test(start_paused = true)]
async fn a_new_node_is_seen_joining() {
    let bus = InProcess::new();
    let registry = NodeRegistry::start(Arc::new(bus.clone())).await.unwrap();
    let mut events = registry.events();

    let _beat = Heartbeat::start(Arc::new(bus.clone()), record("n1"));
    match next(&mut events, Duration::from_secs(1)).await {
        NodeEvent::Joined(seen) => {
            assert_eq!(seen.node_id, "n1");
            assert_eq!(seen.protocol, FLEET_PROTOCOL);
            assert_eq!(seen.capabilities, vec!["a".to_string(), "b".to_string()]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(registry.live().len(), 1);
    assert!(registry.get("n1").is_some());

    // Rewrites keep it alive without announcing it again.
    tokio::time::sleep(NODE_TTL * 3).await;
    assert!(events.try_recv().is_err());
    assert_eq!(registry.live().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_load_is_carried_by_the_next_beat() {
    let bus = InProcess::new();
    let registry = NodeRegistry::start(Arc::new(bus.clone())).await.unwrap();
    let beat = Heartbeat::start(Arc::new(bus.clone()), record("n1"));
    beat.set_load(NodeLoad { running_turns: 2, held_agents: 7 });

    tokio::time::sleep(HEARTBEAT_EVERY + Duration::from_millis(10)).await;
    assert_eq!(registry.get("n1").unwrap().load, NodeLoad { running_turns: 2, held_agents: 7 });
}

#[tokio::test(start_paused = true)]
async fn a_node_that_stops_beating_is_seen_leaving_after_the_ttl() {
    let bus = InProcess::new();
    let registry = NodeRegistry::start(Arc::new(bus.clone())).await.unwrap();
    let mut events = registry.events();

    // A crashed node: one write, then nothing.
    let bytes = serde_json::to_vec(&record("n1")).unwrap();
    bus.put_ttl(&nodes::node_key("n1"), bytes, NODE_TTL).await.unwrap();
    assert!(matches!(next(&mut events, Duration::from_secs(1)).await, NodeEvent::Joined(_)));

    tokio::time::sleep(NODE_TTL - Duration::from_secs(1)).await;
    assert_eq!(registry.live().len(), 1, "still within its TTL");
    assert_eq!(next(&mut events, Duration::from_secs(2)).await, NodeEvent::Left("n1".into()));
    assert!(registry.live().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_graceful_stop_is_seen_at_once() {
    let bus = InProcess::new();
    let registry = NodeRegistry::start(Arc::new(bus.clone())).await.unwrap();
    let mut events = registry.events();
    let beat = Heartbeat::start(Arc::new(bus.clone()), record("n1"));
    assert!(matches!(next(&mut events, Duration::from_secs(1)).await, NodeEvent::Joined(_)));

    beat.stop().await;
    assert_eq!(next(&mut events, Duration::from_millis(1)).await, NodeEvent::Left("n1".into()));
    assert!(bus.get(&nodes::node_key("n1")).await.unwrap().is_none());
}

#[tokio::test(start_paused = true)]
async fn an_unreadable_record_is_ignored() {
    let bus = InProcess::new();
    let registry = NodeRegistry::start(Arc::new(bus.clone())).await.unwrap();
    bus.put(&nodes::node_key("junk"), b"not json".to_vec()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert!(registry.live().is_empty());
}

#[test]
fn a_configured_node_id_is_kept() {
    assert_eq!(nodes::node_id(Some("control-1")), "control-1");
}

#[test]
fn a_generated_node_id_is_fresh_every_time() {
    let a = nodes::node_id(None);
    let b = nodes::node_id(None);
    assert_ne!(a, b);
    assert_ne!(nodes::node_id(Some("  ")).trim(), "", "a blank id is generated");
    for id in [a, b] {
        assert!(id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{id}");
    }
}
