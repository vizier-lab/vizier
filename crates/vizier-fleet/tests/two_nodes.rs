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

#[tokio::test]
async fn a_worker_that_loses_its_lease_mid_turn_hands_the_turn_on_and_its_late_writes_are_refused() {
    use cluster::{FailingRenews, bus_with_leases};
    use vizier_core::storage::turn::TurnStorage;
    use vizier_schema::InProcess;

    let backend = InProcess::new();
    let harness = Harness::with_bus(backend.bus()).await.expect("harness");
    let leases = FailingRenews::new(backend.clone());
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;
    let a = Worker::start_with(
        bus_with_leases(&backend, leases.clone()),
        harness.node_config("w1").expect("config"),
        "w1",
        harness.node_options(),
    )
    .await
    .expect("worker a");
    eventually("a to hold alpha", || holds(&a, "alpha")).await;

    // Mid-turn on A: the turn was accepted and began, so its row is running under A's fence.
    let on_a = a.runtime().deps().storage.clone();
    let turn = on_a.accept_turn(&session(), &chat("hello")).await.expect("accepted");
    on_a.start_turn(turn).await.expect("started on a");

    // A is cut off from the bus and its lease runs out; placement moves the agent to B.
    leases.fail(true);
    eventually("a to let alpha go", || async { a.held().await.is_empty().then_some(()) }).await;
    let b = harness.start_worker("w2").await.expect("worker b");
    place(&harness, "alpha", "w2", 2).await;
    eventually("b to hold alpha", || holds(&b, "alpha")).await;

    // B recovers the turn: it resumes it (and, with no model server behind the dummyplug
    // provider, ends it), so the row is B's to close, and it closes it once.
    let on_b = b.runtime().deps().storage.clone();
    eventually("b to resume and end the turn", || async {
        on_b.pending_turns("alpha").await.ok()?.is_empty().then_some(())
    })
    .await;

    // A's late writes for the closed turn find no row and change nothing: the turn is not
    // brought back, so no step of it can run twice.
    let _ = on_a.start_turn(turn).await;
    let _ = on_a.finish_turn(turn, None).await;
    assert!(on_b.pending_turns("alpha").await.expect("rows").is_empty(), "the closed turn stays closed");

    // A turn row that still exists is refused to A outright: the fence B took is newer.
    let queued = on_a.accept_turn(&session(), &chat("later")).await.expect("accepted");
    for (what, result) in [
        ("start", on_a.start_turn(queued).await),
        ("resume", on_a.note_resume(queued, 1).await.map(|_| ())),
        ("finish", on_a.finish_turn(queued, None).await),
    ] {
        let error = result.expect_err(what);
        assert!(vizier_core::storage::fence::is_ownership_lost(&error), "{what}: {error}");
    }
    on_b.finish_turn(queued, None).await.expect("b, the owner, may close it");

    a.shutdown().await.expect("shutdown a");
    b.shutdown().await.expect("shutdown b");
}
