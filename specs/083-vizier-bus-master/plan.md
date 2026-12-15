# Implementation Plan: Vizier bus, master role and draining

**Branch**: `083-vizier-bus-master` | **Date**: 2026-12-14 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/083-vizier-bus-master/spec.md`

## Summary

Add a third backend of the Fleet bus contract, served by vizier itself. The `bus` role holds the existing in-process bus and serves it over TCP (optionally TLS) to other nodes. A new client backend, kind `vizier`, forwards every trait call to it, so all bus semantics stay those of the reference backend (R1, R2). A shared token from the environment authenticates nodes (R3). `master` is a binary-level role alias for gateway-http, gateway-grpc, channels, control and bus, and a node that runs the bus uses it in-process (R7, R8).

Two restart hazards found in the 082 code are fixed so an empty bus is survivable: lease tokens seeded from the clock (R4) and first placement epochs taken from the leader's token (R5). The client keeps subscriptions and watches alive across reconnects and resynchronises state watches by snapshot (R6).

Planned agent moves drain. The old worker keeps the lease, stops starting turns, lets running turns finish under `fleet.drain_deadline`, then releases. Graceful shutdown marks the node draining so the leader re-places its agents, and rebalancing moves idle agents first (R9, R10). Single node and the desktop app are unchanged.

## Technical Context

**Language/Version**: Rust 2024 edition (workspace toolchain). No WebUI change.

**Primary Dependencies**: no new third-party crate in the tree. The new crate uses `tokio`, `tokio-util` (codec), `tokio-rustls`/`rustls` (already the TLS stack), `postcard` (already transitive; becomes a workspace dependency), `serde`, `async-trait`, `tracing`, `uuid`.

**Storage**: unchanged (PostgreSQL + S3 for cluster roles). The bus holds no durable state.

**Testing**: `cargo test` per crate. The `vizier-schema` conformance suite runs against the vizier bus over `tokio::io::duplex` on a paused clock (fast, deterministic) and over TCP + TLS on the real clock (`VIZIER_BUS_SLOW_TESTS`). Protocol, auth, reconnect and snapshot unit tests; `vizier-fleet` tests for drain outcomes, idle-first rebalancing and the epoch floor; `two_nodes` on the vizier bus. End-to-end: dummyplug steps in [quickstart.md](quickstart.md) on a master + workers compose file.

**Target Platform**: Linux servers and containers for cluster nodes; every existing target keeps building (rustls/aws-lc-rs as today; musl unaffected).

**Project Type**: Rust workspace (engine library + binary + gateways).

**Performance Goals**: first frame to a person within 50 ms of a worker producing it on a LAN (SC-003, same as NATS). One master with 8 workers and several hundred agents shows no lag under chat load (SC-004). Failover after a master restart within TTL + 10 s (SC-005).

**Constraints**: at-most-once, payload ≤ 1 MiB, frames ≤ 4 MiB; no secret in config, args, logs or errors; a node never acts on a lease it cannot renew; the bus-only node needs no database, blob store or encryption key; draining never changes the agent's owner or fence before release.

**Scale/Scope**: target is the spec 082 MVP scale (up to about 8 workers, hundreds of agents) on one bus process; beyond that or for HA, NATS.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design: still passing.*

| Principle / gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | One new crate, to keep listeners and TLS servers out of core and roles, the same reason `vizier-bus-nats` exists. No new third-party crate: codec, TLS and postcard are already in the tree. No new trait: the backend implements the existing three. The connection watch on `Bus` has two real implementations (vizier, NATS). |
| II. Trait-based extensibility | Pass | The new backend is registered in `BusKinds` like NATS; nothing branches on the kind outside that table. Drain lives in the worker and `AgentHost`, independent of the bus kind. |
| III. Self-contained default | Pass, strengthened | `vizier run` with no config is unchanged. A cluster no longer needs a message broker; PostgreSQL + S3 remain opt-in, as before. |
| IV. Portability | Pass | rustls only; no OS-specific code; TCP via tokio. |
| V. Unified errors & observability | Pass | `BusError` through the existing `From`; validation codes as `ConfigProblem`; `tracing` only; drain outcomes and connection state as metrics. |
| Optional capabilities behind flags | **Needs amendment** | The rule names `bus-nats` explicitly; the new `bus-vizier` needs the family `bus-*`. Amended in this change (R12: 2.5.0 → 2.6.0, sync report, CLAUDE.md, build-flavours.md). `role-bus` fits `role-*`. Neither flag changes an API shape. |
| Roles independent | Pass | The bus server is a binary-level role over the `vizier-schema` contract only; worker drain uses `AgentHost` and the bus traits; each flag is built alone in CI. |
| Verify what a change touches | Pass | `changes` entries for the new crate and flags, `full` and `role-all` updated (policy job), a conformance job for the vizier bus (no service container needed). |
| Design before UI code | Pass (no mockup) | No WebUI change: drain and connection status are shown in `vizier agent ps` and the health API only. |
| E2E through dummyplug | Pass | quickstart.md scripts every story with dummyplug agents on the compose cluster. |
| Comments carry the why / lint hygiene | Pass | Applies to all code; no workspace `cargo fmt`. |
| Compatibility code tracked in #82 | Pass, none added | `FLEET_PROTOCOL` 2 refuses mixed clusters rather than shimming; `draining` defaults to false via serde default, which is a field default, not a compatibility path. |

## Project Structure

### Documentation (this feature)

```text
specs/083-vizier-bus-master/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── vizier-bus-protocol.md   # frames, handshake, reconnection, server rules
│   └── fleet-config.md          # bus_server, drain_deadline, roles, env, validation codes
├── checklists/requirements.md
└── tasks.md                     # /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── vizier-schema/
│   ├── src/inprocess.rs, inprocess_leases.rs   # with_token_floor; snapshot(prefix) for the server
│   ├── src/messaging.rs                         # SubscriptionSender::add_lagged (remote lag)
│   ├── src/bus.rs                               # optional connection watch (Connected/Disconnected, since)
│   └── src/version.rs                           # FLEET_PROTOCOL = 2
├── vizier-bus-vizier/                           # NEW
│   ├── src/lib.rs
│   ├── src/frame.rs                             # Frame enum, LeaseWire, codec
│   ├── src/token.rs                             # env/file loading, constant-time compare
│   ├── src/client/{mod,conn,messaging,leases,state,resync}.rs
│   ├── src/server/{mod,conn,listen}.rs
│   └── tests/{conformance,conformance_tls,auth,reconnect,restart}.rs + tests/fixtures/
├── vizier-bus-nats/src/connect.rs               # reports its connection watch
├── vizier-core/
│   ├── src/config/fleet.rs                      # bus_server, drain_deadline
│   ├── src/agents/mod.rs                        # AgentHost::drain; HostRequest::Drain
│   └── src/agents/process.rs                    # draining gate on claiming queued turns
├── vizier-fleet/
│   ├── src/worker.rs                            # moved vs gone; drain in `own`; graceful shutdown drains
│   ├── src/nodes.rs                             # NodeRecord.draining; registry treats it as non-target
│   ├── src/placement.rs                         # epoch floor input; busy set, idle-first moves
│   ├── src/control.rs                           # passes leader token as floor; computes busy set on rebalance
│   ├── src/drain.rs                             # NEW: drain record keys, encode/decode
│   ├── src/validate.rs                          # new ConfigProblem codes
│   ├── src/view.rs                              # draining + connection in `agent ps`
│   └── tests/{drain,two_nodes}.rs
└── vizier/
    ├── Cargo.toml                               # bus-vizier, role-bus (in role-all, default)
    ├── src/cli/roles.rs                         # NEW: NodeRoles parser (master, bus)
    ├── src/cli/run.rs                           # NodeRoles, checks, help text
    ├── src/cli/bus.rs                           # kind `vizier`; local bus when the node runs it
    └── src/cli/server.rs                        # bus-only path; start listener; shutdown order

deploy/fleet/compose.master.yml                  # NEW: master + 2 workers + postgres + s3
docs/src/fleet/guide.md                          # master-and-workers section, choosing a bus, drain
docs/src/fleet/bus-contract.md                   # backends table gains vizier
docs/src/configuration/build-flavours.md         # bus-vizier, role-bus, master
.specify/memory/constitution.md                  # bus-* flag family (2.6.0)
CLAUDE.md                                        # workspace table row; flags list
.github/workflows/ci.yml                         # changes, full, role-all, vizier-bus job
```

**Structure Decision**: one new crate beside `vizier-bus-nats`, mirroring it; role-set names stay in the binary; drain and restart fixes go where the behaviour already lives (`vizier-fleet`, `AgentHost`).

## Delivery

Stacked PRs, each green on its own:

1. **Restart safety + seams**: token floor and snapshot in `InProcess`, `add_lagged`, the connection watch on `Bus` (in-process + NATS), the epoch floor in placement, `FLEET_PROTOCOL` 2. No behaviour change on NATS beyond first epochs.
2. **vizier bus crate**: frames, server, client, auth, reconnect + resync, both conformance runs, restart test.
3. **Binary**: `bus-vizier` kind, `role-bus`, `NodeRoles` with `master`, bus-only path, local-bus wiring, validation codes, `agent ps` connection line, constitution amendment, CI entries, compose file.
4. **Draining**: `AgentHost::drain`, process gate, worker moved/gone split, graceful shutdown via `draining` node records, drain records, idle-first rebalancing, `fleet.drain_deadline`, tests. Works on every bus kind.
5. **Docs**: guide sections, bus-contract backends, build flavours; quickstart run on the compose cluster.

PR 4 depends only on PR 1 and can be built in parallel with PRs 2 and 3.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Constitution flag rule names `bus-nats` only | a second bus backend needs its own optional flag | putting the vizier bus under `bus-nats` or making it unconditional would either mislabel it or force the listener code into every build |
