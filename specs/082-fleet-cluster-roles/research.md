# Research: Fleet cluster roles

Decisions taken while planning. Each names what was chosen, why, and what was set aside. Decisions already recorded on #159 and its sub-issues (NATS core + KV, one owner per agent, one reader per token, leader + standby, same build everywhere, projects refused) are inputs and are not repeated here.

## What exists, and what that means for the roles

The groundwork already makes most of the "roles" a matter of wiring rather than new engine code:

- `VizierRuntime::start` already spawns only the subsystems of the selected `ServerRoleSet`, and the scheduler and channel readers already ask a `Gate` before working.
- `VizierTransport` already carries every agent request (`agent.{id}.req`), command (`agent.{id}.cmd`, `agents.cmd`), session event (`session.>`), integration change, inbox and app event over a `vizier_schema::Bus`; the event pump fans bus traffic into the local broadcasts. Today the bus is always `InProcess::new().bus()`, built inside `VizierTransport::new`.
- `LocalAgentsClient` reaches agents only over the bus, on the subjects a networked client uses, so the HTTP gateway's seam works across nodes as soon as the bus does.
- `AgentHost` already has `take(agent_id, config)` and `release(agent_id)`, and `recovery::recover_agent` resumes an agent's in-flight work under a claimed fence (#164).
- Agent health, setup state and tool names already live in `SharedState` (`agents/views.rs`).
- A `/api/v1/utils/capabilities` endpoint and a `useCapabilities` WebUI store already exist (they carry `apps` only).

So the work is: a network `Bus`, a way to hand it to the engine, lease-backed `Gate`s and placement in `vizier-fleet`, the few places that still assume one process, the gRPC front door, startup validation, and the build capability registry.

## R1. Handing the bus to the engine

**Decision**: `RuntimeOptions` gains `bus: Option<Bus>`; `VizierDependencies::with_kinds` passes it to a new `VizierTransport::with_bus(bus, storage)`. `None` keeps `InProcess` (single node and desktop unchanged). The binary builds the bus from config through a backend factory table and passes it in; `vizier-fleet` never constructs a backend.

**Rationale**: one injection point; core keeps depending only on the traits (`vizier-schema`), never on `async-nats`.

**Alternatives**: a global bus registry (rejected: per-agent isolation and the no-singleton rule); building NATS inside core behind a flag (rejected: the epic's rule that core depends on neither `async-nats` nor `tonic`).

## R2. NATS mapping of `Messaging`

**Decision**: `vizier-bus-nats` uses `async-nats` (official client, rustls). A `Subject` maps one to one to a NATS subject (the grammar is already a subset: tokens, `*`, trailing `>`). The NATS payload is the JSON-encoded `Envelope`; `traceparent`/`tracestate` and the envelope version are also copied into NATS headers so operators' tooling can read them. `request` uses a NATS inbox and our timeout; NATS "no responders" maps to `BusError::NoResponders`, timeout to `Timeout`. Each `Subscription` is fed by a task that `try_send`s into the existing `Subscription::channel(SUBSCRIPTION_DEPTH)`, so the lag rule (rule 3) is the shared code's, not re-implemented.

The NATS server's `max_payload` must be at least `MAX_PAYLOAD` plus envelope overhead; the backend checks the server's advertised limit at connect and refuses to start below 2 MiB (documented in the Fleet guide).

**Alternatives**: mapping envelope fields to headers only with raw payload (rejected: two encodings of the same envelope to keep in step); JetStream (excluded by #165).

## R3. Leases on NATS KV

**Decision**: bucket `vizier_leases`, one key per lease name (subject-encoded). Requires **NATS server ≥ 2.11** for per-key TTL.

- `acquire(name, ttl)`: KV `create` with per-key TTL = `ttl`; fails with `LeaseHeld` if the key exists. The value is `{holder, ttl_ms}`.
- `renew(lease)`: KV `update` with expected revision = the lease's current revision and a fresh TTL; a revision mismatch or a missing key is `LeaseLost`.
- `release`: delete with expected revision; a mismatch is not an error (already lost).
- `watch(name)`: KV watch mapped to `Acquired` (create), `Expired` (TTL purge marker) and `Released` (delete).
- **Fencing token** = the KV revision of the acquiring `create`. KV revisions are the stream sequence, strictly increasing across the whole bucket, so they are strictly increasing per name (rule 10) across expiry takeovers.

Because a renew changes the revision, the `Lease` the holder keeps carries both the token (fixed at acquire) and the current revision (moves on renew); the revision stays a backend detail inside the lease handle.

**Alternatives**: values with an `expires_at` timestamp compared by clients (rejected: clock skew between nodes decides ownership); a bucket-wide `max_age` (rejected: one TTL for leader, agents and readers, and expiry granularity tied to the bucket).

## R4. Lease loss on a lost connection

**Decision**: a lease holder renews every `ttl / 3`. A `LeaseKeeper` (in `vizier-fleet`) treats the lease as lost — and flips its gate to closed — at the first of: a renew returning `LeaseLost`, or `last_successful_renew + ttl − safety_margin` passing with no successful renew (safety margin `ttl / 4`). So a partitioned node stops before another node can acquire. Default TTLs: leader 15 s, agent 15 s, reader 15 s (configurable under `fleet.leases`).

**Rationale**: rule 11 plus the epic's "stop before the lease can expire"; the margin covers a renew in flight and scheduling delay.

## R5. Gates: one global, now also keyed

**Decision**: `runtime::Gate` gains `fn may_run_for(&self, key: &GateKey) -> bool` with a default that returns `may_run()`, where `GateKey` is `Reader(integration_id)`. `ChannelConnections::reconcile` asks `may_run_for(Reader(id))` per integration instead of one `may_run()`. `AlwaysYes` needs no change. `vizier-fleet` supplies:

- `LeaderGate`: `may_run()` reads an `AtomicBool` a `LeaseKeeper` on `lease.leader` sets.
- `ReaderGate`: keeps one `LeaseKeeper` per integration it was asked about, competing for `lease.reader.{integration}`; `may_run_for` answers from its own held set and starts competing for keys it has not seen.

Async lease work stays in background tasks; the gate itself stays a cheap synchronous read, as the existing call sites expect.

**Alternatives**: an async gate (rejected: every call site is a tick loop that already treats `false` as "not now"); a separate trait for readers (rejected: one seam is enough, the default keeps single node unchanged).

## R6. Placement and agent ownership

**Decision**: the **worker holds** `lease.agent.{id}` (it is the one that must renew); **control decides** who should hold it.

- Control writes the desired owner to `SharedState` key `placement.agent.{id}` = `{node, epoch}`.
- Each worker watches the `placement.agent.` prefix. For an agent assigned to it, it acquires `lease.agent.{id}`, claims the agent's fence with that lease token (`FenceStorage::claim(Scope::Agent, node, Some(token))`), runs `recovery::recover_agent`, then `AgentHost::take`. For an agent assigned away, or on lease loss, it calls `AgentHost::release` and does **not** resume locally.
- A worker that sees itself assigned but the lease still held by the previous owner retries acquire until the old lease expires or is released.
- Control assigns new and orphaned agents to the least-loaded live worker; on a worker **join** it moves agents one at a time from the most-loaded worker until loads differ by at most one; on a worker **leave** (heartbeat key expired) it reassigns that worker's agents. Never on load alone.
- With no live worker, the agent's placement record is `{unplaceable: "no worker"}` and health reports it.

**Rationale**: matches #164's fencing (the lease token is the fence) and keeps the single writer of placement on the leader.

**Alternatives**: control acquiring leases on workers' behalf (rejected: control cannot renew for a worker that died, which defeats the expiry); workers self-placing by racing for leases (rejected: no load balancing, no rebalancing on join).

## R7. Node registry and heartbeats

**Decision**: every node writes `node.{node_id}` in `SharedState` with a TTL (new `put_ttl`, R8) every 5 s: roles, protocol version, schema version, capability set, load (running turns, held agents), started-at. Control's worker registry and `vizier agent ps` both read the `node.` prefix. Node id: `fleet.node_id` from config, else the hostname plus a random suffix generated at start (never persisted, so a restarted node is a new node).

## R8. `SharedState` gains expiry

**Decision**: add `put_ttl(key, value, ttl) -> Revision` to `SharedState`, implemented by the in-process backend (expiry timer) and NATS (per-key TTL), with a new conformance rule: a key put with a TTL and not rewritten disappears after the TTL and `watch` reports a `Delete`. Reader state, node heartbeats and setup progress use it.

**Rationale**: FR-004 and #165 ask for "TTL where requested"; the current trait has none. One method, not a builder, keeps it lean.

## R9. Control role

**Decision**: control runs as `VizierRuntime` with the `Control` role and a `LeaderGate`; `vizier-fleet::Control` adds placement (R6) and, while leader, serves `agents.cmd` (creates: store the agent, place it, forward the create to the owner on `agent.{id}.cmd`). The fence claim on `Scope::Control` moves from `runtime.rs`'s unconditional claim to "on acquiring the leader lease, with its token", followed by `recover_control`. Migrations run only on the leader, after a schema-version check (R13); non-leaders wait for the stored schema version to match theirs before serving.

Task runs and dreams already go through the transport to `agent.{id}.req`; with a network bus they reach the owner unchanged. Exactly-once across failover comes from the `task_run` running row (the overlap lock, now carrying `owner_node`) plus the fence on `Scope::Control`, which refuses the old leader's writes.

## R10. Worker role

**Decision**: `vizier-fleet::Worker` runs `VizierRuntime` with the `Worker` role and an empty initial held set, then drives `AgentHost` from placement (R6). Frames already go to `session.{id}.events` through the event pump; token deltas are batched at 75 ms in the pump for remote subscribers only (local subscribers keep per-delta delivery). Client tool calls are addressed to `gateway.{node}.client`, the node taken from the call's `ClientBinding`.

**Skills** (decision recorded on #168): installed skills move into the blob store under `skills/global/{slug}/…` and `skills/agent/{agent_id}/{slug}/…`. A `SkillSource` trait has two implementations: `DiskSkills` (today, single node, unchanged) and `BlobSkills` (cluster), which mirrors the blob prefix into the worker's workspace cache before `discover()` and on `skill.changed` bus events. Install and remove write to the blob store first, then publish `skill.changed`. The first cluster start with an empty `skills/` prefix uploads the workspace's existing skill folders once (a temporary migration: it logs and retries, and gets a checklist entry on #82).

**Local models** download per worker on first use; placement does not warm them in this feature (documented cost; warming is after the MVP with caching).

## R11. HTTP gateway role

**Decision**: the gateway runs `VizierRuntime` with only `GatewayHttp` and the network bus, and `vizier_http::serve` as today. Because `LocalAgentsClient` and the event pump already use the bus, a socket on gateway B already receives `session.{id}.events` published by a worker. Remaining work:

- every read in the #163 audit list that still reads a local board reads `SharedState` instead (health and setup already do);
- client tools: the gateway subscribes to `gateway.{node}.client` and routes calls to the declaring socket; deferred calls use the claim row;
- `vizier agent ps` and `/health` read the node registry and placement keys;
- the conformance harness gains a mode that builds the router on a runtime whose bus is shared with a separate worker runtime (two runtimes, one in-process bus), proving the seam across processes without NATS in every test.

## R12. gRPC gateway: typed services, native handlers

**Decision**: a real typed gRPC API: one service per resource, one typed rpc per REST operation, each served by its own handler that calls `core::service` directly, as the HTTP handler does. No generic pass-through call and no routing through the HTTP router.

**Surface to cover** (measured): 203 REST operations (107 GET, 41 POST, 21 PUT, 3 PATCH, 18 DELETE), the chat WebSocket (`.../topic/{topic_id}/chat`, which also carries live voice), the inbox stream, one multipart upload (memory import) and eight routes that return raw bytes (artifacts, files, catalogue logos, integration icons, ui pages, app assets, ranges).

**1. The proto is generated from the OpenAPI document, then checked in.** `crates/vizier-grpc/tests/proto_in_sync.rs` builds the OpenAPI document (through a new `vizier_http::openapi()`; `ApiDoc` is private today) and renders `crates/vizier-schema/proto/vizier/v1/*.proto`:

- service = the operation's OpenAPI **tag** (`Agents`, `Integrations`, `Providers`, …), rpc = PascalCase **operation id**;
- request message = path parameters + query parameters + body fields; response message = the `data` of `APIResponse<T>`;
- component schemas become messages; `Option<T>` → `optional`; maps → `map<string, T>`; enums of unit variants → proto `enum`; tagged unions → `oneof`; free-form `serde_json::Value` (38 fields in core's schema today) → `google.protobuf.Value`;
- field numbers are kept stable by a checked-in `proto/vizier/v1/field-numbers.lock` (name → number): a new field gets the next number, a removed one is reserved, so regenerating never renumbers.

With `UPDATE_PROTO=1` the test rewrites the files; otherwise it fails when the checked-in proto differs from what the OpenAPI document produces. (The WebUI's `schema.d.ts` comes from the same document, today regenerated by hand from a running server; the proto gets the stricter, tested treatment.) So REST and gRPC cannot drift silently: changing a REST type changes the proto in the same PR.

Prerequisite: every `#[utoipa::path]` gets an explicit `tag` and a unique `operation_id` (none have either today, and handler names repeat: `list`, `create`, `read`, `remove`, `events`, `activity`). A test fails on a missing tag or a duplicate id. This also improves the OpenAPI document itself.

**2. Messages convert through serde, not by hand.** `vizier-grpc` compiles the proto with `prost` and `pbjson-build` (proto3 JSON mapping), so every message is `Serialize`/`Deserialize` in the same JSON shape as the core type it was generated from. A handler converts `proto request → core input type` and `core output → proto response` with one generic `convert::<A, B>()` through `serde_json::Value`, tested per message by a round-trip property test against the OpenAPI examples. Hand conversion is written only where the generic one cannot work, and each such place is listed in the contract.

**3. One handler per rpc, calling the core service.** For example `Integrations.GetIntegration` resolves the principal (auth below), converts the id, calls `vizier_core::service::integrations::get(&svc, &principal, &id)` and converts the result, mirroring `get_integration` in `vizier-http`. Where an HTTP handler does more than parse, call and wrap (patch assembly, confirmation flags, multipart parsing, range handling), that logic moves into `core::service` **first**, in its own commit, so both transports call one function (the direction of #102). The audit of such handlers is the first task of the gRPC work.

**4. Streams are typed rpcs:**

| REST / WebSocket | gRPC |
|---|---|
| chat WebSocket (`TopicConnection`) | `Chat.Stream`: bidirectional, typed `ChatClientFrame` / `ChatServerFrame` (the `VizierResponse` and `SessionEvent` messages, client tool declare/call/answer, abort, live voice audio frames) |
| inbox stream | `Inbox.Stream`: server streaming of typed `InboxEvent` |
| multipart memory import | `Memory.Import`: client streaming, first message metadata, then `bytes` chunks |
| byte downloads (8 routes) | server streaming: a `BlobHeader` (content type, length, name) then `bytes` chunks; ranges as request fields |

**5. Errors.** Every rpc returns the gRPC status mapped from `ServiceError` (table in the contract); the JSON envelope (`status`, `message`, `code`, `data`) rides along as binary metadata `vizier-error-bin` so clients see `capability_unavailable`, `token_in_use` and the other codes exactly as REST sends them.

**6. Auth** is unchanged from the earlier decision: `required` resolves `authorization: Bearer <jwt|api key>` per call exactly as `require_auth` does; `none` needs `act_as` and refuses a non-loopback bind unless explicitly allowed; a `Desktop` principal is never accepted. Authorization stays in `core::service`, so both gateways enforce the same rules by construction.

**7. Parity is tested.** The conformance harness sends every vector over REST and over the matching rpc (located through the operation id), converts the gRPC response back to JSON and compares status and envelope with the recorded baseline; `pending.txt` rules apply to both. A test also fails when an OpenAPI operation has no rpc handler registered.

**Build**: `tonic`, `prost`, `pbjson`, `tonic-health`, `tonic-reflection` in `vizier-grpc` only; `protox` compiles the proto in `build.rs` (pure Rust, no `protoc` on any target).

**Alternatives**:
- *One generic `Api.Call(method, path, json)` through the desktop dispatcher*: the first draft of this plan; rejected by review: it is not a typed API, and callers would get JSON over gRPC.
- *Typed messages whose server routes each call through the HTTP router*: typed outside, but the gRPC gateway would still depend on the HTTP layer and its envelope; rejected for the same reason.
- *Hand-written proto*: 203 operations plus their types would drift from REST; rejected in favour of generation with a checked-in, diff-tested result.
- *`protoc`*: a system dependency on every build target; rejected for `protox`.

## R13. Version and schema checks

**Decision**: a node's **protocol version** is `FLEET_PROTOCOL` (a constant in `vizier-schema`, starting at 1, raised whenever a subject, message kind or KV key changes shape; `WIRE_VERSION` is the envelope's and is checked per message). The **schema version** is the database's latest applied migration. The first node to start writes `cluster.version = {protocol, schema}` with `cas(None)`; every later node compares and refuses on any difference, naming both. Supported skew: **exact match** (spec FR-062); a rolling upgrade that changes either stops the old nodes first. The leader rewrites `cluster.version` after it applies a migration.

## R14. Capability (build) check

**Decision**: the same `cluster.version` record carries the cluster's capability set; a node whose set differs is refused naming the added and missing names.

## R15. Build capability registry (#173)

**Decision**: `vizier-core::build::FEATURES`, a `const` table of `(cargo_flag, capability_name, enabled)` built with `cfg!(feature = …)`, one row per optional flag (`channel-discord` → `channel/discord`, …). A test reads `crates/vizier-core/Cargo.toml` (via `CARGO_MANIFEST_DIR`) and fails if a feature other than `full`, `utoipa` and `telemetry`'s internal plumbing has no row. Binary-level flags (`role-*`, `gateway-grpc`, `bus-nats`) register through a second table in the binary passed to the HTTP state, so the endpoint reports the whole build.

The existing `GET /api/v1/utils/capabilities` is **extended, not replaced**: it keeps `apps` and gains `features: string[]`, `version`, `flavour` (`full`, `default` or `custom`). It moves to the public routes (no principal needed) because the login page may use it and it holds nothing sensitive. The type is named `BuildCapabilities` in core to avoid confusion with `vizier_schema::Capabilities` (the bus's).

**Refusal**: `core::service` checks capability before create/update of an integration (its kind's required flag), an agent (Docker shell → `addon/docker`; TTS/STT/voice → `provider/media`; document tools → `addon/documents`) and media provider settings, returning `ServiceError::Unprocessable { code: "capability_unavailable", message, data: {capability, flag} }` through a `ServiceError::capability_unavailable(cap)` constructor. The existing envelope in `vizier-http/src/error.rs` already carries `code` and `data`, so HTTP needs no new mapping, and gRPC and the desktop IPC get the same envelope.

**WebUI**: the store gains `features` and `has(name)`; `useCapability(name)` reads it; audited controls render nothing when absent. A server that predates the field is treated as "everything on" (today's behaviour), not "nothing".

## R16. Startup validation and secrets

**Decision**: validation runs in the binary before `VizierRuntime::start`, through `vizier_fleet::validate(&config, roles) -> Result<(), Vec<ConfigProblem>>`, so core never reads the environment to decide it. For any role set other than `all`:

- storage must be PostgreSQL and blobs S3;
- `fleet.bus` must be set, and the bus reachable within 10 s;
- the encryption key must come from `VIZIER_ENCRYPTION_KEY` or `VIZIER_ENCRYPTION_KEY_FILE`; the binary passes `KeyPolicy::External` in `RuntimeOptions`, and core refuses to generate or read `{workspace}/.runtime/encryption.key` under it;
- projects and apps are refused.

Every problem is reported at once, each naming the setting and never a value. NATS credentials come from `VIZIER_NATS_CREDS` (a creds file path) or `VIZIER_NATS_TOKEN`/`VIZIER_NATS_USER`+`VIZIER_NATS_PASSWORD`; never from `vizier.yaml` or CLI arguments, and the bus URL is logged with userinfo stripped.

## R17. Observability

**Decision**: the transport injects the current span's W3C context into `Envelope.headers` on publish/request and extracts it on receipt (behind the `telemetry` feature; without it, headers pass through untouched). Spans get `vizier.node`, `vizier.role` and, where relevant, `vizier.lease`. Metrics through the existing OpenTelemetry meter: `vizier.bus.request.duration`, `vizier.lease.renewals`, `vizier.lease.losses`, `vizier.agent.queue_depth`, `vizier.worker.load`, `vizier.placement.decisions`. Content attributes stay behind `capture_content()`.

## R18. Per-role NATS permissions

**Decision**: `vizier fleet nats-permissions [--role R]` prints a NATS authorization block per role generated from `RoleContract` (publish/subscribe allow lists, plus `$KV.vizier_leases.>` and `$KV.vizier_state.>` access for roles that take leases or write state, and `_INBOX.>` for requests). The role contracts become the single source; a test checks every subject the role code uses is in its contract.

## R19. CI

**Decision**: a `bus-nats` job in `ci.yml` starts `nats:2.11` as a service and runs `vizier-schema`'s conformance suite against `vizier-bus-nats`; a `fleet-nats-cluster` job (3-node compose) runs the failover tests on master/develop pushes and the `full-ci` label. New flags `bus-nats` and `gateway-grpc` get entries in `changes` and `full`; the `policy` job gains `cargo tree -p vizier-core -e normal` must not contain `async-nats` or `tonic`.

## R20. Delivery order

Eight sub-issues are too much for one PR. The plan lands them as stacked PRs on this branch's name, in this order: (1) core seams (bus injection, keyed gate, `put_ttl`, key policy, build registry), (2) NATS backend #165, (3) control #166 and worker #168 together (placement needs both sides), (4) HTTP gateway #169, (5) channels #167, (6) configuration and operations #171, (7) gRPC #170, itself split (see the plan's delivery list). Capabilities #173 is independent and can land any time after (1).
