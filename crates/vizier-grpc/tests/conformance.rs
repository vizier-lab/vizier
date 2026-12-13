//! REST and gRPC answer alike: every REST conformance vector is also sent to the rpc with the
//! same operation id, and its answer, read back as REST JSON, must match what REST sent.
//!
//! The rpc is called through the compiled descriptors (a dynamic message per request), so the
//! test reaches every rpc by name without a client per service. A vector's path and query
//! parameters and its JSON body become the request message's fields, as the generator laid
//! them out. Operations listed in `tests/conformance-pending.txt` are skipped, each with its
//! reason.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use axum::{body::Body, http::Request};
use prost_reflect::{
    DynamicMessage, Kind, MessageDescriptor, MethodDescriptor, ReflectMessage, SerializeOptions,
};
use serde_json::{Value, json};
use tonic::codec::{Codec, DecodeBuf, Decoder, EncodeBuf, Encoder};
use tower::ServiceExt;
use vizier_core::{
    config::VizierConfig,
    runtime::{RuntimeOptions, VizierRuntime},
    schema::{AgentConfig, Preset, Share},
    storage::{agent::AgentStorage, user::UserStorage},
};
use vizier_grpc::{convert, services::Api, status};
use vizier_http::auth::AuthService;

#[path = "../../vizier-http/tests/conformance/common.rs"]
mod common;
#[path = "../../vizier-http/tests/conformance/groups/mod.rs"]
mod groups;

// ---------------------------------------------------------------------------------------------
// A codec for dynamic messages
// ---------------------------------------------------------------------------------------------

#[derive(Clone)]
struct DynCodec(MessageDescriptor);
struct DynEncoder;
struct DynDecoder(MessageDescriptor);

impl Codec for DynCodec {
    type Encode = DynamicMessage;
    type Decode = DynamicMessage;
    type Encoder = DynEncoder;
    type Decoder = DynDecoder;
    fn encoder(&mut self) -> DynEncoder {
        DynEncoder
    }
    fn decoder(&mut self) -> DynDecoder {
        DynDecoder(self.0.clone())
    }
}

impl Encoder for DynEncoder {
    type Item = DynamicMessage;
    type Error = tonic::Status;
    fn encode(
        &mut self,
        item: DynamicMessage,
        dst: &mut EncodeBuf<'_>,
    ) -> Result<(), tonic::Status> {
        prost::Message::encode(&item, dst).map_err(|e| tonic::Status::internal(e.to_string()))
    }
}

impl Decoder for DynDecoder {
    type Item = DynamicMessage;
    type Error = tonic::Status;
    fn decode(&mut self, src: &mut DecodeBuf<'_>) -> Result<Option<DynamicMessage>, tonic::Status> {
        DynamicMessage::decode(self.0.clone(), src)
            .map(Some)
            .map_err(|e| tonic::Status::internal(e.to_string()))
    }
}

// ---------------------------------------------------------------------------------------------
// The fixture: the same people and agents as the REST harness
// ---------------------------------------------------------------------------------------------

struct Person {
    id: String,
    jwt: String,
    label: &'static str,
}

fn agent(name: &str, owner: &str) -> AgentConfig {
    serde_json::from_value(json!({
        "name": name, "owner_id": owner, "system_prompt": null, "description": null,
        "provider": "dummyplug", "model": "dummyplug", "thinking_depth": 1,
        "tools": {"timeout": "30s"}, "silent_read_initiative_chance": 0.0,
        "prompt_timeout": "1m", "heartbeat_interval": "1m"
    }))
    .unwrap()
}

/// Generated or time-dependent values, and absent fields: proto has no `null`, so an absent
/// optional field and a REST `null` are the same answer.
fn scrub(value: &mut Value) {
    const VOLATILE: &[&str] = &[
        "timestamp",
        "uid",
        "updated",
        "seq",
        "revision_id",
        "role_id",
        "id",
        "accounting_since",
        "media_accounting_since",
        "hours",
        "date",
        // A provider's reachability comes from a background probe: unknown on the first
        // read, known on a later one.
        "reachable",
    ];
    match value {
        Value::Object(map) => {
            map.values_mut().for_each(scrub);
            // Proto cannot tell an empty list or message from an absent one, so neither counts.
            map.retain(|k, v| {
                !v.is_null()
                    && v.as_array().is_none_or(|a| !a.is_empty())
                    && v.as_object().is_none_or(|o| !o.is_empty())
                    && !k.ends_with("_at")
                    && !VOLATILE.contains(&k.as_str())
            });
        }
        Value::Array(items) => items.iter_mut().for_each(scrub),
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Vector → operation → request message
// ---------------------------------------------------------------------------------------------

struct Operation {
    template: String,
    method: String,
    id: String,
    tag: String,
}

fn camel(s: &str) -> String {
    s.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

fn operations(spec: &Value) -> Vec<Operation> {
    let mut out = vec![];
    for (template, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let (Some(id), Some(tag)) = (op["operationId"].as_str(), op["tags"][0].as_str()) else {
                continue;
            };
            out.push(Operation {
                template: template.clone(),
                method: method.to_uppercase(),
                id: id.into(),
                tag: tag.into(),
            });
        }
    }
    out
}

/// The path parameters of `concrete` under `template`, or `None` when it is not an instance.
fn path_params(template: &str, concrete: &str) -> Option<BTreeMap<String, String>> {
    let (t, c): (Vec<_>, Vec<_>) = (template.split('/').collect(), concrete.split('/').collect());
    if t.len() != c.len() {
        return None;
    }
    let mut params = BTreeMap::new();
    for (t, c) in t.iter().zip(&c) {
        if t.starts_with('{') && t.ends_with('}') {
            params.insert(
                t.trim_matches(|ch| ch == '{' || ch == '}').to_string(),
                decode(c),
            );
        } else if t != c {
            return None;
        }
    }
    Some(params)
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A query or path value as the JSON the field's kind takes.
fn typed(kind: &Kind, repeated: bool, raw: &str) -> Value {
    if repeated {
        return Value::Array(raw.split(',').map(|r| typed(kind, false, r)).collect());
    }
    match kind {
        Kind::Bool => Value::Bool(raw == "true"),
        Kind::Int32 | Kind::Sint32 | Kind::Sfixed32 | Kind::Uint32 | Kind::Fixed32 => raw
            .parse::<i64>()
            .map(Value::from)
            .unwrap_or_else(|_| Value::String(raw.into())),
        Kind::Double | Kind::Float => raw
            .parse::<f64>()
            .map(Value::from)
            .unwrap_or_else(|_| Value::String(raw.into())),
        _ => Value::String(raw.into()),
    }
}

/// The request message's JSON for a vector, or why it cannot be built.
fn request_json(
    input: &MessageDescriptor,
    params: &BTreeMap<String, String>,
    query: &str,
    body: Option<&Value>,
) -> Value {
    let mut map = serde_json::Map::new();
    let mut put = |name: &str, raw: &str| {
        if let Some(field) = input.get_field_by_name(name) {
            map.insert(name.into(), typed(&field.kind(), field.is_list(), raw));
        }
    };
    for (k, v) in params {
        put(k, v);
    }
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        put(&decode(k), &decode(v));
    }
    match body {
        // A raw body (bytes are base64 in proto3 JSON).
        Some(body) if input.get_field_by_name("body").is_some_and(|f| f.kind() == Kind::Bytes) => {
            use base64::Engine;
            let raw = base64::engine::general_purpose::STANDARD.encode(body.to_string());
            map.insert("body".into(), Value::String(raw));
        }
        Some(body) if input.get_field_by_name("body").is_some() && params.get("body").is_none() => {
            map.insert("body".into(), body.clone());
        }
        Some(Value::Object(fields)) => {
            for (k, v) in fields {
                map.insert(k.clone(), v.clone());
            }
        }
        _ => {}
    }
    Value::Object(map)
}

fn to_json(message: &DynamicMessage) -> Value {
    let options = SerializeOptions::new()
        .use_proto_field_name(true)
        .skip_default_fields(false);
    let mut value = message
        .serialize_with_options(serde_json::value::Serializer, &options)
        .unwrap();
    convert::normalize(message.descriptor().full_name(), &mut value);
    value
}

/// The HTTP status a gRPC code stands for, as the server maps them.
fn http_of(code: tonic::Code) -> Vec<u16> {
    use tonic::Code::*;
    match code {
        Ok => vec![200, 201, 202, 204],
        InvalidArgument => vec![400],
        Unauthenticated => vec![401],
        PermissionDenied => vec![403],
        NotFound => vec![404, 410],
        AlreadyExists => vec![409],
        FailedPrecondition => vec![422],
        ResourceExhausted => vec![413, 429],
        Unavailable => vec![503, 502],
        OutOfRange => vec![416],
        Unimplemented => vec![],
        _ => vec![500],
    }
}

async fn call(
    channel: &tonic::transport::Channel,
    method: &MethodDescriptor,
    message: DynamicMessage,
    jwt: &str,
) -> Result<Value, tonic::Status> {
    let mut grpc = tonic::client::Grpc::new(channel.clone());
    grpc.ready()
        .await
        .map_err(|e| tonic::Status::unavailable(e.to_string()))?;
    let path = tonic::codegen::http::uri::PathAndQuery::from_str(&format!(
        "/{}/{}",
        method.parent_service().full_name(),
        method.name()
    ))
    .unwrap();
    let mut request = tonic::Request::new(message);
    request
        .metadata_mut()
        .insert("authorization", format!("Bearer {jwt}").parse().unwrap());
    let codec = DynCodec(method.output());
    if method.is_server_streaming() {
        let mut stream = grpc
            .server_streaming(request, path, codec)
            .await?
            .into_inner();
        let mut chunks = 0;
        while let Some(item) = stream.message().await? {
            let _ = item;
            chunks += 1;
        }
        Ok(json!({ "chunks": chunks }))
    } else {
        Ok(to_json(
            &grpc.unary(request, path, codec).await?.into_inner(),
        ))
    }
}

// ---------------------------------------------------------------------------------------------
// The test
// ---------------------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn every_rpc_answers_like_its_rest_operation() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = VizierConfig::with_workspace(dir.path().join("node"));
    config.channels.http.as_mut().unwrap().jwt_secret = "conformance-secret".into();
    config.catalogue.refresh = false;
    let runtime = VizierRuntime::start(RuntimeOptions {
        config,
        ..Default::default()
    })
    .await
    .unwrap();
    let storage = runtime.deps().storage.clone();
    let http_cfg = runtime.deps().config.channels.http.clone().unwrap();
    let auth = AuthService::new(&http_cfg);

    let system = storage.create_role("system", vec![], true).await.unwrap();
    let owner_role = storage.create_role("owner", vec![], false).await.unwrap();
    let none_role = storage.create_role("none", vec![], false).await.unwrap();
    let mut people = vec![];
    for (name, role, label) in [
        ("root", &system, "system"),
        ("olive", &owner_role, "owner"),
        ("nobody", &none_role, "none"),
        ("chester", &none_role, "chat"),
        ("fiona", &none_role, "full"),
    ] {
        let user = storage.create_user(name, "", &role.role_id).await.unwrap();
        let jwt = auth
            .generate_token(&user.user_id, name, role.permissions.clone())
            .unwrap();
        people.push(Person {
            id: user.user_id,
            jwt,
            label,
        });
    }
    let mut shared = agent("A", &people[1].id);
    shared.shared_to = vec![
        Share::new(people[3].id.clone(), Preset::Chat),
        Share::new(people[4].id.clone(), Preset::Full),
    ];
    storage.create_agent("agent-a", &shared).await.unwrap();
    storage
        .create_agent("agent-b", &agent("B", &people[0].id))
        .await
        .unwrap();

    // The gRPC server on a free local port, beside the REST router of the same runtime.
    let api = Api::with_auth(
        runtime.deps().clone(),
        vizier_grpc::auth::Authenticator::required(storage.clone(), http_cfg.clone()),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let grpc_config = vizier_core::config::fleet::FleetGrpcConfig::default();
    tokio::spawn(async move {
        vizier_grpc::server::serve_listener(api, &grpc_config, listener, std::future::pending())
            .await
            .unwrap();
    });
    let channel = tonic::transport::Endpoint::from_shared(format!("http://{addr}"))
        .unwrap()
        .connect_lazy();

    let spec = serde_json::to_value(vizier_http::openapi()).unwrap();
    let ops = operations(&spec);
    let pool = convert::descriptor_pool();
    let pending: BTreeMap<String, String> = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/conformance-pending.txt"),
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| l.split_once(' '))
    .map(|(op, why)| (op.to_string(), why.to_string()))
    .collect();

    let mut differences = BTreeSet::new();
    let mut checked = BTreeSet::new();
    for person in &people {
        for vector in groups::all() {
            let (path, query) = vector.path.split_once('?').unwrap_or((vector.path, ""));
            let Some((op, params)) = ops
                .iter()
                .filter(|o| o.method == vector.method)
                .find_map(|o| path_params(&o.template, path).map(|p| (o, p)))
            else {
                continue;
            };
            if pending.contains_key(&op.id) {
                continue;
            }
            let service = pool
                .get_service_by_name(&format!("vizier.v1.{}", camel(&op.tag)))
                .unwrap();
            let Some(method) = service.methods().find(|m| m.name() == camel(&op.id)) else {
                differences.insert(format!("{}: no rpc {}", op.id, camel(&op.id)));
                continue;
            };
            if method.is_client_streaming() {
                continue;
            }
            checked.insert(op.id.clone());

            // REST.
            let mut req = Request::builder()
                .method(vector.method)
                .uri(format!("/api/v1{}", vector.path))
                .header("authorization", format!("Bearer {}", person.jwt));
            let body = match &vector.body {
                Some(b) => {
                    req = req.header("content-type", "application/json");
                    Body::from(b.to_string())
                }
                None => Body::empty(),
            };
            let res = vizier_http::router(&runtime, &http_cfg)
                .oneshot(req.body(body).unwrap())
                .await
                .unwrap();
            let rest_status = res.status().as_u16();
            let bytes = axum::body::to_bytes(res.into_body(), 4 << 20)
                .await
                .unwrap();
            let mut rest: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            scrub(&mut rest);

            // gRPC.
            let request = request_json(&method.input(), &params, query, vector.body.as_ref());
            let label = format!("{} {} as {}", op.id, vector.path, person.label);
            let message = match DynamicMessage::deserialize(method.input(), request.clone()) {
                Ok(m) => m,
                Err(e) => {
                    // A request REST refuses as malformed may not fit the typed message at all.
                    if rest_status != 400 && rest_status != 422 {
                        differences.insert(format!("{label}: request {request} does not fit: {e}"));
                    }
                    continue;
                }
            };
            match call(&channel, &method, message, &person.jwt).await {
                Ok(mut answer) => {
                    let listed = answer.get("data").is_some_and(Value::is_array);
                    if !(200..300).contains(&rest_status) {
                        differences.insert(format!("{label}: REST {rest_status} {rest}, gRPC OK"));
                    } else if !method.is_server_streaming() {
                        scrub(&mut answer);
                        let mut data = rest.get("data").cloned().unwrap_or(Value::Null);
                        // A page where the reply holds a plain list: the page's items.
                        // A page leaves out `items` when it has none.
                        if listed && data.is_object() {
                            data = data.get("items").cloned().unwrap_or(json!([]));
                        }
                        let mut want = json!({ "data": data });
                        scrub(&mut want);
                        if answer != want {
                            differences.insert(format!("{label}:\n  REST {want}\n  gRPC {answer}"));
                        }
                    }
                }
                Err(status) => {
                    // A body REST's extractor rejects (a `422` with no envelope) is a request
                    // gRPC could not read: `INVALID_ARGUMENT`.
                    let unreadable = rest_status == 422 && rest.is_null() && status.code() == tonic::Code::InvalidArgument;
                    if unreadable {
                        continue;
                    }
                    if !http_of(status.code()).contains(&rest_status) {
                        differences.insert(format!(
                            "{label}: REST {rest_status} {rest}, gRPC {:?} {}",
                            status.code(),
                            status.message()
                        ));
                    } else if let Some(mut envelope) = status::envelope(&status) {
                        scrub(&mut envelope);
                        let msg = |v: &Value| v.get("message").cloned();
                        if msg(&envelope) != msg(&rest) {
                            differences.insert(format!(
                                "{label}: message REST {:?}, gRPC {:?}",
                                msg(&rest),
                                msg(&envelope)
                            ));
                        }
                    }
                }
            }
        }
    }
    eprintln!("checked {} operations", checked.len());
    let report: Vec<_> = differences.into_iter().collect();
    assert!(
        report.is_empty(),
        "{} differences:\n{}",
        report.len(),
        report.join("\n")
    );
}
