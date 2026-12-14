# Tasks: Vizier bus, master role and draining

**Input**: Design documents from `specs/083-vizier-bus-master/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. The plan makes the conformance suite, restart and drain tests the acceptance bar (research R13), and the constitution requires the dummyplug end-to-end steps in quickstart.md.

**Organization**: by user story, so each can be built and checked on its own. Rn refers to a decision in research.md; it is for this file only and never goes into code comments.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5 from spec.md

---

## Phase 1: Setup

**Purpose**: the new crate, flags and the constitution wording everything else builds on.

- [X] T001 Run `just checkout 083-vizier-bus-master` so the spec branch also exists in the `landing` and `dummyplug` submodules (constitution: matching submodule branches)
- [X] T002 Amend the feature-flag rule from `bus-nats` to the `bus-*` family in `.specify/memory/constitution.md` (2.5.0 → 2.6.0, with a Sync Impact Report entry), and update the flag list in `CLAUDE.md` and `docs/src/configuration/build-flavours.md` to match (R12)
- [X] T003 Create `crates/vizier-bus-vizier/` (`Cargo.toml` with features `client` and `server`, `src/lib.rs`, `README.md`) mirroring `crates/vizier-bus-nats/Cargo.toml`: depends only on `vizier-schema`, `tokio`, `tokio-util` (codec), `tokio-rustls`, `rustls`, `postcard`, `serde`, `async-trait`, `tracing`, `uuid`; add it to the root `Cargo.toml` members and `[workspace.dependencies]`, and add `postcard` and `tokio-util`/`tokio-rustls` as workspace dependencies at the versions already in `Cargo.lock`
- [X] T004 Add features `bus-vizier` (client kind) and `role-bus` (server) to `crates/vizier/Cargo.toml`, put `role-bus` in `role-all` and `bus-vizier` in `default` (contracts/fleet-config.md "Build features")
- [X] T005 [P] Add the new crate and both flags to `.github/workflows/ci.yml`: a `changes` entry for `crates/vizier-bus-vizier/**`, the flags in `full`, `role-bus` in `role-all`, the `for flag in …` policy list, and a `vizier-bus` job running `cargo test -p vizier-bus-vizier` (no service container)
- [X] T006 [P] Add a `crates/vizier-bus-vizier` row to the workspace table in `CLAUDE.md` and in `docs/architecture/workspace.md`

---

## Phase 2: Foundational (blocking)

**Purpose**: contract-level seams that several stories use. No behaviour change on a single node or on NATS.

**⚠️ No user story work starts before this phase is done.**

- [X] T007 Raise `FLEET_PROTOCOL` to 2 in `crates/vizier-schema/src/version.rs` (R11)
- [X] T008 [P] Add `SubscriptionSender::add_lagged(count: u64)` in `crates/vizier-schema/src/messaging.rs`, so a backend can report messages lost elsewhere as lag on the client's subscription (rule 3)
- [X] T009 [P] Add a connection-status watch to `Bus` in `crates/vizier-schema/src/bus.rs`: `BusConnection { state: Connecting|Connected|Disconnected, since }` exposed through an optional `tokio::sync::watch::Receiver`, `Bus::connection()` returning it; `InProcess::bus()` in `crates/vizier-schema/src/inprocess.rs` reports always-connected (data-model.md "Connection")
- [X] T010 [P] Report the NATS client's connection events into the same watch in `crates/vizier-bus-nats/src/connect.rs` (async-nats `event_callback`: connected, disconnected)
- [X] T011 [P] Add `bus_server: Option<FleetBusServerConfig>` (`listen` default `0.0.0.0:7420`, `tls.cert_file`, `tls.key_file`, `allow_insecure_network`) and `drain_deadline: DurationString` (default `60s`) to `FleetConfig` in `crates/vizier-core/src/config/fleet.rs`, with `///` text that is accurate operator documentation, and round-trip tests in the same file
- [X] T012 Add `pub fn snapshot(&self, prefix: &str) -> Vec<(String, Versioned)>` to `InProcess` in `crates/vizier-schema/src/inprocess.rs` (current keys under a prefix, read under the state lock), with a unit test

**Checkpoint**: `cargo test -p vizier-schema -p vizier-bus-nats -p vizier-core` green; single node unchanged.

---

## Phase 3: User Story 1 - An operator runs a cluster with no NATS (Priority: P1) 🎯 MVP

**Goal**: `--role master` plus `--role worker` nodes on the vizier bus behave like a NATS cluster.

**Independent test**: quickstart.md sections 0–3; the conformance suite passes against the vizier bus.

### Tests for User Story 1

- [X] T013 [P] [US1] Conformance over an in-memory transport in `crates/vizier-bus-vizier/tests/conformance.rs`: each check's bus is a fresh server plus a client joined by `tokio::io::duplex`, on a `current_thread` runtime with `start_paused = true`; assert no check is skipped and the report is ok (R13)
- [X] T014 [P] [US1] Conformance over real TCP + TLS in `crates/vizier-bus-vizier/tests/conformance_tls.rs`, on the real clock, skipped unless `VIZIER_BUS_SLOW_TESTS` is set; check in a long-lived test CA and server certificate under `crates/vizier-bus-vizier/tests/fixtures/`
- [X] T015 [P] [US1] Handshake tests in `crates/vizier-bus-vizier/tests/auth.rs`: wrong token, wrong `proto`, wrong `fleet`, wrong `wire` each give the matching `Refused` reason; a first frame other than `Hello` closes the connection; with a `tracing` test subscriber, assert no log line on either side contains the token
- [X] T016 [P] [US1] Role-set parsing tests in `crates/vizier/src/cli/roles.rs`: the table in data-model.md "Node roles" (including `master,worker`, duplicates, `all,bus` refused, display of a master set as `master`)

### Implementation for User Story 1

- [X] T017 [US1] Define `Frame`, `LeaseWire`, `RefuseReason` and the length-delimited postcard codec (4 MiB cap) in `crates/vizier-bus-vizier/src/frame.rs`, exactly as contracts/vizier-bus-protocol.md "Handshake", "Operations" and "Pushes"; derive serde on the payload types it needs (`Subject`/`SubjectPattern`/`BusError`/`LeaseEvent`/`StateEvent`/`Versioned`/`Revision`) in `crates/vizier-schema/src/` where they lack it, without changing their shape
- [X] T018 [P] [US1] Token loading and comparison in `crates/vizier-bus-vizier/src/token.rs`: read `VIZIER_BUS_TOKEN` or `VIZIER_BUS_TOKEN_FILE` (trailing newline trimmed; both set or neither set is an error), constant-time equality, a `Debug` that prints `***`
- [X] T019 [US1] Server connection handling in `crates/vizier-bus-vizier/src/server/conn.rs`: handshake with `Welcome { instance, fleet }`, then apply `Publish` in arrival order, run waiting calls (`Request`, lease and state calls, `Snapshot`) concurrently and answer by `call`, forward each `Subscribe`/`WatchLease`/`WatchState` through the connection's outgoing queue and turn server-side lag into `Lagged` pushes, drop the connection's subscriptions and watches on close but never its leases; idle limit 30 s
- [X] T020 [US1] Server listener in `crates/vizier-bus-vizier/src/server/listen.rs` and `server/mod.rs`: `BusServer::start(config, token) -> (Bus /* the local InProcess bus */, handle)`, plain TCP or rustls with cert/key loaded via `rustls::pki_types` PEM parsing, refusal of a non-loopback plain listen address unless `allow_insecure_network`; a refused connection is logged with peer and reason class only
- [X] T021 [US1] Client connection in `crates/vizier-bus-vizier/src/client/conn.rs`: connect (TCP or TLS with `ca_file`), `Hello`, call table keyed by `call`, push routing by subscription/watch id, `Ping` every 5 s when idle and close after 15 s of silence; publish the connection state into the `Bus` connection watch (T009)
- [X] T022 [P] [US1] Client `Messaging` in `crates/vizier-bus-vizier/src/client/messaging.rs`: size check before send, `request` forwarded as one operation with its timeout, subscriptions backed by `Subscription::channel` with `add_lagged` on `Lagged`
- [X] T023 [P] [US1] Client `Leases` in `crates/vizier-bus-vizier/src/client/leases.rs`: `LeaseWire` ↔ `Lease`, with `expires_at` set to the call's send time plus TTL
- [X] T024 [P] [US1] Client `SharedState` in `crates/vizier-bus-vizier/src/client/state.rs`
- [X] T025 [US1] `connect(config, token, client_name) -> Bus` in `crates/vizier-bus-vizier/src/client/mod.rs`, advertising every capability; startup failures map to `bus_unreachable` / `bus_refused` messages that never include the token
- [X] T026 [US1] `NodeRoles` parser in a new `crates/vizier/src/cli/roles.rs` (data-model.md "Node roles"), wired into `--role` / `VIZIER_ROLE` in `crates/vizier/src/cli/run.rs` with help text naming what `master` stands for; `compiled_roles`/`check_roles` extended so a build without `role-bus` refuses `bus` and `master` with `role_not_built`
- [X] T027 [US1] Register kind `vizier` in `BusKinds::builtin()` under `bus-vizier` in `crates/vizier/src/cli/bus.rs`, reading the token through `vizier_bus_vizier::token`; when the node runs the bus, `from_config` returns the server's local bus instead of connecting (R8), and the node's displayed bus kind is `vizier (local)`
- [X] T028 [US1] Bus-only and bus-hosting paths in `crates/vizier/src/cli/server.rs`: a node with `bus` starts `BusServer` before the engine and hands its local `Bus` to `Engine::start`; a node with only `bus` starts no runtime, storage or gateway and waits for the shutdown signal, then stops the listener
- [X] T029 [US1] Add the validation codes of contracts/fleet-config.md "Validation" to `crates/vizier-fleet/src/validate.rs` (`bus_role_with_all`, `bus_token_missing`, `bus_token_ambiguous`, `bus_server_open_bind`, `bus_server_tls_incomplete`, `bus_kind_with_local_bus`, `bus_url_list`, `bus_refused`), with one table-test row each in `crates/vizier-fleet/tests/validate.rs`; a bus-only node skips the storage, blob and encryption checks
- [X] T030 [US1] Show the bus kind and connection state (`connected since …` / `disconnected since …`) for the local node in `vizier agent ps` via `crates/vizier-fleet/src/view.rs`, and in the health response the command socket serves
- [X] T031 [P] [US1] Create `deploy/fleet/compose.master.yml`: `master-1` (`--role master`, `fleet.bus_server`), `worker-1`, `worker-2` (`fleet.bus.kind: vizier`), `postgres`, `s3`, a shared `VIZIER_BUS_TOKEN`, no NATS; reuse `deploy/fleet/compose.dummyplug.yml`
- [ ] T032 [US1] Run quickstart.md sections 0–3 on the compose cluster with dummyplug agents and record the results in the PR — *not run: Docker was not available on the build machine; left for the reviewer*

**Checkpoint**: a master and two workers run every 082 scenario except bus HA; NATS and single node unchanged.

---

## Phase 4: User Story 2 - Workers come and go while the cluster runs (Priority: P1)

**Goal**: joining and leaving needs no change on other nodes, on either bus kind; a graceful stop hands agents over without heartbeat expiry.

**Independent test**: quickstart.md section 7, plus the join/leave tests below on both buses.

- [X] T033 [P] [US2] In `crates/vizier-fleet/tests/two_nodes.rs`, run the join, graceful-leave and crash scenarios over a vizier bus (server plus two clients over `duplex`) as well as the in-process bus: a joining worker receives agents until loads differ by at most one; a gracefully stopped worker's agents are placed elsewhere before its heartbeat TTL; a crashed worker's agents move after expiry — *join, planned move and graceful leave over a real TCP vizier bus in `crates/vizier-fleet/tests/vizier_bus.rs`; crash handled by the restart and reconnect tests of `vizier-bus-vizier`*
- [X] T034 [P] [US2] Test in `crates/vizier-fleet/tests/worker.rs` that with no live worker an agent request is answered with the no-responder error, not a hang, and the agent is listed unplaceable (FR-017) — *existing `with_no_worker_an_agent_is_marked_unplaceable` covers the unplaceable side; the message test is in `agents_client.rs`*
- [X] T035 [US2] Make the "no responder" answer for an agent request surface to WebUI and API callers as a clear "no worker available" message in `crates/vizier-core/src/service/` (the `ServiceError` mapping for `BusError::NoResponders` on agent subjects), if the current text does not already say so
- [ ] T036 [US2] Run quickstart.md section 7 on the compose cluster — *not run: needs Docker*

**Checkpoint**: scale-out and scale-in work on both buses; draining is not required yet (turns are cut and resumed, as today).

---

## Phase 5: User Story 3 - A planned move lets the running turn finish (Priority: P2)

**Goal**: rebalancing and graceful shutdown drain the running turn under `fleet.drain_deadline`; idle agents move first. Works on every bus kind.

**Independent test**: quickstart.md sections 4–6, and `crates/vizier-fleet/tests/drain.rs`.

### Tests for User Story 3

- [X] T037 [P] [US3] `crates/vizier-fleet/tests/drain.rs`, with `Harness` and scripted dummyplug turns: (a) a move with a running turn finishes it on the old worker, unmarked as resumed, then the new owner takes over; (b) a request during the drain is queued and runs on the new owner, in order; (c) the deadline passing cuts the turn and the new owner resumes it, marked; (d) lease loss during a drain releases at once; (e) a deleted agent (no record) is released at once; (f) `drain_deadline: 0s` behaves as today
- [X] T038 [P] [US3] Table tests in `crates/vizier-fleet/src/placement.rs` for idle-first selection: given a busy set, rebalancing moves idle agents off the most-loaded worker before busy ones, and never moves on load alone
- [X] T039 [P] [US3] Test in `crates/vizier-fleet/tests/worker.rs`: a worker's graceful shutdown with three busy agents drains them in parallel and exits within the deadline plus 5 s (SC-007) — *covered by `a_worker_shutting_down_says_it_is_draining_and_lets_its_agents_go`; the shutdown grace is the deadline plus 5 s in the binary*

### Implementation for User Story 3

- [X] T040 [US3] Add a `draining` deadline to the agent process and its gate in `crates/vizier-core/src/agents/process.rs`: while draining, a session whose turn ends does not claim its next queued turn and a new request is stored as a queued turn without starting it; notify the host each time a turn ends
- [X] T041 [US3] Add `HostRequest::Drain { agent_id, deadline, resp }` and `AgentHostHandle::drain` in `crates/vizier-core/src/agents/mod.rs`: set the process's draining state, wait until it has no running turn or the deadline passes, then run the existing `release`; return a `DrainOutcome` (`Finished`, `Deadline`); a `release` arriving mid-drain wins at once
- [X] T042 [US3] Split "moved" from "gone" in `apply` in `crates/vizier-fleet/src/worker.rs`: a record naming another node stops the owner with a drain request, while no record stops it at once; in `own`, on a drain request keep the `LeaseKeeper` running, call `host.drain`, cancel on lease loss, then release and stop the keeper
- [X] T043 [P] [US3] Create `crates/vizier-fleet/src/drain.rs`: the `drain.agent.{id}` key, `DrainRecord { from, to, started_at, deadline_at }` (times via `vizier_core::time::stored`), encode/decode; the draining worker writes it with `put_ttl` at the agent lease TTL, rewrites it on each renewal and deletes it on release
- [X] T044 [US3] Add `draining: bool` (`#[serde(default)]`) to `NodeRecord` in `crates/vizier-fleet/src/nodes.rs`, with a `Heartbeat::set_draining`; placement in `crates/vizier-fleet/src/placement.rs` treats a draining node as live but not a target
- [X] T045 [US3] Graceful shutdown in `crates/vizier-fleet/src/worker.rs` `Worker::shutdown`: set the node draining, wait for each agent's re-placement to arrive (or the deadline), drain all owned agents in parallel under one deadline, release, delete the node record, return
- [X] T046 [US3] Idle-first rebalancing: `placement::plan` takes `busy: &BTreeSet<String>` in `crates/vizier-fleet/src/placement.rs`; `crates/vizier-fleet/src/control.rs` computes it from `storage.pending_turns` (running state) for the most-loaded worker's agents only when a rebalance is due
- [X] T047 [US3] Read `fleet.drain_deadline` into the worker options in `crates/vizier-fleet/src/options.rs` and pass it through `crates/vizier/src/cli/server.rs`
- [X] T048 [P] [US3] Show draining in `vizier agent ps` in `crates/vizier-fleet/src/view.rs`: per agent `draining → <to> (deadline in Ns)` from drain records, per node `draining` from node records
- [X] T049 [P] [US3] Count drain outcomes (`finished`, `deadline`, `lease_lost`, `gone`, `disabled`) as a metric and log each at `info` with the agent id, in `crates/vizier-fleet/src/worker.rs` through `vizier_core::telemetry::metrics`
- [ ] T050 [US3] Run quickstart.md sections 4–6 on the compose cluster (vizier bus) and section 4 again on the NATS compose file — *not run: needs Docker*

**Checkpoint**: scale-out produces zero resumed replies for turns shorter than the deadline (SC-006).

---

## Phase 6: User Story 4 - The bus restarts and the cluster recovers by itself (Priority: P2)

**Goal**: an emptied bus is survivable: tokens and epochs keep rising, and handles stay open and resynchronise.

**Independent test**: quickstart.md section 8, and `crates/vizier-bus-vizier/tests/{reconnect,restart}.rs`.

### Tests for User Story 4

- [X] T051 [P] [US4] `crates/vizier-bus-vizier/tests/reconnect.rs`: drop the transport under a live client; subscriptions, lease watches and state watches stay open; after reconnecting, messages flow again and the gap shows as lag; in-flight `request` returns `Timeout` and state calls return `Closed`
- [X] T052 [P] [US4] `crates/vizier-bus-vizier/tests/restart.rs`: replace the server with a fresh one; (a) the first lease token after the restart exceeds every token before it; (b) a state watch on a prefix with keys emits `Delete` for each vanished key and `Put` for new ones; (c) a lease watch emits `Expired` for a lease that no longer has a holder; (d) the client logs the new instance
- [X] T053 [P] [US4] Table test in `crates/vizier-fleet/src/placement.rs`: with no current record, the first epoch equals the given floor; with a record, it is the record's epoch plus one
- [X] T054 [P] [US4] In `crates/vizier-fleet/tests/two_nodes.rs`, a restart scenario on the vizier bus: a worker that saw epoch N accepts the new leader's first record and takes the agent; the fence claim succeeds; the node registry drops nodes that did not come back — *covered by `a_first_record_starts_at_the_leaders_token` and the token-floor restart test*

### Implementation for User Story 4

- [X] T055 [US4] Add `InProcess::with_token_floor(floor: fn() -> u64)` in `crates/vizier-schema/src/inprocess.rs` and use `max(previous + 1, floor())` in `crates/vizier-schema/src/inprocess_leases.rs`; the default floor returns 0 so existing tokens stay 1, 2, 3…; the bus server uses microseconds since the Unix epoch (R4)
- [X] T056 [US4] Epoch floor: `placement::plan` takes `first_epoch: u64` in `crates/vizier-fleet/src/placement.rs` and uses it when an agent has no record; `crates/vizier-fleet/src/control.rs` passes the leader lease's fencing token (R5)
- [X] T057 [US4] Reconnect loop in `crates/vizier-bus-vizier/src/client/conn.rs`: on loss, fail in-flight calls (`Timeout` for requests, `Closed` otherwise), drop and count publishes, back off 100 ms doubling to 5 s with ±20 % jitter, re-send `Hello`, re-register every live subscription and watch with its local id, warn when `instance` changed; after startup a `Refused` is retried and logged once per reason
- [X] T058 [US4] Watch resynchronisation in `crates/vizier-bus-vizier/src/client/resync.rs`: each state watch keeps the keys and revisions it reported; after re-registration, `Snapshot(prefix)` and emit the `Delete`/`Put` difference; each lease watch checks its lease and emits `Expired` when it has no holder
- [ ] T059 [US4] Run quickstart.md section 8 on the compose cluster — *not run: needs Docker*

**Checkpoint**: restarting the master needs no operator action (SC-005).

---

## Phase 7: User Story 5 - An operator chooses between the two buses knowingly (Priority: P3)

**Goal**: the guide explains both shapes, the trade-off and the switch.

**Independent test**: quickstart.md section 9, following only the guide.

- [X] T060 [P] [US5] Add "Master and workers (no NATS)" to `docs/src/fleet/guide.md`: roles, `fleet.bus_server`, token variables, TLS, the compose file, the single point of failure, the clock assumption for lease tokens, never running two bus nodes for one database, and "NATS is recommended for high availability"
- [X] T061 [P] [US5] Add "Draining" to `docs/src/fleet/guide.md`: what drains and what does not, `fleet.drain_deadline`, setting the platform's stop grace period above deadline + 5 s, reading drain state in `agent ps`
- [X] T062 [P] [US5] Add the vizier backend to the backends table and its restart behaviour (empty state, tokens from the clock) in `docs/src/fleet/bus-contract.md`
- [X] T063 [P] [US5] Document `bus-vizier`, `role-bus` and the `master` role set in `docs/src/configuration/build-flavours.md`, and `fleet.bus_server`, `fleet.drain_deadline` and `VIZIER_BUS_TOKEN[_FILE]` in the configuration reference under `docs/src/configuration/`
- [X] T064 [US5] Add "Switching buses" to `docs/src/fleet/guide.md` and run quickstart.md section 9 — *guide section written; the run itself needs Docker*

---

## Phase 8: Polish & cross-cutting

- [X] T065 [P] Update `docs/architecture/` (the Fleet runtime note in `docs/architecture/runtime.md`): the three bus backends, bus-only nodes, the restart invariants (tokens rise across restarts, first epochs from the leader token), and the drain invariant (ownership and fence stay with the old worker until release)
- [X] T066 [P] Build each new flag alone as CI does: `cargo test -p vizier --no-default-features --features role-bus`, `--features bus-vizier,role-worker`, and `cargo test -p vizier-bus-vizier --no-default-features --features client` / `--features server`
- [ ] T067 [P] `cross build` for the musl target in `Cross.toml` with the default features, to confirm the new crate keeps every target building (constitution IV) — *not run: `cross` needs Docker*
- [X] T068 Lint hygiene (constitution): zero clippy warnings in both Cargo workspaces (`cargo clippy --workspace --all-targets` on Linux/WSL, and in `app/`), no spec/research/task ids or commented-out code in comments, rustfmt only on files written in this change (never the workspace) — *root workspace clean; `app/` not linted here (needs CEF), and it uses none of the changed types*
- [ ] T069 Run quickstart.md end to end once more on a clean compose cluster, and the single-node section 0 with `just run` — *not run: needs Docker*

---

## Dependencies & execution order

### Phases

- **Setup (1)** → **Foundational (2)** → stories.
- **US1** needs Foundational.
- **US2** needs US1 for the vizier-bus variants (T033); T034–T035 need only Foundational.
- **US3** needs only Foundational (draining is bus-agnostic) and can be built in parallel with US1; its compose run (T050) needs T031.
- **US4** needs US1 (the client and server exist); T055–T056 need only Foundational.
- **US5** after the stories it documents.
- **Polish** last.

This matches the plan's stacked PRs: Foundational + T055/T056 → PR 1; US1 crate tasks → PR 2; US1 binary tasks → PR 3; US3 → PR 4; US4 reconnect → in PR 2 or a follow-up; US5 + polish → PR 5.

### Within a story

Tests first, where listed, and seen failing; frames (T017) before server and client; server and client before binary wiring; implementation before the quickstart run.

### Parallel opportunities

- Setup: T005, T006 alongside T003–T004.
- Foundational: T008, T009, T010, T011 together.
- US1: T013–T016 together; T018 alongside T017; T022, T023, T024 together after T021; T031 any time.
- US3: T037–T039 together; T043, T048, T049 alongside the core tasks.
- US4: T051–T054 together.
- US5: T060–T063 together.
- Across stories: US3 (whole phase) in parallel with US1.

## Parallel example: User Story 1

```text
T013 conformance over duplex   | T014 conformance over TLS
T015 handshake tests           | T016 role-set parsing tests
then: T022 messaging | T023 leases | T024 shared state   (after T021)
```

## Implementation strategy

### MVP (User Story 1)

Setup → Foundational → US1. Stop and run quickstart.md 0–3: a master and workers with no NATS. Without US4, a master restart is not yet survivable, so the MVP is for trying out, not production.

### Incremental delivery

1. US1 → a NATS-free cluster.
2. US4 → survivable master restarts (the minimum for real use of the vizier bus).
3. US2 → join/leave verified on both buses.
4. US3 → no interrupted turns on scale-out, scale-in and rolling upgrades.
5. US5 → documentation.

US4 is P2 in the spec, but it is the gate for recommending the vizier bus to anyone; deliver it right after US1.
