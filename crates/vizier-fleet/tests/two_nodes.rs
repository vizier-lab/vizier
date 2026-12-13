//! Gateways and a worker on one bus: a turn sent through one gateway runs on the worker, and
//! every gateway hears its frames.

#[path = "common/cluster.rs"]
mod cluster;

use std::time::Duration;

use cluster::{WAIT, eventually, place, store_agent};
use vizier_core::schema::{
    VizierChannelId, VizierRequest, VizierRequestContent, VizierResponseContent, VizierSession,
};
use vizier_fleet::Worker;
use vizier_fleet::testing::Harness;

async fn holds(worker: &Worker, agent: &str) -> Option<()> {
    worker.held().await.iter().any(|held| held == agent).then_some(())
}

fn session() -> VizierSession {
    VizierSession(
        "alpha".into(),
        VizierChannelId::HTTP("two-nodes".into(), "harness".into()),
        Some("first".into()),
    )
}

fn chat(text: &str) -> VizierRequest {
    VizierRequest {
        timestamp: vizier_core::time::now(),
        user: "two-nodes".into(),
        content: VizierRequestContent::Chat(text.into()),
        metadata: serde_json::json!({}),
        ..Default::default()
    }
}

/// Whether a terminal frame of this test's session arrives within the wait.
async fn turn_ends(events: &mut tokio::sync::broadcast::Receiver<vizier_core::transport::SessionEvent>) -> bool {
    use vizier_core::transport::SessionFrame;
    tokio::time::timeout(WAIT, async {
        loop {
            match events.recv().await {
                Ok(event) if event.session == session() => {
                    if let SessionFrame::Response(response) = event.frame
                        && matches!(
                            response.content,
                            VizierResponseContent::Message { .. } | VizierResponseContent::Error { .. }
                        )
                    {
                        return true;
                    }
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => return false,
            }
        }
    })
    .await
    .unwrap_or(false)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_sent_on_one_gateway_runs_on_the_worker_and_every_gateway_hears_it() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;
    let worker = harness.start_worker("w1").await.expect("worker");
    eventually("w1 to hold alpha", || holds(&worker, "alpha")).await;

    let gateway_a = harness.start_gateway_http("gw-a").await.expect("gateway a");
    let gateway_b = harness.start_gateway_http("gw-b").await.expect("gateway b");
    let mut heard_on_b = gateway_b.runtime().transport().subscribe_session_events();

    let mut heard_on_a = gateway_a.runtime().transport().subscribe_session_events();

    // The gateway a socket is on republishes each frame of its turn as a session event, as the
    // WebSocket handler does. No provider is configured for the dummyplug agent, so the turn
    // ends in an error: enough to prove where it ran and who heard about it.
    let transport = gateway_a.runtime().transport();
    let replies = transport.broadcast_sender(session()).await.expect("reply stream");
    transport.send_request(session(), chat("hello"), Some(replies)).await.expect("sent");
    assert!(turn_ends(&mut heard_on_a).await, "the gateway the turn was sent on hears it end");
    assert!(turn_ends(&mut heard_on_b).await, "another gateway hears the same turn end");

    // The gateways hold no agent: the turn ran on the worker alone.
    assert_eq!(worker.held().await, ["alpha"]);
    tokio::time::sleep(Duration::from_millis(100)).await;
    gateway_a.into_runtime().shutdown().await.expect("shutdown");
    gateway_b.into_runtime().shutdown().await.expect("shutdown");
    worker.shutdown().await.expect("shutdown");
}
