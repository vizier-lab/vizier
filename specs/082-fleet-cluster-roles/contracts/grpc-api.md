# Contract: the gRPC gateway

Package `vizier.v1`. Sources in `crates/vizier-schema/proto/vizier/v1/`; compiled by `crates/vizier-grpc/build.rs` with `protox` + `tonic-build`. Feature `gateway-grpc` on the binary, in the default build.

## Services

```proto
syntax = "proto3";
package vizier.v1;

// Every REST operation, through the same dispatcher the desktop app uses.
service Api {
  rpc Call(ApiRequest) returns (ApiResponse);
}

message ApiRequest {
  string method = 1;            // GET, POST, PUT, PATCH, DELETE
  string path = 2;              // as under /api/v1, e.g. "/agents/alpha"
  map<string, string> query = 3;
  bytes json_body = 4;          // empty for none
}

message ApiResponse {
  uint32 status = 1;            // the HTTP status the REST API would return
  bytes json_body = 2;          // the same JSON envelope as REST
}

// A conversation topic, both ways at once: the TopicConnection of the WebSocket API.
service Chat {
  rpc Stream(stream ChatClientFrame) returns (stream ChatServerFrame);
}

message ChatClientFrame {
  oneof frame {
    OpenTopic open = 1;         // agent_id, channel_id, topic_id; must come first
    SendMessage send = 2;       // content and attachment ids
    Abort abort = 3;
    ClientToolDeclare declare = 4;
    ClientToolAnswer answer = 5;
  }
}

message ChatServerFrame {
  oneof frame {
    bytes response_json = 1;    // a VizierResponse, as the WebSocket sends it
    bytes session_event_json = 2;
    ClientToolCall client_call = 3;
    Error error = 4;
  }
}
```

Plus `grpc.health.v1.Health` (serving when the bus and storage are reachable) and server reflection.

Frame payloads stay JSON inside the proto for v1 so they cannot drift from the WebSocket's; typed frames can be added as new `oneof` arms without breaking clients.

## Authentication

| `fleet.grpc.auth` | Behaviour |
|---|---|
| `required` (default) | `authorization: Bearer <JWT or API key>` metadata on every call or stream open; resolved as `require_auth` does, with role and permissions re-read per call so revocation applies on the next call. Missing or invalid → `UNAUTHENTICATED`. A `Desktop` principal is never accepted. |
| `none` | every call runs as `fleet.grpc.act_as`; startup refuses a non-loopback `listen` unless `allow_unauthenticated_network: true`. |

## Status mapping

`Api.Call` returns gRPC `OK` with the REST status and envelope in the body (parity with REST). Failures of the call itself, and every `Chat` error, map `ServiceError` one to one:

| ServiceError | gRPC code |
|---|---|
| `Unauthorized` | `UNAUTHENTICATED` |
| `Forbidden`, `MissingPermission` | `PERMISSION_DENIED` |
| `NotFound` | `NOT_FOUND` |
| `Invalid` | `INVALID_ARGUMENT` |
| `Conflict` | `ALREADY_EXISTS` |
| `Gone` | `NOT_FOUND` |
| `Unprocessable` (incl. `capability_unavailable`) | `FAILED_PRECONDITION` |
| `TooLarge` | `RESOURCE_EXHAUSTED` |
| `RateLimited` | `RESOURCE_EXHAUSTED` |
| `Unavailable` | `UNAVAILABLE` |
| `Internal` | `INTERNAL` |

The error's JSON envelope (`status`, `message`, `code`, `data`) is attached as binary metadata `vizier-error-bin`.

## Conformance

`crates/vizier-http/tests/conformance/` gains a gRPC mode: every vector is also sent as `Api.Call` and its status and envelope compared with the recorded baseline; `pending.txt` rules apply. Chat vectors run through `Chat.Stream` and compare frames with the WebSocket's.
