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

/// Speech for a call crosses the network: asked on the gateway, made on the worker.
#[tokio::test(flavor = "multi_thread")]
async fn a_gateway_gets_speech_from_a_worker_over_the_network() {
    let speech = Speech::start().await;
    let pcm = eventually("the worker to speak", || speech.speak()).await;
    assert_eq!(pcm.len(), 3200, "raw PCM, as the worker made it");
    speech.stop().await;
}

/// What the trip to the worker costs one sentence. The dummy voice takes no time of its own, so
/// this is the trip and the worker's bookkeeping. On an otherwise idle computer:
/// `cargo test --release -p vizier-fleet --test vizier_bus -- --ignored --nocapture measure_the_trip`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, not a check"]
async fn measure_the_trip_to_the_worker() {
    let speech = Speech::start().await;
    eventually("the worker to speak", || speech.speak()).await;
    let mut took = Vec::new();
    for _ in 0..500 {
        let asked = std::time::Instant::now();
        speech.speak().await.expect("speech");
        took.push(asked.elapsed());
    }
    took.sort();
    let at = |percent: usize| took[took.len() * percent / 100 - 1];
    eprintln!("{} sentences: median {:?}, 95% within {:?}, worst {:?}", took.len(), at(50), at(95), at(100));
    speech.stop().await;
}

/// A gateway beside the bus, and a worker that joined it over TCP and runs `alpha`.
struct Speech {
    gateway: vizier_fleet::GatewayNode,
    worker: Worker,
    listening: Listening,
    _server: BusServer,
    _harness: Harness,
}

impl Speech {
    async fn start() -> Self {
        use vizier_core::storage::agent::AgentStorage;

        let (server, listening) = serve().await;
        let harness = Harness::with_bus(server.bus()).await.expect("harness");
        let mut config = serde_json::to_value(cluster::agent_config("alpha")).expect("a config");
        config["tools"]["tts"] = serde_json::json!({ "enabled": true, "settings": { "provider": "dummyplug" } });
        let config = serde_json::from_value(config).expect("a config");
        harness.storage.create_agent("alpha", &config).await.expect("stored");
        place(&harness, "alpha", "w1", 1).await;
        let gateway = harness.start_gateway_http("g1").await.expect("gateway");
        let worker = worker(&harness, join(&listening, "w1").await, "w1").await;
        Self { gateway, worker, listening, _server: server, _harness: harness }
    }

    async fn speak(&self) -> Option<Vec<u8>> {
        use vizier_core::schema::{VizierChannelId, VizierSession};

        let call = VizierSession("alpha".into(), VizierChannelId::from_web("olive", "web"), Some("t".into()));
        self.gateway.runtime().deps().agents.speak("alpha", &call, "hello").await.ok()
    }

    async fn stop(self) {
        self.worker.shutdown().await.expect("shutdown");
        self.listening.stop();
    }
}
