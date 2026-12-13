# Implementation Plan: Fleet cluster roles

**Branch**: `082-fleet-cluster-roles` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/082-fleet-cluster-roles/spec.md` (Fleet epic #159: #165, #166, #167, #168, #169, #170, #171, #173; #172 excluded)

## Summary

Turn the Fleet role skeletons into working roles over a real network bus. The engine already runs only the subsystems of the selected roles, gates the scheduler and readers, and sends every agent request, command and session event over a `vizier_schema::Bus`; the bus is just always in-process today. So the plan is mostly wiring: inject a bus into the runtime, add a NATS backend (`vizier-bus-nats`), put lease-backed gates and placement in `vizier-fleet`, replace the remaining one-process assumptions (reader state, client-tool routing, skills on disk, the unconditional control claim), add a typed gRPC API (`vizier-grpc`) with one rpc per REST operation, its proto generated from the OpenAPI document and its handlers calling `core::service` like the REST handlers, validate cluster configuration at startup, and report the build's capabilities so the WebUI hides what the build lacks. Single node and the desktop app keep the in-process bus and behave exactly as today.

## Technical Context

**Language/Version**: Rust 2024 edition (workspace toolchain); TypeScript/React for the WebUI part.

**Primary Dependencies**: existing (`tokio`, `axum`, `serde`, `tracing`, OpenTelemetry); new: `async-nats` (in `vizier-bus-nats` only), `tonic` + `prost` + `pbjson` + `protox` + `tonic-health` + `tonic-reflection` (in `vizier-grpc` only). Core gains none (the `policy` job enforces it).

**Storage**: PostgreSQL + S3 required for every role other than `all` (#157); SQLite + local files stay the single-node default. NATS KV buckets `vizier_leases` and `vizier_state` hold leases and small shared state, never durable data.

**Testing**: `cargo test` per crate; `vizier-schema` conformance suite against the in-process and NATS backends; role tests alone in `vizier-fleet/tests/` with `Harness` and `ScriptedPeer`; two-runtime tests over one in-process bus for cross-node paths; the HTTP conformance harness extended to the bus-backed path and to every rpc (matched by operation id); a proto-in-sync test against the OpenAPI document; a round-trip test per generated message; WebUI vitest for `useCapability` and each gated area. End-to-end: dummyplug agent steps in [quickstart.md](quickstart.md), on a single node and on the docker-compose cluster.

**Target Platform**: Linux servers (containers) for cluster roles; every existing target keeps building (musl included: `async-nats` uses rustls, `protox` needs no `protoc`).

**Project Type**: Rust workspace (library engine + binary + web gateway) with an embedded React WebUI.

**Performance Goals**: a turn's first frame reaches a gateway on another node within 50 ms of the worker producing it on a LAN; token deltas batched at ~75 ms for remote subscribers; lease failover within TTL (15 s default) + 10 s.

**Constraints**: at-most-once bus, durability in the database; payload ≤ 1 MiB (blobs carry the rest); no credential in config, CLI args, logs or errors; a node never acts on a lease it cannot renew; NATS server ≥ 2.11 (per-key TTL).

**Scale/Scope**: MVP cluster of a few gateways, up to ~8 workers, one or two channels nodes, two control nodes, a 3-node NATS cluster; hundreds of agents.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design: still passing.*

| Principle / gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | Two new crates exist only to keep `async-nats` and `tonic` out of core (an epic rule the `policy` job enforces). No new trait without two implementations: `SkillSource` (disk, blob), bus backends (in-process, NATS), gates (always-yes, lease-backed). The gRPC proto is generated from the OpenAPI document (one source for both APIs) rather than hand-written (R12). |
| II. Trait-based extensibility | Pass | Bus backends registered in a factory table (`BusKinds`), not matched on a kind string in callers; gates and placement behind `Gate`/`Placement`; capability refusal reads each integration kind's declared requirement, never branches on kind ids. |
| III. Self-contained default | Pass | NATS, PostgreSQL and S3 are needed only when a role other than `all` is chosen; `vizier run` with no config is unchanged. The bus defaults to in-process. |
| IV. Portability | Pass | rustls everywhere; `protox` instead of `protoc`; no OS-specific code. `cross build` checked for the new crates in CI. |
| V. Unified errors & observability | Pass | `BusError` → `VizierError` through the existing `From`; `ServiceError` for refusals; `tracing` only; trace context across the bus. |
| Optional capabilities behind flags | Pass | `bus-nats`, `gateway-grpc` (both in the default build) and the existing `role-*`; a flag never changes API shape (the capabilities endpoint lists names, its fields are fixed). |
| Roles independent | Pass | Each role built from `Bus` + config + storage traits; role tests run alone; the `policy` job keeps role modules from importing each other. |
| Verify what a change touches | Pass | New `changes` entries and a NATS job (R19). |
| Design before UI code | Pass (no mockup) | #173 only hides existing controls; no new visual. If the audit finds a hidden area that leaves an empty region needing explanation, that region gets a mockup before code. |
| E2E through dummyplug | Pass | quickstart.md scripts single-node and cluster checks with dummyplug agents. |
| Comments carry the why / lint hygiene | Pass | Applies to all code; no workspace `cargo fmt`. |
| Compatibility code tracked in #82 | Pass | The one-time skill upload to the blob store and the moved capabilities route (public now; old clients unaffected) get checklist entries. |

## Project Structure

### Documentation (this feature)

```text
specs/082-fleet-cluster-roles/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── bus-subjects-and-keys.md     # every subject, KV key and lease; the filled role contracts
│   ├── nats-backend.md              # how the bus contract maps onto NATS core + KV
│   ├── fleet-config.md              # the `fleet:` config section, env vars, validation errors
│   ├── grpc-api.md                  # services, auth, status mapping (+ proto sketch)
│   └── capabilities-api.md          # GET /api/v1/utils/capabilities, capability names, refusal
├── checklists/requirements.md
└── tasks.md                         # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── vizier-schema/
│   ├── src/state.rs                 # + put_ttl (expiry), conformance rule for it
│   ├── src/inprocess.rs             # put_ttl timers
│   ├── src/conformance.rs           # + expiry, lease-watch-expired, no-responders cases
│   ├── src/version.rs               # FLEET_PROTOCOL
│   ├── src/contracts/*.rs           # control, channels, gateway-grpc filled in; worker/gateway updated
│   └── proto/vizier/v1/            # generated from OpenAPI, checked in: one .proto per tag + field-numbers.lock
├── vizier-bus-nats/                 # NEW: async-nats Messaging, Leases (KV), SharedState (KV)
│   ├── src/{lib,messaging,leases,state,connect}.rs
│   └── tests/conformance_nats.rs    # runs vizier-schema's suite when NATS_URL is set
├── vizier-core/
│   ├── src/runtime.rs               # RuntimeOptions.bus, key_policy; Gate::may_run_for; control claim on lease
│   ├── src/transport/mod.rs         # VizierTransport::with_bus; trace context in headers
│   ├── src/transport/events.rs      # delta batching for remote subscribers
│   ├── src/channels/connections.rs  # per-integration gate; reader state to SharedState (TTL)
│   ├── src/agents/client/           # client calls addressed to gateway.{node}.client
│   ├── src/skill/{source.rs,scopes.rs,install.rs}   # SkillSource: DiskSkills / BlobSkills
│   ├── src/build.rs                 # NEW: FEATURES registry (BuildCapabilities)
│   ├── src/service/                 # capability refusal on agent/integration/provider writes
│   ├── src/service/error.rs         # ServiceError::capability_unavailable
│   ├── src/service/**               # receives handler logic shared by REST and gRPC
│   └── src/encryption/key.rs        # KeyPolicy::External
├── vizier-fleet/
│   ├── src/lease.rs                 # NEW: LeaseKeeper (renew loop, safety window, AtomicBool)
│   ├── src/gates.rs                 # NEW: LeaderGate, ReaderGate
│   ├── src/nodes.rs                 # NEW: heartbeat writer, node registry reader
│   ├── src/placement.rs             # NEW: least-loaded placement, join/leave rebalance
│   ├── src/cluster.rs               # NEW: cluster.version / capability checks
│   ├── src/validate.rs              # NEW: startup validation (ConfigProblem list)
│   ├── src/{control,worker,channels,gateway_http,gateway_grpc}.rs   # real roles
│   └── tests/{control,worker,channels,gateway_http,two_nodes}.rs
├── vizier-grpc/                     # NEW: typed tonic server over core::service
│   ├── build.rs                     # protox + tonic-build + pbjson-build from vizier-schema/proto
│   ├── src/{lib,auth,status,convert,server}.rs
│   ├── src/services/<tag>.rs        # one handler per rpc, calling core::service
│   ├── src/streams/{chat,inbox,blobs,memory_import}.rs
│   └── tests/{proto_in_sync,round_trip,every_operation_served}.rs
├── vizier-http/
│   ├── src/lib.rs                   # pub fn openapi(); tag + unique operation_id on every path
│   ├── src/api/v1/**                # handler logic beyond parse/call/wrap moved into core::service
│   ├── src/api/v1/utils.rs          # capabilities extended and public
│   ├── src/topic.rs                 # client-tool routing via gateway.{node}.client
│   └── tests/conformance/           # + bus-backed mode, + gRPC mode
└── vizier/
    ├── Cargo.toml                   # features bus-nats, gateway-grpc
    ├── src/cli/run.rs               # pending() arms removed; validation before start
    ├── src/cli/server.rs            # bus from BusKinds; role objects started; gRPC server
    ├── src/cli/fleet.rs             # NEW: `vizier fleet nats-permissions`
    └── src/cli/agent.rs             # agent ps: nodes, leases, placement, readers

webui/app/
├── stores/capabilities.ts           # features, has(); useCapability
├── api/schema.d.ts                  # regenerated
└── (audited screens)                # agent form, integrations, provider settings, telemetry

deploy/fleet/docker-compose.yml      # NEW: gateway, worker, channels, control×2, NATS×3, Postgres, MinIO
docs/src/fleet/                      # guide.md (new), bus-contract.md, ownership-and-recovery.md, grpc.md (new)
docs/src/configuration/build-flavours.md   # capability names, role flags, lean builds
.github/workflows/ci.yml             # changes entries, bus-nats job, policy rule
```

**Structure Decision**: two new crates (`vizier-bus-nats`, `vizier-grpc`) beside the existing five, exactly as the epic's "where the code lives" table; role logic in `vizier-fleet`; core receives only the seams listed above.

## Delivery

Stacked PRs, each green on its own (R20):

1. **Core seams** — bus injection, `Gate::may_run_for`, `SharedState::put_ttl` (+ in-process, conformance), `KeyPolicy`, `FLEET_PROTOCOL`, build registry. No behaviour change on a single node.
2. **NATS backend (#165)** — `vizier-bus-nats`, `BusKinds` in the binary, `fleet.bus` config, CI job, permission templates.
3. **Control + worker (#166, #168)** — lease keeper, leader gate, node registry, placement, worker driving `AgentHost`, control claim on lease, skills to blob store, client-tool addressing.
4. **HTTP gateway (#169)** — gateway role, remaining local reads moved, conformance in bus-backed mode.
5. **Channels (#167)** — reader gate, reader state in shared state, command sync by holder.
6. **Configuration and operations (#171)** — validation, version/capability checks, `agent ps`, telemetry, guide, compose example.
7. **gRPC gateway (#170)**, in four PRs:
   - 7a. OpenAPI hygiene: a tag and a unique operation id on all 203 paths; `vizier_http::openapi()`; the audit of REST handlers doing more than parse/call/wrap, and that logic moved into `core::service`. No behaviour change (REST conformance unchanged).
   - 7b. The generator and the crate: proto rendering, `field-numbers.lock`, in-sync and round-trip tests, `vizier-grpc` skeleton, auth, error mapping, health, reflection, the role wiring and `Chat.Stream` / `Inbox.Stream`.
   - 7c. Unary rpcs for every tag, each with its conformance vectors passing over gRPC.
   - 7d. Byte streams and memory import; the every-operation-served test turns on; docs and a client example.
8. **Capabilities (#173)** — independent after PR 1: endpoint, refusal, WebUI gating, docs.

Each PR removes its role's arm from `vizier_fleet::pending` and fills its bus contract file.

## Risks

- **NATS ≥ 2.11 per-key TTL** is a hard requirement; the backend checks the server version at connect and refuses with the version named.
- **Fencing across clocks**: ownership never depends on comparing node clocks (KV TTL is server-side, tokens are revisions).
- **The OpenAPI document is incomplete in places** (untyped bodies, missing schemas): the generator refuses to map an operation without a typed request and response, so 7a also fills those gaps; this is the largest unknown in the gRPC work.
- **Proto stability**: field numbers are pinned by the lock file, but renaming a REST field is now a breaking gRPC change; the proto-in-sync diff makes it visible in review.
- **Skills migration**: the one-time upload must be idempotent and never block startup.

## Complexity Tracking

No constitution violations to justify.
