---
description: "Task list for Fleet cluster roles"
---

# Tasks: Fleet cluster roles

**Input**: Design documents from `specs/082-fleet-cluster-roles/`
**Prerequisites**: plan.md, spec.md, research.md (R1–R20), data-model.md, contracts/, quickstart.md

**Tests**: Included. The spec requires every role to pass its own tests alone (FR-080, SC-002), the NATS backend to pass the conformance suite (FR-001, SC-003), and conformance parity across REST, the bus-backed gateway and gRPC (FR-044, FR-051, SC-008). Write each story's tests first and see them fail.

**Organization**: by user story (spec.md). Delivery PRs from plan.md map onto phases: PR 1 = Phase 2 (core part), PR 2 = Phase 2 (NATS part), PR 3 = US1 + US2 + US3, PR 4 = US1 gateway tasks, PR 5 = US4, PR 6 = US5, PR 7a–7d = US7, PR 8 = US6.

**Rules that apply to every task**: no `cargo fmt` on the workspace (format only what you wrote); no `Utc::now` in new code; `crate::Result`/`VizierError`, `tracing` only; comments explain why and cite no task or spec ids; core never reads `$VIZIER_*` to decide, and never depends on `async-nats` or `tonic`; a role never imports another role's module.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US7 from spec.md

---

## Phase 1: Setup

**Purpose**: new crates, flags and CI wiring that later phases build on.

- [x] T001 Run `just checkout 082-fleet-cluster-roles` so the branch exists in the `landing` and `dummyplug` submodules too (constitution: matching branches); first commit or stash the submodules' own pending changes with the user's agreement
- [x] T002 Create crate `crates/vizier-bus-nats/` (`Cargo.toml` with `async-nats` using rustls, `vizier-schema`, `tokio`, `serde_json`; `src/lib.rs` empty module tree `connect`, `messaging`, `leases`, `state`; `README.md`) and add it to the root `Cargo.toml` workspace members and `[workspace.dependencies]` with `async-nats` pinned there
- [x] T003 [P] Create crate `crates/vizier-grpc/` (`Cargo.toml` with `tonic`, `prost`, `pbjson`, `pbjson-types`, `tonic-health`, `tonic-reflection`, `vizier-core`, `vizier-http`, `vizier-schema`; build-deps `protox`, `tonic-build`, `pbjson-build`; empty `build.rs` and `src/lib.rs`; `README.md`) and register it in the root `Cargo.toml`
- [x] T004 Add binary features in `crates/vizier/Cargo.toml`: `bus-nats = ["dep:vizier-bus-nats"]`, `gateway-grpc = ["dep:vizier-grpc", "role-gateway-grpc"]`; make both part of `default`; keep `role-all` unchanged
- [x] T005 [P] Add `changes` entries for `bus-nats`, `gateway-grpc`, `crates/vizier-bus-nats/**`, `crates/vizier-grpc/**` and `crates/vizier-schema/proto/**`, add both flags to `full`, and add a `policy` step failing when `cargo tree -p vizier-core -e normal` contains `async-nats` or `tonic`, in `.github/workflows/ci.yml`
- [x] T006 [P] Add a `bus-nats` CI job in `.github/workflows/ci.yml` that runs a `nats:2.11` service with JetStream (`-js`) and `max_payload` 2 MiB, sets `NATS_URL`, and runs `cargo test -p vizier-bus-nats`; path-filtered on the bus crates and `vizier-schema`

**Checkpoint**: workspace builds with the two empty crates; CI knows the new flags.

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: the seams every role needs (plan PR 1) and the NATS backend (plan PR 2). No single-node behaviour change.

### Core seams (PR 1)

- [x] T007 Add `put_ttl(&self, key, value, ttl) -> Result<Revision, BusError>` to `SharedState` in `crates/vizier-schema/src/state.rs` and document it as rule 15 in the module docs and in `docs/src/fleet/bus-contract.md`
- [x] T008 Implement `put_ttl` in the in-process backend in `crates/vizier-schema/src/inprocess.rs`: a timer per key (cancelled by any later write) that deletes the key and emits `StateEvent::Delete`; a plain `put` clears the expiry
- [x] T009 [P] Add conformance cases for `put_ttl` (expires and emits `Delete`; rewrite extends; plain `put` clears expiry), lease watch emitting `Expired`, and request `NoResponders`, in `crates/vizier-schema/src/conformance.rs`, and run them from `crates/vizier-schema/tests/conformance_inprocess.rs` with a paused clock
- [x] T010 [P] Add `pub const FLEET_PROTOCOL: u32 = 1;` with a doc comment on when to raise it, in new `crates/vizier-schema/src/version.rs`, exported from `crates/vizier-schema/src/lib.rs`
- [x] T011 Add `bus: Option<vizier_schema::Bus>` to `RuntimeOptions` (Debug shows `in-process` or `from the host`) in `crates/vizier-core/src/runtime.rs`, and thread it through `VizierDependencies::with_kinds` in `crates/vizier-core/src/dependencies.rs`
- [x] T012 Add `VizierTransport::with_bus(bus: Bus, storage: VizierStorage) -> Self` (durable, journaled, using the given bus instead of `InProcess::new().bus()`) in `crates/vizier-core/src/transport/mod.rs`; `dependencies.rs` uses it when a bus was given and `durable` otherwise
- [x] T013 Add `GateKey` (`Reader(String)`) and `fn may_run_for(&self, key: &GateKey) -> bool { self.may_run() }` to `Gate` in `crates/vizier-core/src/runtime.rs`, re-exported beside `Gate`
- [x] T014 Make `ChannelConnections::reconcile` ask `gate.may_run_for(&GateKey::Reader(integration_id))` per integration instead of one `may_run()` in `crates/vizier-core/src/channels/connections.rs`; a closed key stops that integration's reader only; existing tests keep passing with `AlwaysYes`
- [x] T015 Add `KeyPolicy { Generate (default), External }` to `crates/vizier-core/src/encryption/key.rs`; under `External`, `load_or_generate` refuses to generate or read `{workspace}/.runtime/encryption.key` and fails with a message naming both env variables; add `key_policy: KeyPolicy` to `RuntimeOptions` and pass it into `VizierDependencies` in `crates/vizier-core/src/dependencies.rs`
- [x] T016 [P] Unit tests for `KeyPolicy::External` (no key → error naming `VIZIER_ENCRYPTION_KEY`; a generated file on disk is ignored, not used) in `crates/vizier-core/src/encryption/key.rs`
- [x] T017 Move the control-scope claim in `VizierRuntime::start` (`crates/vizier-core/src/runtime.rs`) behind a new optional `RuntimeOptions.control_claim: Option<Arc<dyn ControlClaim>>` hook: `None` keeps today's immediate `claim(Scope::Control, "local", None)` + `recover_control`; a host-supplied claim is called by the host when it becomes leader, with its lease token
- [x] T018 Add `RuntimeOptions.node_id: Option<String>` (default `"local"`), replace the `SINGLE_NODE` constant's uses with it in `crates/vizier-core/src/runtime.rs`, and pass it to `AgentHost::with_node` and to fence claims so `owner_node` records the real node in a cluster
- [x] T019 Allow `VizierRuntime::start` with the `Worker` role to start with an explicit empty held set (`RuntimeOptions.placement: Option<Arc<dyn Placement>>`, default `SingleNodePlacement`) and expose the running `AgentHost` handle so a host can call `take`/`release` later, in `crates/vizier-core/src/runtime.rs` and `crates/vizier-core/src/agents/mod.rs`
- [x] T020 [P] Tests in `crates/vizier-core/src/runtime.rs` (or its test module): default options behave exactly as before (control claimed as `local`, every agent held); with `placement` returning nothing and `node_id = "w1"`, the worker holds no agent and `take` later starts one with `owner_node = "w1"`

### NATS backend (PR 2, #165)

- [x] T021 Implement connection setup in `crates/vizier-bus-nats/src/connect.rs`: `NatsConfig {urls, tls, replicas}` + `NatsCredentials` read by the caller from env (`VIZIER_NATS_CREDS`, `VIZIER_NATS_TOKEN`, `VIZIER_NATS_USER`/`VIZIER_NATS_PASSWORD`); client name `vizier/{version} {node} {roles}`; refuse a server older than 2.11 or with `max_payload` < 2 MiB, naming the value; log the URL with userinfo stripped; create-or-bind KV buckets `vizier_leases` (per-key TTL allowed, history 1) and `vizier_state` with the configured replicas; return a `vizier_schema::Bus` advertising all capabilities
- [x] T022 [P] Implement `Messaging` in `crates/vizier-bus-nats/src/messaging.rs` per contracts/nats-backend.md: JSON `Envelope` payload, `Vizier-V`/`Vizier-Kind`/`traceparent`/`tracestate` headers, size check before send, request with our timeout mapping NATS no-responders to `NoResponders` and elapsed to `Timeout`, subscriptions fed into `Subscription::channel(SUBSCRIPTION_DEPTH)` via `SubscriptionSender::deliver`
- [x] T023 [P] Implement `Leases` in `crates/vizier-bus-nats/src/leases.rs`: `acquire` = KV create with per-key TTL (`LeaseHeld` if present; token = revision); `renew` = update with expected revision and fresh TTL (`LeaseLost` on mismatch/missing); `release` = delete with expected revision (mismatch ignored); `watch` maps create/TTL-purge/delete to `Acquired`/`Expired`/`Released`; keep the moving revision inside the lease handle, separate from the fixed token
- [x] T024 [P] Implement `SharedState` in `crates/vizier-bus-nats/src/state.rs`: get/put/put_ttl/cas (create for `None`, update with expected revision otherwise, `Conflict` on mismatch)/delete/watch(prefix), keys encoded so any `SharedState` key round-trips
- [x] T025 Add `crates/vizier-bus-nats/tests/conformance_nats.rs` running `vizier_schema::conformance` against `NATS_URL` (skips with a printed reason when unset)
- [x] T026 Add `FleetConfig` (`node_id`, `bus {kind, url, replicas, tls}`, `leases {leader_ttl, agent_ttl, reader_ttl}`, `grpc {listen, auth, act_as, allow_unauthenticated_network, tls}`) as plain data in new `crates/vizier-core/src/config/fleet.rs`, `fleet: Option<FleetConfig>` on `VizierConfig` in `crates/vizier-core/src/config/mod.rs`, with defaults from contracts/fleet-config.md and a parse test
- [x] T027 Add `BusKinds::builtin()` (a table of `(kind, connect fn)`: `in-process` always, `nats` with `bus-nats`) in new `crates/vizier/src/cli/bus.rs`; build the bus from `config.fleet.bus` (reading NATS credentials from env here, never from config) and pass it as `RuntimeOptions.bus` in `crates/vizier/src/cli/server.rs`; an unknown kind fails listing the kinds this build has

### Fleet building blocks (used by every role)

- [x] T028 Implement `LeaseKeeper` in new `crates/vizier-fleet/src/lease.rs`: competes for one lease name, renews every `ttl/3`, exposes `held() -> Option<FencingToken>` backed by atomics and a `watch` channel of `Held(token)`/`Lost`; declares the lease lost on `LeaseLost` or when `ttl − ttl/4` passes since the last successful renew; never reports held while unsure; releases on drop
- [x] T029 [P] Tests for `LeaseKeeper` with a paused clock on the in-process bus in `crates/vizier-fleet/tests/lease.rs`: acquire, renew, loss on renew failure, loss by safety window when renews stall, a second keeper acquires only after expiry, token strictly increases
- [x] T030 Implement the node heartbeat in new `crates/vizier-fleet/src/nodes.rs`: `NodeRecord` (data-model.md) written with `put_ttl` 15 s every 5 s, deleted on shutdown; `NodeRegistry` watching the `node.` prefix with `live()` and join/leave events
- [x] T031 [P] Tests for heartbeat and registry (join seen, leave seen after TTL, graceful delete seen at once) in `crates/vizier-fleet/tests/nodes.rs`
- [x] T032 Implement `LeaderGate` (a `Gate` reading a `LeaseKeeper` on `lease.leader`) in new `crates/vizier-fleet/src/gates.rs`
- [x] T033 Fill `crates/vizier-schema/src/contracts/control.rs`, `channels.rs`, `gateway_grpc.rs` and update `worker.rs`, `gateway_http.rs` to the table in contracts/bus-subjects-and-keys.md; keep `RoleContract::validate` tests passing

**Checkpoint**: single node unchanged (`cargo test --workspace` green); NATS backend passes conformance in CI; lease keeper and node registry tested.

---

## Phase 3: User Story 1 — An operator runs vizier as a cluster (P1) 🎯 MVP

**Goal**: gateways, workers and a control node from one binary; a turn sent through any gateway runs on the agent's owner and streams to every page on the conversation, on any gateway.

**Independent Test**: two gateways, two workers, one control on one bus with a dummyplug agent; a message sent via gateway A shows in a tab on gateway B; saved once (quickstart §2).

### Tests for User Story 1

- [x] T034 [P] [US1] Role test: control alone with scripted workers sending heartbeats assigns each new agent to the least-loaded worker by writing `placement.agent.{id}` in `crates/vizier-fleet/tests/control.rs`
- [x] T035 [P] [US1] Role test: worker alone, given `placement.agent.alpha = self`, acquires `lease.agent.alpha`, takes the agent, answers a scripted request on `agent.alpha.req` with dummyplug frames on `session.{id}.events` in `crates/vizier-fleet/tests/worker.rs`
- [x] T036 [P] [US1] Role test: gateway alone with a scripted worker: a turn sent through the router reaches `agent.{id}.req` and the socket receives the scripted frames in `crates/vizier-fleet/tests/gateway_http.rs`
- [x] T037 [P] [US1] Two-gateway test: two gateway runtimes and one worker runtime on one in-process bus; a WebSocket on gateway B receives every frame of a turn sent on gateway A, and history has the turn once, in `crates/vizier-fleet/tests/two_nodes.rs`
- [x] T038 [P] [US1] Client tool test: a client tool declared by a socket on gateway A is called from a worker and answered through `gateway.{A}.client` in `crates/vizier-fleet/tests/two_nodes.rs`

### Implementation for User Story 1

- [x] T039 [US1] Implement placement in new `crates/vizier-fleet/src/placement.rs`: while leader, watch the node registry and the agent list; assign unassigned and orphaned agents to the least-loaded live worker; write `PlacementRecord {node, epoch, unplaceable}` (data-model.md); write `unplaceable: "no worker"` when none is live
- [x] T040 [US1] Make `Control` real in `crates/vizier-fleet/src/control.rs`: start a `VizierRuntime` with the `Control` role, the network bus, `LeaderGate` and `node_id`; run placement while leader; while leader, serve `agents.cmd` creates (store, place, forward to `agent.{id}.cmd` of the owner)
- [x] T041 [US1] Make `Worker` real in `crates/vizier-fleet/src/worker.rs`: start a `VizierRuntime` with the `Worker` role, an empty placement and `node_id`; write heartbeats with load (running turns, held agents); watch `placement.agent.` and for each agent assigned here: acquire its lease (retry until the old one expires), claim `Scope::Agent` with the lease token, `recovery::recover_agent`, `AgentHost::take`; ignore records with an older epoch
- [x] T042 [US1] Make `GatewayHttp` real in `crates/vizier-fleet/src/gateway_http.rs`: start a `VizierRuntime` with only `GatewayHttp`, the network bus and `node_id`, and return what `vizier_http::serve_with_shutdown` needs
- [x] T043 [US1] Address client tool calls to `gateway.{node}.client`: add the gateway node id to `ClientBinding` in `crates/vizier-core/src/agents/client/mod.rs`; a worker sends the call as a request there; in `crates/vizier-http/src/topic.rs` the gateway subscribes to `gateway.{self}.client` and hands each call to the declaring socket, replying with the answer; in a single node the subject is `gateway.local.client`
- [x] T044 [US1] Batch token deltas for remote subscribers at ~75 ms in the event pump `crates/vizier-core/src/transport/events.rs` (local broadcast subscribers keep per-delta delivery); non-delta frames flush the batch first so order is kept
- [x] T045 [US1] Audit agent-side reads in `crates/vizier-http/src/` against the #163 list and move any that still read a local board (setup state, health, integration status) to `agents/views.rs` shared-state reads; list the audited reads in a comment-free table appended to `docs/src/fleet/bus-contract.md`
- [x] T046 [US1] Wire roles into the binary in `crates/vizier/src/cli/server.rs`: when the role set is not `all`, build `vizier_fleet` role objects (`Control`, `Worker`, `GatewayHttp`) from the bus, config and node id instead of the single `VizierRuntime`, and run them under the existing restart rule; `all` keeps today's path with the in-process bus unless a `fleet.bus` is configured
- [x] T047 [US1] Remove the `GatewayHttp`, `Worker` and `Control` arms from `vizier_fleet::pending` in `crates/vizier-fleet/src/lib.rs` (the function returns `Option` per role; update its test to allow `None`) and update `crates/vizier-fleet/README.md`
- [x] T048 [US1] Add the bus-backed mode to the conformance harness in `crates/vizier-http/tests/conformance/main.rs`: build the router on a gateway-only runtime whose in-process bus is shared with a worker runtime; every vector must match the recorded baseline (FR-044)
- [x] T049 [US1] Create `deploy/fleet/docker-compose.yml`: `gateway-1`, `gateway-2`, `worker-1`, `worker-2`, `channels-1`, `control-1`, `control-2`, `nats-1..3` (2.11, clustered, JetStream), `postgres` (pgvector), `minio`; env-only secrets with a `.env.example`; health checks

**Checkpoint**: quickstart §1–§2 pass with dummyplug.

---

## Phase 4: User Story 2 — Work survives the loss of a worker (P1)

**Goal**: a dead worker's agents move; turns resume from their last saved step; a paused ex-owner stops and cannot write.

**Independent Test**: kill the owner mid-turn; within TTL + 10 s the agent runs on the other worker and the turn completes with no saved step repeated (quickstart §3, §4).

### Tests for User Story 2

- [x] T050 [P] [US2] Role test: worker whose lease renewal starts failing stops the agent (`AgentHost::release`) and does not resume its turn, in `crates/vizier-fleet/tests/worker.rs`
- [x] T051 [P] [US2] Takeover test with two worker runtimes on one bus and a dummyplug agent mid-turn: worker A's lease is made to expire; B resumes the turn from its last saved step, the reply is marked resumed, no step appears twice; A's late step write is refused by fencing, in `crates/vizier-fleet/tests/two_nodes.rs`
- [x] T052 [P] [US2] Placement test: a worker leaving (heartbeat expires) gets its agents reassigned; a worker joining receives agents one at a time until loads differ by at most one; no move happens on load change alone, in `crates/vizier-fleet/tests/control.rs`

### Implementation for User Story 2

- [x] T053 [US2] In `crates/vizier-fleet/src/worker.rs`, on `LeaseKeeper` `Lost` or a placement record moving the agent away: call `AgentHost::release` without resuming locally; distinct from the update/restart path which resumes on the next instance
- [x] T054 [US2] Rebalancing in `crates/vizier-fleet/src/placement.rs`: on a worker leave reassign its agents; on a join move one agent at a time from the most-loaded worker (raising the epoch) until balanced; never on load alone
- [x] T055 [US2] Route agent update, restart and delete to the current owner in `crates/vizier-fleet/src/control.rs` (forward on `agent.{id}.cmd`; deletion also removes `placement.agent.{id}`); aborted turns resume on the next instance as today
- [x] T056 [US2] Skills to the blob store: add `SkillSource` with `DiskSkills` (today's behaviour) and `BlobSkills` (mirrors `skills/global/` and `skills/agent/{id}/` into `{workspace}/.cache/skills/` before `discover`, and again on `skill.changed`) in new `crates/vizier-core/src/skill/source.rs`; use it from `crates/vizier-core/src/skill/scopes.rs`; `VizierDependencies` picks `BlobSkills` when the blob store is S3
- [x] T057 [US2] Make install and remove write the blob store first and publish `skill.changed` in `crates/vizier-core/src/skill/install.rs` (cluster path only; single node unchanged)
- [x] T058 [US2] One-time skill upload: on the first cluster start with an empty `skills/` blob prefix, upload the workspace's skill folders, idempotently, logging and retrying on the next start on failure (never blocking startup), in `crates/vizier-core/src/skill/source.rs`; add a checklist entry for it to issue #82
- [x] T059 [P] [US2] Tests for `BlobSkills` (an install on one node is discovered by another after `skill.changed`; removal disappears; a binary resource still refused) in `crates/vizier-core/src/skill/source.rs`
- [x] T060 [US2] Document local models per worker (download on first use, cost per model) in `docs/src/fleet/guide.md` (created in T087)

**Checkpoint**: quickstart §3–§4 pass.

---

## Phase 5: User Story 3 — Scheduled work fires exactly once across a control failover (P1)

**Goal**: one leader; on its loss the standby takes over within TTL; no task or dream fires twice or is skipped.

**Independent Test**: two control nodes; a one-shot task due during failover fires once and is recorded once (quickstart §5).

### Tests for User Story 3

- [x] T061 [P] [US3] Role test with a fake clock: control A leads; A's renewals fail; A stops the scheduler before the lease expires; B leads after expiry, in `crates/vizier-fleet/tests/control.rs`
- [x] T062 [P] [US3] Exactly-once test: two control runtimes and a scripted worker; a one-shot task due during the failover produces exactly one `task_run` row and one request on `agent.{id}.req`; a cron task across three failovers runs once per tick, in `crates/vizier-fleet/tests/control.rs`
- [x] T063 [P] [US3] Fencing test: the old leader's late write to a running `task_run` is refused after the new leader claimed `Scope::Control`, in `crates/vizier-fleet/tests/control.rs`

### Implementation for User Story 3

- [x] T064 [US3] Implement the host `ControlClaim` (T017) in `crates/vizier-fleet/src/control.rs`: on acquiring `lease.leader`, claim `Scope::Control` with the lease token and node id, then `recovery::recover_control` (retrying with backoff as runtime.rs does); on loss, the `LeaderGate` closes and in-flight scheduler ticks stop
- [x] T065 [US3] Record `owner_node` = this node on the `running` `task_run` row (instead of `local`) through the fenced write in `crates/vizier-core/src/scheduler/mod.rs` and `crates/vizier-core/src/storage/` task-run methods; keep `storage/sqlite/fence_tests.rs` passing and add a row if a new fenced write appears
- [x] T066 [US3] Gate the remaining leader work on `LeaderGate`: retention purge, notification `project_replies`, catalogue refresh, and dream scheduling, checking each call site in `crates/vizier-core/src/scheduler/`, `crates/vizier-core/src/notifications/` and `crates/vizier-core/src/catalogue/` asks the gate; migrations: only the leader applies them (T079)
- [x] T067 [US3] Report unplaceable agents in health and `agent ps` from `placement.agent.*` records in `crates/vizier-fleet/src/placement.rs` and the health read path in `crates/vizier-core/src/runtime.rs`

**Checkpoint**: quickstart §5 passes. US1–US3 together are the plan's PR 3/4 scope.

---

## Phase 6: User Story 4 — Each bot has exactly one reader (P2)

**Goal**: one reader per bot token across channels nodes; replies from any worker reach the right chat.

**Independent Test**: two channels nodes against a fake Discord endpoint; one connection; kill holder → one connection on the other node (quickstart §6).

### Tests for User Story 4

- [ ] T068 [P] [US4] Fake Discord gateway/REST endpoint for tests in `crates/vizier-fleet/tests/support/fake_discord.rs`, and a way to point the Discord reader at it (a test-only base URL on the integration settings, checked under `#[cfg(test)]` or a hidden setting) in `crates/vizier-core/src/channels/discord/`
- [x] T069 [P] [US4] Role test: two channels runtimes with one integration: exactly one holds `lease.reader.{id}` and one connection exists; stopping the holder → exactly one connection again on the other within TTL, in `crates/vizier-fleet/tests/channels.rs`
- [ ] T070 [P] [US4] Role test: a scripted worker's reply and a woken-turn frame published on `session.{id}.events` reach the fake chat through the reader that holds the lease; a `FatalChannelError` marks the reader failed and is not retried, in `crates/vizier-fleet/tests/channels.rs`

### Implementation for User Story 4

- [x] T071 [US4] Implement `ReaderGate` in `crates/vizier-fleet/src/gates.rs`: one `LeaseKeeper` per integration seen through `may_run_for(Reader(id))`, TTL from `fleet.leases.reader_ttl`; integrations of kinds this build lacks are never competed for
- [x] T072 [US4] Make `Channels` real in `crates/vizier-fleet/src/channels.rs`: start a `VizierRuntime` with only `Channels`, the network bus, `ReaderGate` and node id; remove its `pending` arm in `crates/vizier-fleet/src/lib.rs`
- [x] T073 [US4] Move reader state to shared state in a cluster: the holder writes `reader.{integration}` (data-model.md) with `put_ttl` 30 s every 10 s from `crates/vizier-core/src/channels/connections.rs`; health reads use it when a network bus is configured, `channel_board` otherwise (`crates/vizier-core/src/service/integrations.rs`, `crates/vizier-core/src/agents/supervisor.rs`)
- [x] T074 [US4] Only the lease holder syncs platform commands in `crates/vizier-core/src/channels/commands.rs` (it already runs inside the reader; confirm and add a test); document side-chat memory as per node in `docs/src/fleet/guide.md`
- [ ] T075 [US4] Add `examples/fleet/high-availability/compose.fake-discord.yml` running the fake endpoint and wiring the channels node to it, for quickstart §6

**Checkpoint**: quickstart §6 passes.

---

## Phase 7: User Story 5 — Refuse configurations that cannot work; be observable (P2)

**Goal**: credential-safe startup refusal; version and build checks; nodes, leases and placement visible; traces across the bus.

**Independent Test**: each invalid configuration in quickstart §7 exits 2 before any write, naming the cause, with no secret; `agent ps` lists nodes, leases, placement.

### Tests for User Story 5

- [x] T076 [P] [US5] Tests for `validate`: every code in contracts/fleet-config.md is produced by its case, all problems are reported together, no message contains a value of a credential env variable (set them to sentinels and assert absence), in `crates/vizier-fleet/tests/validate.rs`
- [x] T077 [P] [US5] Tests for the cluster record: first node creates it; a node with another protocol, schema or capability set is refused naming both sides, in `crates/vizier-fleet/tests/cluster.rs`

### Implementation for User Story 5

- [x] T078 [US5] Implement `vizier_fleet::validate(&VizierConfig, ServerRoleSet, env: &EnvView) -> Result<(), Vec<ConfigProblem>>` in new `crates/vizier-fleet/src/validate.rs` with the codes and messages of contracts/fleet-config.md (the binary passes an `EnvView` of presence flags, never values); projects counted through storage
- [x] T079 [US5] Implement the cluster record (`cluster.version` with protocol, schema, capabilities) in new `crates/vizier-fleet/src/cluster.rs`: create with `cas(None)`, compare otherwise; only the leader applies migrations and then rewrites `schema`; non-leaders wait for the stored schema to equal theirs before serving
- [x] T080 [US5] Call validation and the cluster check from `crates/vizier/src/cli/run.rs` and `crates/vizier/src/cli/server.rs` before `VizierRuntime::start` (and after the bus connects for the cluster check); pass `KeyPolicy::External` for any role set other than `all`; exit with code 2 on a refusal
- [x] T081 [US5] Propagate W3C trace context through `Envelope.headers` on publish/request and extract it on receipt in `crates/vizier-core/src/transport/mod.rs` and `events.rs`, behind the `telemetry` feature; add `vizier.node`, `vizier.role` and `vizier.lease` span attributes in `crates/vizier-fleet/src/` role code; content attributes stay behind `capture_content()`
- [x] T082 [US5] Add metrics `vizier.bus.request.duration`, `vizier.lease.renewals`, `vizier.lease.losses`, `vizier.agent.queue_depth`, `vizier.worker.load`, `vizier.placement.decisions` via the existing OpenTelemetry meter in `crates/vizier-core/src/telemetry.rs` and the fleet call sites
- [x] T083 [US5] Extend `vizier agent ps` in `crates/vizier/src/cli/agent.rs` and the `CommandRequest` handling in `crates/vizier/src/command/mod.rs`: `NODES`, `LEASES` (leader, readers) and each agent's node or `unplaceable (reason)`, read from shared state; a single node prints as before
- [x] T084 [US5] Extend the health endpoint in `crates/vizier-http/src/health.rs` with the same cluster view, read from shared state, no secrets
- [x] T085 [US5] Add `vizier fleet nats-permissions [--role R]` in new `crates/vizier/src/cli/fleet.rs` generating NATS authorization blocks from `RoleContract` (plus `$KV.vizier_leases.>`, `$KV.vizier_state.>`, `_INBOX.>` as needed); register it in `crates/vizier/src/cli/mod.rs`
- [x] T086 [P] [US5] Test that every subject the role code publishes or subscribes to is in its contract (a recording bus wrapper around the in-process bus while running each role test) in `crates/vizier-fleet/tests/contracts.rs`
- [x] T087 [US5] Write `docs/src/fleet/guide.md`: roles, prerequisites (PostgreSQL, S3, NATS ≥ 2.11 three nodes), config reference, credentials, sizing, backups and the encryption key, rolling upgrades (exact-version rule), limits (projects, host-bound shells, local models per worker, per-node rate limits); link it from `docs/src/SUMMARY.md`
- [x] T088 [P] [US5] Add role flags and a lean build per role to `docs/src/configuration/build-flavours.md`

**Checkpoint**: quickstart §7 passes; compose example comes up end to end.

---

## Phase 8: User Story 6 — The WebUI shows only what the build can do (P2)

**Goal**: build capability registry, public capabilities endpoint, server-side refusal, WebUI hiding. Independent of the bus work (after Phase 2's core seams).

**Independent Test**: a build without `channel-discord` hides Discord everywhere and refuses its creation with `capability_unavailable` (quickstart §8).

### Tests for User Story 6

- [x] T089 [P] [US6] Test that every feature in `crates/vizier-core/Cargo.toml` and `crates/vizier/Cargo.toml` `[features]` has a registry row unless excluded (`full`, `utoipa`, `subapp`, `default`), reading the manifests through `CARGO_MANIFEST_DIR`, in `crates/vizier-core/src/build.rs`
- [x] T090 [P] [US6] HTTP tests: `GET /api/v1/utils/capabilities` without auth returns `apps`, `features`, `version`, `flavour`; creating an integration of a kind whose capability is missing returns 422 `capability_unavailable` with `data.flag`, in `crates/vizier-http/tests/capabilities.rs`
- [x] T091 [P] [US6] Vitest for the store and `useCapability` (missing `features` from an older server means "everything on") in `webui/app/stores/capabilities.test.ts`

### Implementation for User Story 6

- [x] T092 [US6] Create `crates/vizier-core/src/build.rs` with `BuildCapabilities`, the `FEATURES` table of `(flag, name, enabled)` built with `cfg!(feature = …)`, `flavour()`, and a way for the binary to add its own rows (`role-*`, `gateway-grpc`, `bus-nats`); export from `crates/vizier-core/src/lib.rs`
- [x] T093 [US6] Add `ServiceError::capability_unavailable(name, flag)` (an `Unprocessable` with `code: "capability_unavailable"` and `data {capability, flag}`) in `crates/vizier-core/src/service/error.rs`
- [x] T094 [US6] Declare required capabilities where they live: integration kinds declare theirs on the `IntegrationKind` trait (default none) in `crates/vizier-core/src/integrations/`; agent config fields through one table in `crates/vizier-core/src/service/agents.rs` (Docker shell → `addon/docker`; TTS/STT/voice → `provider/media`; document tools → `addon/documents`); media provider settings in `crates/vizier-core/src/service/providers.rs`
- [x] T095 [US6] Refuse in the service layer before create/update in `crates/vizier-core/src/service/integrations.rs`, `service/agents.rs`, `service/agent_patch.rs` and `service/providers.rs` using T093 and T094
- [x] T096 [US6] Extend `Capabilities` in `crates/vizier-http/src/api/v1/utils.rs` with `features`, `version`, `flavour` from `BuildCapabilities`, move the route to the public routes in `crates/vizier-http/src/lib.rs`, and update its utoipa docs; add a checklist entry to #82 only if any compatibility shim is kept
- [x] T097 [US6] Regenerate `webui/app/api/schema.d.ts` (`just openapi`) and update `webui/app/api/endpoints/utils.ts` types
- [x] T098 [US6] Extend `webui/app/stores/capabilities.ts` with `features`, `has(name)` and export `useCapability(name)`; loaded once at startup through the transport seam (already the case via `getCapabilities`); missing `features` means everything on
- [x] T099 [US6] Audit the WebUI for controls that need a capability and record the list (file, control, capability) at the end of this tasks.md under "Capability audit"; start from `webui/app/screens/agents/settings/Abilities.tsx`, `AgentSettings.tsx`, `webui/app/routes/integrations-addons.tsx`, `integrations-channels.tsx`, `agent-new.tsx`, provider and telemetry settings; confirm server-driven lists (integration kinds, tool categories, provider catalogue) need no change
- [x] T100 [US6] Hide each audited control with `useCapability` in its file from T099 (render nothing; no placeholder); if any hidden area leaves an empty region needing explanation, stop and get a mockup reviewed first (design-first rule)
- [x] T101 [P] [US6] Vitest per gated area asserting the control is absent without its capability and present with it, beside each changed screen's tests in `webui/app/`
- [x] T102 [P] [US6] Document capability names and the endpoint in `docs/src/configuration/build-flavours.md` and the API reference in `docs/src/`

**Checkpoint**: quickstart §8 passes; `just web-check` green.

---

## Phase 9: User Story 7 — Other software drives vizier over gRPC (P3)

**Goal**: a typed gRPC API: one rpc per REST operation, typed streams, proto generated from OpenAPI, handlers on `core::service`, parity by conformance.

**Independent Test**: every conformance vector answers identically over REST and gRPC; auth on refuses unauthenticated and revoked callers (quickstart §9).

### PR 7a — OpenAPI hygiene and shared handler logic

- [x] T103 [US7] Add an explicit `tag` and a unique `operation_id` to every `#[utoipa::path]` under `crates/vizier-http/src/api/` (203 operations; tag = resource, operation id = verb_noun such as `get_integration`); add a test in `crates/vizier-http/tests/openapi.rs` failing on a missing tag or a duplicate id
- [x] T104 [US7] Expose `pub fn openapi() -> utoipa::openapi::OpenApi` (wrapping the private `ApiDoc`) in `crates/vizier-http/src/lib.rs`
- [x] T105 [US7] Audit REST handlers that do more than parse → call `core::service` → wrap (patch assembly, confirmation flags, multipart parsing, range handling, inline storage access) and record the list under "Handler audit" at the end of this tasks.md
- [x] T106 [US7] Move each audited handler's extra logic into the matching module of `crates/vizier-core/src/service/`, one commit per resource, so REST handlers become parse/call/wrap; REST conformance (`cargo test -p vizier-http --test conformance`) unchanged after each commit
- [x] T107 [US7] Fill typing gaps in the OpenAPI document found while generating (untyped bodies, `Value` responses that have a real type, missing `ToSchema`) in the affected handler and schema files under `crates/vizier-http/src/` and `crates/vizier-core/src/schema/`

### PR 7b — generator, crate, auth, streams

- [x] T108 [US7] Write the proto generator in `crates/vizier-grpc/src/gen/` (library code used by the test only): render one `.proto` per tag into `crates/vizier-schema/proto/vizier/v1/` following the mapping table in contracts/grpc-api.md, reading and updating `field-numbers.lock` (new fields get the next number, removed ones become `reserved`)
- [x] T109 [US7] Add `crates/vizier-grpc/tests/proto_in_sync.rs`: regenerate from `vizier_http::openapi()` and fail on any difference; `UPDATE_PROTO=1` rewrites; commit the first generated proto set and lock file
- [x] T110 [US7] Compile the proto in `crates/vizier-grpc/build.rs` with `protox` + `tonic-build` + `pbjson-build`
- [x] T111 [P] [US7] Round-trip test per generated message: OpenAPI example JSON → proto message → JSON equals the input, in `crates/vizier-grpc/tests/round_trip.rs`
- [x] T112 [US7] Implement the generic `convert::<A, B>()` (serde through `serde_json::Value`) in `crates/vizier-grpc/src/convert.rs`, with hand conversions only where it cannot work, each listed in contracts/grpc-api.md
- [x] T113 [US7] Implement auth in `crates/vizier-grpc/src/auth.rs`: `required` resolves `authorization: Bearer` (JWT or API key) per call exactly as `require_auth` does (shared helper extracted from `crates/vizier-http/src/auth/middleware.rs` if needed), never accepts a `Desktop` principal; `none` uses `act_as`; public operations stay public
- [x] T114 [US7] Implement the `ServiceError` → gRPC status mapping with the JSON envelope in `vizier-error-bin` metadata in `crates/vizier-grpc/src/status.rs`, per the contract table
- [x] T115 [US7] Implement the server in `crates/vizier-grpc/src/server.rs`: tonic with TLS options, `grpc.health.v1` (serving when bus and storage are reachable), reflection, bind guard for `auth: none` on non-loopback; make `GatewayGrpc` real in `crates/vizier-fleet/src/gateway_grpc.rs`, remove its `pending` arm, start it from `crates/vizier/src/cli/server.rs` when the role is selected
- [x] T116 [US7] Implement `Chat.Stream` in `crates/vizier-grpc/src/streams/chat.rs` with the same behaviour as `TopicConnection` in `crates/vizier-http/src/topic.rs` (open, send, abort, client tool declare/call/answer through `gateway.{node}.client`, session events, live voice frames); share logic with `topic.rs` rather than copy it
- [x] T117 [US7] Implement `Inbox.Stream` in `crates/vizier-grpc/src/streams/inbox.rs` equivalent to `crates/vizier-http/src/inbox.rs`
- [x] T118 [P] [US7] Role test: gRPC gateway alone with a scripted worker: `Chat.Stream` frames equal the WebSocket's for the same turn; unauthenticated and revoked callers get `UNAUTHENTICATED`; `auth: none` refuses a non-loopback bind, in `crates/vizier-fleet/tests/gateway_grpc.rs`
- [x] T119 [US7] Fill `crates/vizier-schema/src/contracts/gateway_grpc.rs` (same subjects as the HTTP gateway)

### PR 7c — unary rpcs for every tag

- [x] T120 [US7] Add the gRPC mode to the conformance harness in `crates/vizier-http/tests/conformance/` (dev-dependency on `vizier-grpc`): each vector also goes to the rpc with the same operation id, its reply is converted back to JSON and compared with the baseline; operations without a handler yet are listed in `pending.txt` with the reason "grpc"
- [x] T121 [P] [US7] Agents, agent settings, agent changes, agent patch and sharing rpcs in `crates/vizier-grpc/src/services/agents.rs` (one handler per rpc calling the same `core::service` function as its REST handler); remove their `pending.txt` lines
- [x] T122 [P] [US7] Conversations, topics, history, memory, artifacts, ui pages, subagents, detached scripts rpcs in `crates/vizier-grpc/src/services/conversations.rs` and siblings per tag
- [x] T123 [P] [US7] Integrations, connections, platform links, hooks, skills, custom tools rpcs in `crates/vizier-grpc/src/services/integrations.rs` and siblings per tag
- [x] T124 [P] [US7] Providers (incl. custom, SSO), catalogue, embedding, usage rpcs in `crates/vizier-grpc/src/services/providers.rs` and siblings per tag
- [x] T125 [P] [US7] Auth, users, roles, API keys, profile, shares, rail, notifications, inbox, overview, triggers, tasks, dreams, secrets, files, apps, utils rpcs in `crates/vizier-grpc/src/services/` one file per tag

### PR 7d — byte streams, import, completeness, docs

- [x] T126 [US7] Server-streaming byte rpcs (`BlobHeader` then chunks; ranges as request fields) for artifacts, files, catalogue logos, integration kind icons, ui pages and app assets in `crates/vizier-grpc/src/streams/blobs.rs`
- [ ] T127 [US7] Client-streaming `Memory.Import` in `crates/vizier-grpc/src/streams/memory_import.rs` sharing the import logic moved into `core::service` in T106 — **Deferred:** memory bundle export and import stay REST-only for now (their routes are not in the OpenAPI document, so they have no rpc)
- [x] T128 [US7] Add `crates/vizier-grpc/tests/every_operation_served.rs` failing when an OpenAPI operation has no registered rpc handler; `pending.txt` has no "grpc" lines left
- [x] T129 [P] [US7] Write `docs/src/fleet/grpc.md` (services, auth modes and their risk, status mapping, streams, stability rules for field numbers) with a minimal client example (grpcurl and a short Rust client) and link it from `docs/src/SUMMARY.md`
- [x] T130 [P] [US7] Confirm a build without `gateway-grpc` compiles and passes tests: `cargo test -p vizier --no-default-features --features role-all,bus-nats`

**Checkpoint**: quickstart §9 passes; conformance identical across REST, bus-backed REST and gRPC.

---

## Phase 10: Polish & cross-cutting

- [x] T131 [P] Update `docs/src/fleet/bus-contract.md` with the filled role table, the new KV keys and rule 15; update `docs/architecture/runtime.md` and `docs/architecture/workspace.md` for `RuntimeOptions.bus`, `key_policy`, `node_id`, `placement`, `control_claim` and the two new crates; update the workspace table in `CLAUDE.md`
- [x] T132 [P] Update `crates/vizier-fleet/README.md`, `crates/vizier-schema/README.md` and new crate READMEs to describe what is real now
- [x] T133 Run each role alone as CI does: `cargo test -p vizier --no-default-features --features role-<each>` for all five, and `cargo test -p vizier-core --no-default-features --features <flag>` for every flag touched
- [x] T134 Lint hygiene (constitution): `cargo clippy --workspace --all-targets` zero warnings on Linux/WSL, `cargo clippy` in `app/` zero warnings, `just web-check` green with no new token-lint findings; no spec/task ids or commented-out code in comments
- [x] T135 Run the binary on a single node (`just run`) and walk quickstart §0 with a dummyplug agent: nothing changed
- [x] T136 Bring up `deploy/fleet/docker-compose.yml` and walk quickstart §1–§9 with dummyplug agents (constitution e2e gate); record results in the PR description — §6 waits on the fake Discord endpoint (T068, T075); §8 and §9.3 need an engine without `channel-discord`, which `vizier` does not build, and are covered by tests
- [ ] T137 `cross build` for the targets in `Cross.toml` with the default features, to confirm `async-nats` (rustls) and `protox` add no system dependency
- [ ] T138 Close or update the sub-issues: tick the epic #159 list for #165–#171 and #173 as their PRs merge; leave #172 open

---

## Dependencies & execution order

### Phase dependencies

- **Setup (Phase 1)** → **Foundational (Phase 2)** → stories.
- **US1** needs Phase 2. **US2** and **US3** need US1's role objects (T040–T042, T046). They can proceed in parallel once those exist.
- **US4** needs Phase 2 and T046 (binary wiring); independent of US2/US3.
- **US5** needs US1–US4 for the full `agent ps` view; `validate` (T076, T078) can start right after Phase 2.
- **US6** needs only Phase 2's core seams (T007–T020); can run alongside everything else.
- **US7** 7a needs nothing but Phase 1 (OpenAPI hygiene is REST-only); 7b needs US1's gateway wiring (T042, T043, T046) for `Chat.Stream`; 7c and 7d follow 7b.
- **Polish** after the stories in scope.

### Within each story

Tests first (they fail), then implementation; role code in `vizier-fleet` after its core hookup; the binary wiring last.

### Parallel opportunities

- Phase 1: T003, T005, T006 alongside T002/T004.
- Phase 2: T009, T010 alongside T011–T019; T022, T023, T024 together after T021; T029, T031 alongside the next building block.
- US1: T034–T038 together; then T039/T041/T042 in parallel (different files), T043–T045 in parallel.
- US2: T050–T052 together; T056–T059 (skills) in parallel with T053–T055 (placement/worker).
- US6 entirely in parallel with US1–US5 after Phase 2.
- US7 7a (T103–T107) can start immediately; 7c tasks T121–T125 are parallel to each other.

### Parallel example: User Story 1

```text
T034 control role test   | T035 worker role test | T036 gateway role test | T037 two-gateway test | T038 client tool test
then
T039 placement.rs        | T041 worker.rs        | T042 gateway_http.rs
then
T043 client tool routing | T044 delta batching   | T045 read audit
```

## Implementation strategy

### MVP

Phases 1–2, then US1 (cluster runs, turns cross gateways). Stop and validate quickstart §1–§2 on the compose cluster.

### Incremental delivery (matches the plan's PRs)

1. PR 1: Phase 1 + core seams (T007–T020) — single node unchanged.
2. PR 2: NATS backend (T021–T027) + building blocks (T028–T033).
3. PR 3: US1 control/worker parts + US2 + US3.
4. PR 4: US1 gateway parts (T042–T048) + compose (T049).
5. PR 5: US4.
6. PR 6: US5.
7. PR 7a–7d: US7.
8. PR 8: US6 (any time after PR 1).

Every PR: its own tests green, clippy clean, quickstart steps it enables walked with dummyplug.

---

## Capability audit

WebUI controls that need a build capability. Paths are relative to `webui/app/`. "Hidden" renders nothing; the server refuses the same thing with `capability_unavailable` whatever the client shows.

**Gated** (with `useCapability` / `hasCapability`):

| File | Control | Capability |
|---|---|---|
| `routes/integrations-channels.tsx` | Add connection: each platform tab; the Add buttons when no platform is left | `channel/discord`, `channel/telegram`, `channel/whatsapp` |
| `screens/settings/ConnectedAccountsCard.tsx` | A platform's "not connected" row (a row still holding an account stays, so it can be unlinked) | `channel/discord`, `channel/telegram`, `channel/whatsapp` |
| `screens/agents/settings/Abilities.tsx` (Config and Custom creation) | Kokoro and Whisper in the speech provider pickers, and their model and voice selects | `provider/media` |
| `lib/guidedAbilities.ts` via `screens/agents/NewAgent.tsx` | "Listen and speak" in Guided creation (Guided's voice is local Kokoro + Whisper) | `provider/media` |

**Server-driven, confirmed unchanged**: the addon catalogue (`routes/integrations-addons.tsx`, `screens/agents/settings/AddonsSection.tsx`, Guided's web/docs/agents/shell abilities through `offeredAbilities`) reads `/integrations/kinds`, which a build without `addon-documents`, `addon-searxng` or `addon-metavizier` already leaves those kinds out of; tool categories and the provider catalogue come from the server too.

**Nothing to gate**: the WebUI has no Docker shell option (`addon/docker`; the agent `tools.shell` field is API-only, refused server-side), no telemetry settings (`telemetry`), and no media provider settings (`provider/media` gates only the local Kokoro and Whisper engines, which are agent settings, not providers). `role/*`, `bus/nats` and `gateway/grpc` gate nothing in the WebUI.

**Left for review** (copy or an empty region, not hidden in code):

- `routes/integrations-channels.tsx`: with no channel capability at all, the Channels page keeps its empty state "Connect a Discord or Telegram bot, or a WhatsApp number…" with no way to add one. Needs a mockup.
- `screens/settings/ConnectedAccountsCard.tsx`: with no channel capability, the card has no rows but keeps its description and code form; with some, the description still names all three platforms. Needs a mockup.
- Copy naming all platforms regardless of build: `layouts/AuthLayout.tsx` ("Serves Discord, Telegram, WhatsApp, Web"), `routes/connect.tsx`, `screens/integrations/SelfManagementCard.tsx`.
- `screens/chat/ConversationPicker.tsx` platform filter: history of past conversations, kept as data.

## Handler audit

REST handlers under `crates/vizier-http/src/api/v1/` that did more than parse → call `core::service` → wrap. Paths are relative to that folder; "core" is `crates/vizier-core/src/service/`.

**Moved to core** (each REST handler is now parse/call/wrap):

| Handler | File | Extra logic | Moved to |
|---|---|---|---|
| `list_agents` | `agents/mod.rs` | paging, search, filter and sort rules (`AgentListing`) | `page.rs` (engine), `agents.rs` `AgentListing` |
| `list_tasks` | `agents/task.rs` | listing rules (`TaskListing`) | `tasks.rs` `TaskListing` |
| `list_memory_bundles` | `agents/memory.rs` | listing rules (`BundleListing`) | `memory.rs` `BundleListing` |
| `list_agent_secrets` | `agents/secrets.rs` | listing rules (`SecretListing`) | `secrets.rs` `SecretListing` |
| `list_agent_integrations` | `agents/integrations.rs` | MCP paging rules (`McpListing`) | `integrations.rs` `McpListing` |
| `list_api_keys` | `auth.rs` | key → response mapping, listing rules | `api_keys.rs` `ApiKeyResponse`, `ApiKeyListing` |
| `list_roles`, `get_role`, `create_role` | `auth.rs` | role → response mapping, listing rules | `roles.rs` `RoleResponse`, `RoleItem`, `RoleListing` |
| `list_users`, `create_user` | `auth.rs` | user → response mapping, listing rules | `users.rs` `UserResponse`, `UserListing` |
| skill lists (global and per agent) | `skills.rs`, `agents/skills.rs`, `skill_support.rs` | listing rules (`SkillListing`) | `skills.rs` `SkillListing` |
| `create_agent`, `update_agent` | `agents/mod.rs` | refusal of settings that moved (`self_management`, `discord_token`, `tools.mcp_servers`…) read from the raw JSON body; parse error | `agents.rs` `parse_body` |
| `set_agent_integration_grants` | `agents/integrations.rs` | assembling the family changes from the body | `integrations.rs` `SetGrants::changes` |
| `download_file` | `files.rs` | media type guessed from the name | `files.rs` `download` |
| `download_file`, `get_agent_artifact_content`, `get_ui_frame_asset` | `files.rs`, `agents/artifacts.rs`, `agents/ui_pages.rs` (through `range.rs`) | which byte range a `Range` asks for and whether it is satisfiable | `files.rs` `parse_range` (streaming the bytes stays in `range.rs`) |
| `get_catalogue_logo` | `catalogue.rs` | file name validation, direct `catalogue::refresh` access | `catalogue.rs` `logo` |
| `unlink_connection`, `clear_unverified_connection` | `connections.rs` | platform name → platform, `404 not_linked` | `platform_links.rs` `platform` |
| `list_local_embedding_models` | `embedding.rs` | response assembly | `embedding.rs` `list_local_models`, `LocalEmbeddingModel` |
| `receive_trigger_hook` (and the secret-in-path variant) | `hooks.rs` | inline trigger read, kind lookup, sender authentication, size and type refusals, accepting the event | `triggers.rs` `receive_hook`, `HookRefusal`, `Accepted` |
| `list_trigger_events`, `list_trigger_runs` | `agents/triggers.rs` | cursor parsing | `triggers.rs` `page_cursor` |
| `get_status` | `mod.rs` | inline storage access | `setup.rs` `status`, `ServerStatus` |
| `list_overview_recent` | `overview/mod.rs` | waiting items left out of recent, default limit | `overview.rs` `recent` |
| `set_notification_read`, `read_chat_notifications` | `notifications.rs` | required `read` / non-empty `href` | `notifications.rs` `set_read`, `mark_chat_read` |
| `list_shares` | `shares.rs` | defaults, keyset cursor, own vs everyone's | `shares.rs` `list`, `ListSharesQuery` |
| `list_link_targets` | `agents/link_targets.rs` | index or search, defaults | `link_targets.rs` `index_or_search` |

**Left in HTTP: transport only** (the decision is already in core):

| Handler | File | What stays |
|---|---|---|
| memory bundle import | `agents/memory.rs` | multipart parsing; the import is `memory::import_bundle` |
| `download_file`, `get_agent_artifact_content`, `get_ui_frame_asset` | `range.rs` | streaming the blob with `206`/`416` and headers |
| memory bundle export, `download_app_database`, `get_ui_page_version` | `agents/memory.rs`, `apps.rs`, `agents/ui_pages.rs` | content type, disposition and cache headers |
| `get_share` | `shares.rs` | `ETag`, `Cache-Control`, `Vary`, `304`; the cache policy comes from `shares::read` |
| `set_agent_secret` | `agents/secrets.rs` | `201` or `200` from the write's status |
| `upsert_provider`, `sign_in_provider_sso`, `sign_out_provider_sso` | `providers/mod.rs` | wrapping "no credentials remain"; an empty body read as the default request |
| `send_agent_btw` | `agents/mod.rs` | `Retry-After` from `BtwReply::RetryAfter` |
| `get_integration_kind_icon` | `integrations.rs` | the SVG bytes are embedded in `vizier-http` (`assets/integrations/`); which icon is `integrations::kind_icon`. Move the embed to core when another transport serves icons |
| `get_ui_frame`, `get_ui_frame_asset` | `agents/ui_pages.rs` | composing the frame document (kit, CSP, prefix from `Host`): the browser frame host only |

**Not moved yet** (with the reason):

| Handler | File | Extra logic | Why not now |
|---|---|---|---|
| `preview_connection`, `redeem_connection`; `create_share`, `search_share_people`, `get_share` misses; `receive_trigger_hook` misses | `connections.rs`, `shares.rs`, `hooks.rs` | rate limits per person and per client address | the limiters live in `HTTPState` and key on the HTTP client address; sharing them needs a limiter slot in `VizierDependencies` |
| `login`, `setup_first_user` | `auth.rs` | minting the JWT | `AuthService` (JWT) lives in `vizier-http::auth`; moves with the gRPC auth work |
| `change_password`, `create_api_key`, `create_user`, `update_user` | `auth.rs` | refused when no HTTP channel is configured | a transport configuration check, not a rule |
| `stream_topic_chat` | `agents/channel.rs`, `topic.rs` | WebSocket frames: client tool results, page and app state saves, reactions, client events, with inline storage access | moves with `Chat.Stream` |
| `stream_inbox` | `notifications.rs`, `inbox.rs` | `InboxConnection` | moves with `Inbox.Stream` |
| `get_capabilities` | `utils.rs` | reads `deps.apps` | reworked by the capabilities work (US6) |
| agent documents (SOUL, IDENTITY, HEARTBEAT) | `agents/documents.rs` | direct file reads and writes | the file is not compiled (no `mod documents`): dead code, untouched |
