//! The gRPC gateway as a role: alone on a bus with a worker, it carries a chat turn the worker
//! runs, refuses callers without a valid credential, and will not serve `auth: none` where other
//! machines can reach it.

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use tonic::Code;
use tonic::metadata::MetadataValue;
use vizier_core::config::fleet::{FleetGrpcConfig, GrpcAuth};
use vizier_core::storage::user::UserStorage;
use vizier_fleet::Worker;
use vizier_fleet::testing::Harness;
use vizier_grpc::proto;
use vizier_grpc::services::Api;

/// Long enough for any wait here on a slow CI machine; a pass ends much sooner.
const WAIT: Duration = Duration::from_secs(20);

/// An agent that answers with the offline dummyplug model, stored as a create would.
async fn store_agent(harness: &Harness, agent_id: &str) {
    use vizier_core::storage::agent::AgentStorage;
    let config = serde_json::from_value(serde_json::json!({
        "name": agent_id, "owner_id": null, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .expect("an agent config");
    harness
        .storage
        .create_agent(agent_id, &config)
        .await
        .expect("stored");
}

/// Places `agent_id` on `node`, as control would.
async fn place(harness: &Harness, agent_id: &str, node: &str) {
    use vizier_fleet::placement::{self, PlacementRecord};
    harness
        .bus
        .state
        .put(
            &placement::placement_key(agent_id),
            PlacementRecord::assigned(node, 1).encode(),
        )
        .await
        .expect("placement written");
}

async fn holds(worker: &Worker, agent: &str) -> Option<()> {
    worker
        .held()
        .await
        .iter()
        .any(|held| held == agent)
        .then_some(())
}

/// The gateway's API served on a loopback port; its address.
async fn serve(api: Api) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bound");
    let addr = listener.local_addr().expect("address");
    tokio::spawn(async move {
        vizier_grpc::server::serve_listener(
            api,
            &FleetGrpcConfig::default(),
            listener,
            std::future::pending(),
        )
        .await
        .expect("served");
    });
    format!("http://{addr}")
}

fn channel(addr: &str) -> tonic::transport::Channel {
    tonic::transport::Endpoint::from_shared(addr.to_string())
        .expect("endpoint")
        .connect_lazy()
}

/// A request carrying `token` as its bearer credential.
fn signed<T>(message: T, token: &str) -> tonic::Request<T> {
    let mut request = tonic::Request::new(message);
    let value: MetadataValue<_> = format!("Bearer {token}").parse().expect("header");
    request.metadata_mut().insert("authorization", value);
    request
}

fn frame(json: serde_json::Value) -> proto::ChatClientFrame {
    proto::ChatClientFrame {
        json: serde_json::from_value(json).ok(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_sent_over_the_chat_stream_runs_on_the_worker_and_comes_back_on_the_stream() {
    let harness = Harness::new().await.expect("harness");
    store_agent(&harness, "alpha").await;
    place(&harness, "alpha", "w1").await;
    let worker = harness.start_worker("w1").await.expect("worker");
    let held = tokio::time::timeout(WAIT, async {
        while holds(&worker, "alpha").await.is_none() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    held.await.expect("w1 holds alpha");

    let gateway = harness.start_gateway_grpc("gw").await.expect("gateway");
    let deps = gateway.runtime().deps().clone();
    let system = deps
        .storage
        .create_role("system", vec![], true)
        .await
        .expect("role");
    let user = deps
        .storage
        .create_user("root", "", &system.role_id)
        .await
        .expect("user");
    let http = deps.config.channels.http.clone().expect("http config");
    let token = vizier_http::auth::AuthService::new(&http)
        .generate_token(&user.user_id, "root", system.permissions.clone())
        .expect("token");
    let addr = serve(Api::new(deps).expect("api")).await;

    let (mut to_server, outbound) = futures::channel::mpsc::channel(8);
    to_server
        .send(frame(serde_json::json!({
            "agent_id": "alpha", "channel_id": "grpc-role", "topic_id": "first"
        })))
        .await
        .expect("open frame");
    to_server
        .send(frame(serde_json::json!({
            "timestamp": vizier_core::time::now(),
            "user": "root",
            "content": { "chat": "hello" },
            "metadata": {}
        })))
        .await
        .expect("chat frame");
    let mut client = proto::chat_client::ChatClient::new(channel(&addr));
    let mut frames = client
        .stream_topic_chat(signed(outbound, &token))
        .await
        .expect("stream opened")
        .into_inner();

    // No provider is configured for the dummyplug agent, so the turn ends in an error: enough to
    // prove it ran on the worker and its frames came back on this stream.
    let ended = tokio::time::timeout(WAIT, async {
        while let Some(Ok(frame)) = frames.next().await {
            let json = serde_json::to_value(frame.json).unwrap_or_default();
            let kind = json
                .pointer("/content")
                .and_then(|c| c.as_object())
                .and_then(|c| c.keys().next().cloned());
            if matches!(kind.as_deref(), Some("message" | "error")) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    assert!(ended, "the turn's last frame arrives on the stream");
    assert_eq!(worker.held().await, ["alpha"], "the gateway holds no agent");

    drop(to_server);
    tokio::time::sleep(Duration::from_millis(100)).await;
    gateway.into_runtime().shutdown().await.expect("shutdown");
    worker.shutdown().await.expect("shutdown");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_without_a_valid_credential_is_unauthenticated() {
    let harness = Harness::new().await.expect("harness");
    let gateway = harness.start_gateway_grpc("gw").await.expect("gateway");
    let deps = gateway.runtime().deps().clone();
    let role = deps
        .storage
        .create_role("member", vec![], false)
        .await
        .expect("role");
    let user = deps
        .storage
        .create_user("gone", "", &role.role_id)
        .await
        .expect("user");
    let http = deps.config.channels.http.clone().expect("http config");
    let token = vizier_http::auth::AuthService::new(&http)
        .generate_token(&user.user_id, "gone", role.permissions.clone())
        .expect("token");
    let addr = serve(Api::new(deps.clone()).expect("api")).await;
    let mut client = proto::agents_client::AgentsClient::new(channel(&addr));
    let list = || proto::ListAgentsRequest::default();

    let anonymous = client.list_agents(list()).await.expect_err("refused");
    assert_eq!(anonymous.code(), Code::Unauthenticated);
    let forged = client
        .list_agents(signed(list(), "not.a.token"))
        .await
        .expect_err("refused");
    assert_eq!(forged.code(), Code::Unauthenticated);
    client
        .list_agents(signed(list(), &token))
        .await
        .expect("a valid session is served");

    // A person removed after signing in: their session no longer resolves.
    deps.storage
        .delete_user(&user.user_id)
        .await
        .expect("removed");
    let revoked = client
        .list_agents(signed(list(), &token))
        .await
        .expect_err("refused");
    assert_eq!(revoked.code(), Code::Unauthenticated);

    gateway.into_runtime().shutdown().await.expect("shutdown");
}

#[tokio::test(flavor = "multi_thread")]
async fn no_auth_is_refused_on_an_address_other_machines_can_reach() {
    let harness = Harness::new().await.expect("harness");
    let gateway = harness.start_gateway_grpc("gw").await.expect("gateway");
    let config = FleetGrpcConfig {
        listen: "0.0.0.0:0".into(),
        auth: GrpcAuth::None,
        act_as: Some("root".into()),
        ..Default::default()
    };
    let served =
        vizier_grpc::serve_with_shutdown(gateway.runtime(), config, std::future::pending()).await;
    assert!(
        served.is_err(),
        "the bind is refused before anything listens"
    );
    gateway.into_runtime().shutdown().await.expect("shutdown");
}
