# vizier-grpc

Vizier's typed gRPC API (vizier-lab/vizier#170): the gRPC gateway role's server.

- One rpc per REST operation, grouped by OpenAPI tag, with typed request, reply and stream
  messages.
- The `.proto` files are generated from the REST API's OpenAPI document and checked in under
  `crates/vizier-schema/proto/`; field numbers are kept stable by a lock file.
- Each handler calls the same `vizier_core::service` function as its REST handler, so the two
  APIs cannot drift.
- Compiled with `protox` (no `protoc` needed), `tonic` and `pbjson`.

This crate is the only one in the workspace that depends on `tonic` and `prost`; the engine never
does.

**Status:** a skeleton. The crate builds with its dependencies declared; the generator, the
server and the services arrive next.
