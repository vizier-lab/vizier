//! Every subject a role's node subscribes to or publishes on is in that role's bus contract,
//! since the contract is what `vizier fleet nats-permissions` allows and nothing else.

#[path = "common/cluster.rs"]
mod cluster;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cluster::{place, store_agent};
use vizier_core::server_role::{ServerRole, ServerRoleSet};
use vizier_fleet::Node;
use vizier_fleet::testing::Harness;
use vizier_schema::contracts::RoleContract;
use vizier_schema::{
    Bus, BusError, Capabilities, Envelope, InProcess, Messaging, Subject, SubjectPattern, Subscription,
};

/// The in-process messaging, noting what one node subscribes to and publishes.
struct Recording {
    inner: InProcess,
    subscribed: Mutex<Vec<String>>,
    published: Mutex<Vec<String>>,
}

impl Recording {
    fn published(&self, subject: &Subject) {
        // A reply goes back to the asker's own address, which every role may answer.
        if !subject.as_str().starts_with("reply.") {
            self.published.lock().unwrap().push(subject.as_str().to_string());
        }
    }
}

#[async_trait::async_trait]
impl Messaging for Recording {
    async fn publish(&self, subject: &Subject, envelope: Envelope) -> Result<(), BusError> {
        self.published(subject);
        self.inner.publish(subject, envelope).await
    }

    async fn request(&self, subject: &Subject, envelope: Envelope, timeout: Duration) -> Result<Envelope, BusError> {
        self.published(subject);
        self.inner.request(subject, envelope, timeout).await
    }

    async fn subscribe(&self, pattern: SubjectPattern) -> Result<Subscription, BusError> {
        self.subscribed.lock().unwrap().push(pattern.as_str().to_string());
        self.inner.subscribe(pattern).await
    }
}

/// Whether `pattern` (a subscription) is covered by one of the contract's patterns.
fn covered_subscription(contract: &[&str], pattern: &str) -> bool {
    contract.iter().any(|allowed| {
        *allowed == pattern
            || (allowed.ends_with(".>") && pattern.starts_with(allowed.trim_end_matches('>')))
            || SubjectPattern::parse(*allowed)
                .ok()
                .zip(Subject::parse(pattern).ok())
                .is_some_and(|(allowed, subject)| allowed.matches(&subject))
    })
}

fn covered_subject(contract: &[&str], subject: &str) -> bool {
    let Ok(subject) = Subject::parse(subject) else { return false };
    contract
        .iter()
        .any(|allowed| SubjectPattern::parse(*allowed).is_ok_and(|allowed| allowed.matches(&subject)))
}

async fn run_role(role: ServerRole) -> (Vec<String>, Vec<String>) {
    let backend = InProcess::new();
    let harness = Harness::with_bus(backend.bus()).await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "node", 1).await;
    let recording = Arc::new(Recording {
        inner: backend.clone(),
        subscribed: Mutex::new(vec![]),
        published: Mutex::new(vec![]),
    });
    let bus = Bus::new(
        recording.clone(),
        Arc::new(backend.clone()),
        Arc::new(backend.clone()),
        Capabilities { messaging: true, leases: true, shared_state: true },
    );
    let mut config = harness.node_config("node").expect("config");
    config.channels.http = Some(serde_json::from_value(serde_json::json!({"port": 0, "jwt_secret": "x"})).unwrap());
    let node = Node::start(bus, config, "node", ServerRoleSet::only(role), harness.node_options())
        .await
        .expect("node");
    // Long enough to lead, place and take an agent.
    tokio::time::sleep(Duration::from_secs(2)).await;
    node.shutdown().await.expect("shutdown");
    let subscribed = recording.subscribed.lock().unwrap().clone();
    let published = recording.published.lock().unwrap().clone();
    (subscribed, published)
}

#[tokio::test(flavor = "multi_thread")]
async fn every_role_stays_inside_its_contract() {
    let mut outside = Vec::new();
    for role in ServerRole::ALL {
        let contract = RoleContract::ALL.iter().find(|c| c.role == role.as_str()).expect("a contract");
        let (subscribed, published) = run_role(role).await;
        for pattern in subscribed {
            if !covered_subscription(&contract.all_subscribes(), &pattern) {
                outside.push(format!("{} subscribes to {pattern}", role.as_str()));
            }
        }
        for subject in published {
            if !covered_subject(&contract.all_publishes(), &subject) {
                outside.push(format!("{} publishes on {subject}", role.as_str()));
            }
        }
    }
    outside.sort();
    outside.dedup();
    assert!(outside.is_empty(), "outside the contracts:\n{}", outside.join("\n"));
}
