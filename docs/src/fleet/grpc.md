# Fleet: The gRPC API

> **Server edition.** The `gateway-grpc` role exists in builds with the `gateway-grpc` feature
> (the release binaries have it).

The `gateway-grpc` role serves the whole REST API over gRPC. Every REST operation has one rpc,
named after its operation id: `list_agents` is `vizier.v1.Agents/ListAgents`. Each rpc runs the
same code as its REST route, so it gives the same answers, makes the same checks and applies the
same limits. A test sends every REST request to both and compares the answers.

Memory bundle export and import are REST-only for now.

Like the HTTP gateway, the gRPC gateway runs no agents. It reaches them over the bus, so it can
run alone or next to `gateway-http`, behind its own load balancer.

## Turning it on

```sh
vizier run --role gateway-grpc
```

```yaml
vizier:
  fleet:
    grpc:
      listen: 0.0.0.0:50051     # the default
      auth: required            # the default: every call carries a bearer token
      tls:
        cert_file: /etc/vizier/grpc.pem
        key_file: /etc/vizier/grpc-key.pem
```

Without `tls` the server speaks plain HTTP/2. Put it behind a TLS proxy, or keep it on a private
network.

The server also offers:

- **health** (`grpc.health.v1.Health`): `SERVING` while the node reaches both the bus and the
  database, checked every 10 seconds;
- **reflection** (`grpc.reflection.v1`): so `grpcurl` and similar tools can list the services
  without the `.proto` files.

## Authentication

| `auth` | Each call | Risk |
|---|---|---|
| `required` | Carries `authorization: Bearer <token>`. The token is a JWT from `Auth/Login` or an API key, as for REST. | None beyond REST's. |
| `none` | Carries nothing. Every call runs as the user named in `act_as`, with that user's full access. | Anyone who can connect acts as that user. |

With `auth: none`, a node refuses to start if `listen` is an address other machines can reach,
unless `allow_unauthenticated_network: true` is also set. Use it only on loopback, for a local
tool or a sidecar.

```yaml
vizier:
  fleet:
    grpc:
      listen: 127.0.0.1:50051
      auth: none
      act_as: automation
```

A call without a valid token, or with the token of a user who has since been removed, gets
`UNAUTHENTICATED`. A call the user is not allowed to make gets `PERMISSION_DENIED`.

## Messages

Each request message holds the REST path and query parameters and the body's fields, all at
the top level. A body sent whole (a skill file, a webhook's event) is the request's `body` field.
Each reply holds `data`, the same value REST returns under `data`.

Proto has no `null`, and it cannot tell an empty list from an absent one. So:

- a field REST leaves out, or sends as `null`, is unset;
- an empty list is the same as no list. In `Auth/UpdateRail`, an empty `agents` means
  "leave it as it is", not "save an empty order". In `Auth/UpdateMyProfile`, an empty `alias`
  keeps the other names; clear them over REST;
- a list operation asked for a `limit` returns a page over REST (`items`, `total`, `counts`).
  Over gRPC it returns the page's `items`;
- free-form JSON (an integration's settings, a tool's input) is a `google.protobuf.Value`.

A webhook sent through `Triggers/ReceiveTriggerHook` carries its event in `body`, and the
trigger reads it as JSON. To send form-encoded or text events, use the REST address.

## Errors

A failed call returns a gRPC status. The REST error body (`code`, `message`, `data`) is in the
`vizier-error-bin` trailer as JSON, so a client can show the same message REST would.

| REST | gRPC |
|---|---|
| 400 | `INVALID_ARGUMENT` |
| 401 | `UNAUTHENTICATED` |
| 403 | `PERMISSION_DENIED` |
| 404, 410 | `NOT_FOUND` |
| 409 | `ALREADY_EXISTS` |
| 413, 429 | `RESOURCE_EXHAUSTED` (with a `retry-after` trailer for 429) |
| 416 | `OUT_OF_RANGE` |
| 422 | `FAILED_PRECONDITION`; a request the server cannot read is `INVALID_ARGUMENT` |
| 503 | `UNAVAILABLE` |
| 500 | `INTERNAL` |

## Streams

| REST | gRPC |
|---|---|
| A file, an artifact, a logo (a download) | A server stream of `BlobChunk`: one `header` (content type, length, name, range), then `data` chunks of up to 64 KiB. Ranges are request fields. |
| The chat WebSocket | `Chat/StreamTopicChat`, both ways. The first client frame names the conversation: `{"agent_id", "channel_id", "topic_id"}`. After that, each frame in either direction is one WebSocket message as JSON, in `json`. |
| The notifications WebSocket | `Inbox/StreamInbox`, a server stream of `InboxEvent`, each one WebSocket message as JSON. |

A message is at most 64 MiB.

## A first call

```sh
grpcurl -plaintext localhost:50051 list
grpcurl -plaintext -d '{"username": "admin", "password": "…"}' \
  localhost:50051 vizier.v1.Auth/Login
grpcurl -plaintext -H "authorization: Bearer $TOKEN" \
  localhost:50051 vizier.v1.Agents/ListAgents
```

From Rust, compile `crates/vizier-schema/proto/vizier/v1/*.proto` with `tonic-build`, then:

```rust
let mut agents = vizier::v1::agents_client::AgentsClient::connect("http://localhost:50051").await?;
let mut request = tonic::Request::new(vizier::v1::ListAgentsRequest::default());
request.metadata_mut().insert("authorization", format!("Bearer {token}").parse()?);
for agent in agents.list_agents(request).await?.into_inner().data {
    println!("{}", agent.name);
}
```

## Compatibility

The `.proto` files in `crates/vizier-schema/proto/vizier/v1/` are generated from the REST API's
OpenAPI document and checked in. Field numbers never change: a field that is removed keeps its
number reserved, and a new field takes the next free one (`field-numbers.lock` records them).
A client built against an older `vizier.v1` keeps working with a newer server; a field it does
not know is skipped. A change that would break this gets a new package, `vizier.v2`.
