//! The channels role: each bot is read by exactly one channels node, and only while it holds the
//! bot's reader lease.

#[path = "common/cluster.rs"]
mod cluster;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cluster::{eventually, store_agent};
use serde_json::{Value, json};
use vizier_core::channels::VizierChannel;
use vizier_core::channels::readers::Reader;
use vizier_core::dependencies::VizierDependencies;
use vizier_core::integrations::kind::{AgentToolContext, Contribution, IntegrationKind, KindListing};
use vizier_core::schema::{ChannelPlatform, EventAction, EventDraft, Integration, IntegrationFamily, Requester};
use vizier_core::storage::integration::IntegrationStorage;
use vizier_fleet::Channels;
use vizier_fleet::testing::Harness;

/// A chat platform that only counts its open connections, across every node of the test.
struct FakeChat {
    open: Arc<AtomicUsize>,
}

impl IntegrationKind for FakeChat {
    fn id(&self) -> &'static str {
        "fake-chat"
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Channel
    }

    fn listing(&self) -> KindListing {
        KindListing { name: "Fake chat".into(), description: "a test platform".into(), icon: "discord".into(), fields: vec![] }
    }

    fn validate(&self, _name: &str, _settings: &Value) -> Result<(), String> {
        Ok(())
    }

    fn contribute(&self, _integration: &Integration, _ctx: &AgentToolContext) -> Contribution {
        Contribution::default()
    }

    fn reader(&self, _: &Integration, _: &str, _: &VizierDependencies) -> Option<(ChannelPlatform, Reader)> {
        let connection = Connection { open: self.open.clone(), closed: tokio::sync::Notify::new() };
        Some((ChannelPlatform::Discord, Arc::new(connection)))
    }
}

/// One connection to the fake platform: open while the reader runs.
struct Connection {
    open: Arc<AtomicUsize>,
    closed: tokio::sync::Notify,
}

#[async_trait::async_trait]
impl VizierChannel for Connection {
    async fn run(&self) -> anyhow::Result<()> {
        self.open.fetch_add(1, Ordering::SeqCst);
        self.closed.notified().await;
        self.open.fetch_sub(1, Ordering::SeqCst);
        Ok(())
    }

    async fn shutdown(&self) -> anyhow::Result<()> {
        self.closed.notify_one();
        Ok(())
    }
}

async fn start(harness: &Harness, node: &str, open: &Arc<AtomicUsize>) -> Channels {
    let mut options = harness.node_options();
    options.kinds = vec![Arc::new(FakeChat { open: open.clone() })];
    Channels::start_with(harness.bus.clone(), harness.node_config(node).expect("config"), node, options)
        .await
        .expect("channels node")
}

async fn connected(open: &AtomicUsize, count: usize) -> Option<()> {
    (open.load(Ordering::SeqCst) == count).then_some(())
}

#[tokio::test(flavor = "multi_thread")]
async fn one_bot_is_read_by_one_channels_node_and_moves_when_that_node_stops() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    let now = vizier_core::time::now();
    let integration = Integration {
        id: "bot-1".into(),
        kind: "fake-chat".into(),
        family: IntegrationFamily::Channel,
        name: "bot".into(),
        settings: json!({}),
        enabled: true,
        creator: None,
        agents: vec![],
        created_at: now,
        updated_at: now,
        global: false,
        secret_values: Default::default(),
    };
    let created = EventDraft::new(Requester::User("test".into()), EventAction::Created);
    harness.storage.save_integration(&integration, Some("alpha"), &[created]).await.expect("saved");

    let open = Arc::new(AtomicUsize::new(0));
    let a = start(&harness, "ch-a", &open).await;
    let b = start(&harness, "ch-b", &open).await;
    eventually("one connection", || connected(&open, 1)).await;
    let holder_is_a = a.reading() == ["bot-1"];
    assert_ne!(holder_is_a, b.reading() == ["bot-1"], "exactly one node holds the reader lease");
    // Stays at one: the other node keeps competing without connecting.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(open.load(Ordering::SeqCst), 1);

    // A worker runs no reader, yet the agent's channel health there shows the bot's reader.
    let worker = harness.start_worker("w1").await.expect("worker");
    let board = worker.runtime().deps().channel_board.clone();
    eventually("the worker to see the reader", || async {
        let seen = vizier_core::channels::connections::health_for(&board, "alpha");
        (seen.len() == 1).then_some(())
    })
    .await;
    worker.shutdown().await.expect("shutdown");

    let (holder, other) = if holder_is_a { (a, b) } else { (b, a) };
    holder.shutdown().await.expect("shutdown");
    eventually("the other node to read the bot", || async {
        (other.reading() == ["bot-1"]).then_some(())
    })
    .await;
    eventually("one connection again", || connected(&open, 1)).await;
    other.shutdown().await.expect("shutdown");
    assert_eq!(open.load(Ordering::SeqCst), 0);
}
