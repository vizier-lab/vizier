//! The worker role: it holds exactly the agents placed on it whose lease it holds, and lets an
//! agent go the moment either stops being true.

#[path = "common/cluster.rs"]
mod cluster;

use cluster::{FailingRenews, bus_with_leases, eventually, place, store_agent};
use vizier_core::agents_client::{AgentsClient, LocalAgentsClient};
use vizier_fleet::Worker;
use vizier_fleet::testing::Harness;
use vizier_schema::InProcess;

async fn holds(worker: &Worker, agent: &str) -> Option<()> {
    worker.held().await.iter().any(|held| held == agent).then_some(())
}

async fn holds_nothing(worker: &Worker) -> Option<()> {
    worker.held().await.is_empty().then_some(())
}

#[tokio::test]
async fn a_worker_takes_an_agent_placed_on_it_and_answers_for_it() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    store_agent(&harness, "beta").await;
    place(&harness, "alpha", "w1", 1).await;
    place(&harness, "beta", "w-other", 1).await;

    let worker = harness.start_worker("w1").await.expect("worker");
    eventually("w1 to hold alpha", || holds(&worker, "alpha")).await;
    assert_eq!(worker.held().await, ["alpha"], "an agent placed elsewhere is not taken");

    // The agent answers over the bus, as a gateway on another node would reach it.
    let client = LocalAgentsClient::new(worker.runtime().deps().transport.clone());
    let health = client.health("alpha").await.expect("alpha answers");
    assert_eq!(health.agent_id, "alpha");
    worker.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn a_worker_whose_lease_renewals_fail_lets_the_agent_go() {
    let backend = InProcess::new();
    let harness = Harness::with_bus(backend.bus()).await.expect("harness");
    let leases = FailingRenews::new(backend.clone());
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;

    let worker = Worker::start_with(
        bus_with_leases(&backend, leases.clone()),
        harness.node_config("w1").expect("config"),
        "w1",
        harness.node_options(),
    )
    .await
    .expect("worker");
    eventually("w1 to hold alpha", || holds(&worker, "alpha")).await;

    // Cut off: renewals fail, and so does every attempt to win the lease back.
    leases.fail(true);
    eventually("w1 to release alpha", || holds_nothing(&worker)).await;

    // Back on the bus: the agent is still placed here, so the worker takes it again.
    leases.fail(false);
    eventually("w1 to hold alpha again", || holds(&worker, "alpha")).await;
    worker.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn placement_moving_an_agent_hands_it_from_one_worker_to_the_other() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1", 1).await;
    let w1 = harness.start_worker("w1").await.expect("w1");
    let w2 = harness.start_worker("w2").await.expect("w2");
    eventually("w1 to hold alpha", || holds(&w1, "alpha")).await;

    place(&harness, "alpha", "w2", 2).await;
    eventually("w2 to hold alpha", || holds(&w2, "alpha")).await;
    assert!(w1.held().await.is_empty(), "never two owners at once");

    // An older record arriving late is ignored.
    place(&harness, "alpha", "w1", 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(w2.held().await, ["alpha"]);
    assert!(w1.held().await.is_empty());

    w1.shutdown().await.expect("shutdown");
    w2.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn when_a_worker_leaves_control_moves_its_agents_to_another() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    let control = harness.start_control("c1").await.expect("control");
    let w1 = harness.start_worker("w1").await.expect("w1");
    let owner = eventually("alpha to be held", || async {
        holds(&w1, "alpha").await.map(|()| "w1")
    })
    .await;
    assert_eq!(owner, "w1");

    let w2 = harness.start_worker("w2").await.expect("w2");
    w1.shutdown().await.expect("w1 leaves");
    eventually("w2 to hold alpha", || holds(&w2, "alpha")).await;

    w2.shutdown().await.expect("shutdown");
    control.shutdown().await.expect("shutdown");
}

/// What a gateway needs from speech arrives over the bus, whichever worker has the agent.
#[tokio::test]
async fn a_call_is_heard_and_spoken_by_whichever_worker_has_the_agent() {
    use vizier_core::agents_client::{AgentUnavailable, AgentUnavailableReason};
    use vizier_core::schema::{VizierAttachment, VizierAttachmentContent, VizierChannelId, VizierSession};
    use vizier_core::storage::agent::AgentStorage;

    let harness = Harness::new().await.expect("harness");
    let mut config = serde_json::to_value(cluster::agent_config("alpha")).expect("a config");
    let dummyplug = serde_json::json!({ "enabled": true, "settings": { "provider": "dummyplug" } });
    config["tools"]["stt"] = dummyplug.clone();
    config["tools"]["tts"] = dummyplug;
    harness.storage.create_agent("alpha", &serde_json::from_value(config).expect("a config")).await.expect("stored");

    let gateway = harness.start_gateway_http("g1").await.expect("gateway");
    let deps = gateway.runtime().deps().clone();
    let call = VizierSession("alpha".into(), VizierChannelId::from_web("olive", "web"), Some("t".into()));

    let error = deps.agents.speak("alpha", &call, "hello").await.expect_err("nobody runs it yet");
    assert_eq!(AgentUnavailable::parse(&error.0).map(|f| f.reason), Some(AgentUnavailableReason::NoOwner));

    let speaks = || async { deps.agents.speak("alpha", &call, "hello").await.ok() };
    place(&harness, "alpha", "w1", 1).await;
    let w1 = harness.start_worker("w1").await.expect("w1");
    assert_eq!(eventually("w1 to speak", speaks).await.len(), 3200);

    place(&harness, "alpha", "w2", 2).await;
    let w2 = harness.start_worker("w2").await.expect("w2");
    eventually("w2 to hold alpha", || holds(&w2, "alpha")).await;
    assert_eq!(eventually("w2 to speak", speaks).await.len(), 3200);

    let missing = VizierAttachment { filename: "x.wav".into(), content: VizierAttachmentContent::Local("/files/none/x.wav".into()) };
    let failed = deps.agents.transcribe("alpha", &call, &missing).await.expect_err("nothing to read");
    assert!(AgentUnavailable::parse(&failed.0).is_none(), "the worker answered: {failed}");

    w1.shutdown().await.expect("shutdown");
    w2.shutdown().await.expect("shutdown");
}
