# Contract: the gRPC gateway

A typed gRPC API with the same operations as the REST API, served over the same core service layer. Package `vizier.v1`. Feature `gateway-grpc` on the binary, in the default build.

## Source of truth

- The `.proto` files in `crates/vizier-schema/proto/vizier/v1/` are **generated from the OpenAPI document** and checked in. `crates/vizier-grpc/tests/proto_in_sync.rs` regenerates them and fails on any difference; `UPDATE_PROTO=1` rewrites them.
- Field numbers are pinned in `proto/vizier/v1/field-numbers.lock`: new fields take the next number, removed ones become `reserved`. Regenerating never renumbers a field.
- Every `#[utoipa::path]` has an explicit `tag` (→ service) and a unique `operation_id` (→ rpc). A test fails on a missing tag, a duplicate id, or an OpenAPI operation with no registered rpc handler.
- `vizier-grpc/build.rs` compiles the proto with `protox` (no `protoc`), `prost` and `pbjson-build`.

## Mapping rules

| OpenAPI | proto |
|---|---|
| tag `integrations` | `service Integrations` |
| operation id `get_integration` | `rpc GetIntegration(GetIntegrationRequest) returns (GetIntegrationResponse)` |
| path + query parameters + body fields | fields of `…Request` (path params first, in path order) |
| `APIResponse<T>` | `…Response` wraps `T` as field `data` (or `T`'s fields when `T` is an object) |
| component schema | `message` of the same name |
| `Option<T>` / nullable | `optional` |
| `HashMap<String, T>` | `map<string, T>` |
| unit-variant enum | `enum` with an `…_UNSPECIFIED = 0` first value |
| internally/externally tagged enum | `oneof` |
| `serde_json::Value` | `google.protobuf.Value` |
| timestamps (`time::stored` text) | `string` (the same RFC 3339 text REST sends) |
| `Vec<u8>` / binary body | `bytes` |

Wire JSON of every generated message (pbjson) equals the REST JSON of the core type it came from; a round-trip test per message checks it against the OpenAPI examples.

One difference is accepted: proto3 cannot tell an absent repeated or map field from an empty one, so a list or map REST leaves out comes back as `[]` or `{}`. Every such field in core deserializes a missing value as empty (`#[serde(default)]`), so the two mean the same to a REST client and to core. The round-trip test (`crates/vizier-grpc/tests/round_trip.rs`) treats them as equal and checks everything else exactly, on samples generated from the schema since the document has no examples.

## Example (generated shape)

```proto
service Integrations {
  rpc ListIntegrations(ListIntegrationsRequest) returns (ListIntegrationsResponse);
  rpc GetIntegration(GetIntegrationRequest) returns (GetIntegrationResponse);
  rpc UpdateIntegration(UpdateIntegrationRequest) returns (UpdateIntegrationResponse);
  rpc DeleteIntegration(DeleteIntegrationRequest) returns (DeleteIntegrationResponse);
  rpc GetIntegrationKindIcon(GetIntegrationKindIconRequest) returns (stream BlobChunk);
}

message GetIntegrationRequest { string id = 1; }
message GetIntegrationResponse { IntegrationDetail data = 1; }

message UpdateIntegrationRequest {
  string id = 1;
  optional string name = 2;
  google.protobuf.Value settings = 3;
  optional bool enabled = 4;
}
```

## Streaming rpcs

| REST / WebSocket | rpc |
|---|---|
| `GET /agents/{agent_id}/channel/{channel_id}/topic/{topic_id}/chat` (WebSocket, incl. live voice) | `Chat.Stream(stream ChatClientFrame) returns (stream ChatServerFrame)`; the first client frame is `OpenTopic{agent_id, channel_id, topic_id}` |
| `GET /inbox/stream` | `Inbox.Stream(InboxStreamRequest) returns (stream InboxEvent)` |
| memory import (multipart) | `Memory.Import(stream MemoryImportChunk) returns (MemoryImportResponse)`; first chunk carries the metadata, later chunks `bytes` |
| byte-returning routes (artifacts, files, catalogue logos, integration kind icons, ui pages, app assets) | server streaming: first `BlobChunk` carries `BlobHeader{content_type, length, name}`, later ones `bytes`; a range is a request field |

`ChatClientFrame` and `ChatServerFrame` are `oneof`s of the typed messages the WebSocket carries today: send, abort, client tool declare/answer, live voice audio in; `VizierResponse`, `SessionEvent`, client tool call, live voice audio and transcript out.

Plus `grpc.health.v1.Health` (serving when the bus and storage are reachable) and server reflection.

## Authentication

| `fleet.grpc.auth` | Behaviour |
|---|---|
| `required` (default) | `authorization: Bearer <JWT or API key>` metadata on every call and stream open; resolved as `require_auth` does, with role and permissions re-read per call, so revocation applies on the next call. Missing or invalid → `UNAUTHENTICATED`. A `Desktop` principal is never accepted. |
| `none` | every call runs as `fleet.grpc.act_as`; startup refuses a non-loopback `listen` unless `allow_unauthenticated_network: true`. |

Routes that are public over REST (login, capabilities, health) are public over gRPC too.

## Errors

Every rpc returns a gRPC status mapped from `ServiceError`; the REST JSON envelope (`status`, `message`, `code`, `data`) is attached as binary metadata `vizier-error-bin`.

| ServiceError | gRPC code |
|---|---|
| `Unauthorized` | `UNAUTHENTICATED` |
| `Forbidden`, `MissingPermission` | `PERMISSION_DENIED` |
| `NotFound`, `Gone` | `NOT_FOUND` |
| `Invalid` | `INVALID_ARGUMENT` |
| `Conflict` | `ALREADY_EXISTS` |
| `Unprocessable` (incl. `capability_unavailable`) | `FAILED_PRECONDITION` |
| `TooLarge`, `RateLimited` | `RESOURCE_EXHAUSTED` |
| `Unavailable` | `UNAVAILABLE` |
| `Internal` | `INTERNAL` |

## Handlers

One handler per rpc in `crates/vizier-grpc/src/services/<tag>.rs`: resolve the principal, convert the request into the core input type, call the same `vizier_core::service` function the REST handler calls, convert the result. Logic a REST handler does beyond parse/call/wrap moves into `core::service` first, so both transports share it.

## Conformance

`crates/vizier-http/tests/conformance/` sends every vector over REST and over the rpc with the same operation id, converts the gRPC reply back to JSON, and compares status and envelope with the recorded baseline; chat vectors compare `Chat.Stream` frames with the WebSocket's. `pending.txt` applies to both.
