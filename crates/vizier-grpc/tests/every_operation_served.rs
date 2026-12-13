//! Every REST operation has an rpc, and every rpc has a handler: called by a signed-in person
//! with an empty request, none answers `UNIMPLEMENTED`. An empty request fails most calls (no
//! such id, a field missing), which is fine; only "no handler" fails this test.

use std::str::FromStr;

use bytes::Buf;
use tonic::Code;
use tonic::codec::{Codec, DecodeBuf, Decoder, EncodeBuf, Encoder};
use vizier_core::config::VizierConfig;
use vizier_core::runtime::{RuntimeOptions, VizierRuntime};
use vizier_core::storage::user::UserStorage;
use vizier_grpc::{convert, services::Api};

/// Sends an empty message (zero bytes is every message with nothing set) and drops replies:
/// only the status matters here.
#[derive(Clone, Default)]
struct Empty;

impl Codec for Empty {
    type Encode = ();
    type Decode = ();
    type Encoder = Empty;
    type Decoder = Empty;

    fn encoder(&mut self) -> Self::Encoder {
        Empty
    }

    fn decoder(&mut self) -> Self::Decoder {
        Empty
    }
}

impl Encoder for Empty {
    type Item = ();
    type Error = tonic::Status;

    fn encode(&mut self, _: (), _: &mut EncodeBuf<'_>) -> Result<(), tonic::Status> {
        Ok(())
    }
}

impl Decoder for Empty {
    type Item = ();
    type Error = tonic::Status;

    fn decode(&mut self, buf: &mut DecodeBuf<'_>) -> Result<Option<()>, tonic::Status> {
        buf.advance(buf.remaining());
        Ok(Some(()))
    }
}

fn signed<T>(message: T, token: &str) -> tonic::Request<T> {
    let mut request = tonic::Request::new(message);
    request.metadata_mut().insert(
        "authorization",
        format!("Bearer {token}").parse().expect("header"),
    );
    request
}

/// `list_agents` → `ListAgents`.
fn camel(snake: &str) -> String {
    snake
        .split('_')
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn no_operation_is_left_without_a_handler() {
    let dir = tempfile::tempdir().expect("dir");
    let mut config = VizierConfig::with_workspace(dir.path().join("node"));
    config.channels.http.as_mut().expect("http").jwt_secret = "every-operation-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    })
    .await
    .expect("runtime");
    let deps = runtime.deps().clone();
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

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bound");
    let addr = listener.local_addr().expect("address");
    let api = Api::new(deps).expect("api");
    tokio::spawn(async move {
        let config = vizier_core::config::fleet::FleetGrpcConfig::default();
        vizier_grpc::server::serve_listener(api, &config, listener, std::future::pending())
            .await
            .expect("served");
    });
    let channel = tonic::transport::Endpoint::from_shared(format!("http://{addr}"))
        .expect("endpoint")
        .connect_lazy();

    let pool = convert::descriptor_pool();
    let spec = serde_json::to_value(vizier_http::openapi()).expect("spec");
    let mut missing = vec![];
    let mut unserved = vec![];
    let mut called = 0;
    for operation in spec["paths"]
        .as_object()
        .expect("paths")
        .values()
        .flat_map(|p| p.as_object().expect("item").values())
    {
        let id = operation["operationId"].as_str().expect("operation id");
        let tag = operation["tags"][0].as_str().expect("a tag");
        let method = pool
            .get_service_by_name(&format!("vizier.v1.{}", camel(tag)))
            .and_then(|service| service.methods().find(|m| m.name() == camel(id)));
        let Some(method) = method else {
            missing.push(id.to_string());
            continue;
        };

        let mut grpc = tonic::client::Grpc::new(channel.clone());
        grpc.ready().await.expect("ready");
        let path = tonic::codegen::http::uri::PathAndQuery::from_str(&format!(
            "/{}/{}",
            method.parent_service().full_name(),
            method.name()
        ))
        .expect("path");
        let code = match (method.is_client_streaming(), method.is_server_streaming()) {
            (true, _) => {
                let frames = futures::stream::iter(vec![()]);
                grpc.streaming(signed(frames, &token), path, Empty)
                    .await
                    .err()
                    .map(|s| s.code())
            }
            (false, true) => grpc
                .server_streaming(signed((), &token), path, Empty)
                .await
                .err()
                .map(|s| s.code()),
            (false, false) => grpc
                .unary(signed((), &token), path, Empty)
                .await
                .err()
                .map(|s| s.code()),
        };
        called += 1;
        if code == Some(Code::Unimplemented) {
            unserved.push(id.to_string());
        }
    }

    assert!(called > 150, "the operations were found ({called} called)");
    assert!(missing.is_empty(), "operations with no rpc: {missing:?}");
    assert!(
        unserved.is_empty(),
        "rpcs that answer UNIMPLEMENTED: {unserved:?}"
    );
}
