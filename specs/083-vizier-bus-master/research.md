# Research: Vizier bus, master role and draining

Decisions taken while planning spec 083, each with what it rests on in the code as it stands after spec 082.

## R1. The vizier bus is the in-process backend behind a socket

**Decision**: The `bus` role holds one `vizier_schema::InProcess` and serves it to remote nodes. The client backend forwards every trait call to it: `publish`, `request`, `subscribe`, the four lease calls and the six shared-state calls. The server never re-implements a rule: request/reply, no-responders, ordering, lag, lease exclusivity, TTL expiry and watches are all `InProcess` behaviour.

**Rationale**: `InProcess` is already the reference the conformance suite measures every backend against (`vizier-schema/src/inprocess.rs`), so a bus that delegates to it is correct by construction. Only what the network adds is new: framing, authentication, reconnection and resynchronisation. `request` is forwarded as one operation rather than built from a client-side inbox subscription, so `NoResponders` is decided where the subscriber table lives, exactly as in-process.

**Alternatives considered**: a NATS-compatible protocol (pointless: run NATS); building request/reply on the client from publish + an inbox (duplicates rule 4 and cannot see responders); embedding a NATS server (no Rust embedding exists, and it brings JetStream persistence we would then have to operate).

## R2. Wire: length-delimited frames over TCP, postcard-encoded, optional TLS

**Decision**: One TCP connection per node, wrapped in rustls when TLS is configured. Each frame is length-delimited (`tokio-util` `LengthDelimitedCodec`, 4 MiB cap) and holds one postcard-encoded `Frame` enum: client operations carry a call id, and the server answers with that id or pushes deliveries tagged with a subscription or watch id. The transport is generic over `AsyncRead + AsyncWrite`, so tests can use `tokio::io::duplex`.

**Rationale**: `tokio-util`, `tokio-rustls`, `rustls` and `postcard` are already in the dependency tree, so nothing new is pulled in (constitution: reviewed for weight). postcard encodes `Envelope.payload: Vec<u8>` as raw bytes, whereas JSON, which the envelope uses for its payload contents, would inflate bytes as a number array. One connection keeps a publisher's messages in order (rule 2): the server reads a connection's frames in order and publishes them in order. TCP plus our own frames avoids HTTP upgrade machinery and keeps the bus off the gateway's port, so a load balancer in front of gateways never exposes it.

**Alternatives considered**: WebSocket on the HTTP port (would put the bus behind the public load balancer); gRPC streaming via the new `vizier-grpc` (couples the bus to the gateway crate and to tonic; the bus must also run where no gateway runs); JSON frames (payload inflation).

## R3. Authentication: one shared cluster token, from the environment

**Decision**: The first client frame is `Hello { wire, fleet_protocol, token, client_name }`. The server compares the token in constant time and answers `Welcome { instance, fleet_protocol }` or `Refused { reason }`, then closes on refusal. The token comes from `VIZIER_BUS_TOKEN` or `VIZIER_BUS_TOKEN_FILE`, on both sides. It is never in `vizier.yaml`, on the command line, in a log or in an error. A refused connection is logged with the peer address and the reason class only.

The server refuses a non-loopback listen address without TLS unless `fleet.bus_server.allow_insecure_network: true`. A missing token is a startup error on both sides; there is no unauthenticated mode.

**Rationale**: It mirrors the gRPC gateway's rules (`grpc_open_bind`) and the NATS credential handling in `cli/bus.rs`. One token is enough for the target deployment (one operator, one trust domain). Per-node identities would need a credential store we do not have.

**Alternatives considered**: mTLS only (heavier for the "simple" tier; TLS client certificates can still be added later without changing the frames); no auth on loopback (a worker on the same host is still remote).

## R4. Fencing tokens must keep rising across a bus restart

**Finding**: `CLAIM_UNDER_LEASE` (`storage/sqlite/fence.rs`) only lets a claim through when the new lease token is strictly greater than the one stored in `owner_fence`. `InProcess` starts its token counter at 1. If our bus restarted with a fresh counter, every worker's take would be refused until its tokens overtook those stored, so effectively forever. NATS escapes this because its KV keeps the lease records' revisions on disk.

**Decision**: The bus server seeds `InProcess`'s lease counter from the wall clock at start (microseconds since the Unix epoch) and takes `max(previous + 1, now)` on each acquisition. `InProcess` gains a constructor taking a token floor; the default stays 1, so single node and the desktop app are unchanged. A conformance-adjacent test restarts a server and checks that the first token after the restart exceeds every token before it.

**Rationale**: No durable state is needed (FR-009, FR-010). The only assumption is that the bus host's clock does not step back by more than the restart took, and the guide states it. Microsecond values stay far inside `i64`, the column type.

**Alternatives considered**: a token high-water file (gives the bus durable state, contradicting FR-010); asking storage for the largest stored token at bus start (the bus role must not need the database).

## R5. Placement epochs must survive an empty bus too

**Finding**: Workers keep the newest placement epoch they have seen per agent and ignore any older record (`worker.rs` `apply`). After a bus restart the control leader finds no placement records and writes epoch 1 (`placement::plan`, `next_epoch`), which a worker that had seen epoch 5 would ignore indefinitely.

**Decision**: When no record exists, the leader writes the first epoch as its own leader-lease fencing token instead of 1; later writes still add one. After R4 that token exceeds anything an earlier bus incarnation produced. On NATS the leader token is small but records persist, so `next_epoch` from the stored record still applies. `plan` takes the floor as an input and stays a pure function with table tests.

**Alternatives considered**: workers forgetting their epochs on reconnect (they cannot tell a restart from a network blip without a new signal, and forgetting on blips would let stale records through).

## R6. Reconnection keeps subscriptions and watches alive, and resynchronises

**Finding**: Roles treat a watch that ends in different ways. The worker re-watches and rescans (`worker.rs` `run`). The node registry's task ends and the registry silently freezes (`nodes.rs` `NodeRegistry::start`). The NATS backend never ends a watch on a network error; it logs the interruption and continues.

**Decision**: Like NATS, the client never ends a `Subscription` or `StateWatch` because of a disconnect. It reconnects with exponential backoff (100 ms doubling to 5 s, with jitter), re-authenticates and re-registers every live subscription and watch. Each state watch keeps the keys it has reported present. On re-registration it asks the server for a snapshot of the prefix and emits `Delete` for keys that are gone and `Put` for keys that are new or changed. Consumers therefore see an empty bus after a restart as deletions, the same as expiry. Messages lost while disconnected are counted as lag on each subscription (rule 3). Lease watches emit `Expired` when the lease has no holder after reconnecting.

While disconnected, `publish` drops the message and counts it (at-most-once); `request` fails with `Timeout`; lease and state calls fail with `Closed`. A failed `renew` already makes `LeaseKeeper` give the work up (rule 11).

**Rationale**: Consumers keep their current code path; the snapshot diff turns "the bus forgot everything" into the events they already handle (`node left`, placement deleted). This needs one extra server operation, `snapshot(prefix)`, that is not on the public `SharedState` trait.

**Alternatives considered**: ending watches on disconnect (freezes the node registry, as found); adding a reset event to `StateEvent` (changes the contract every consumer and backend must handle).

## R7. Where the code lives

**Decision**:
- A new crate, `crates/vizier-bus-vizier`, holds the frames, the client backend and the server. It depends on `vizier-schema`, `tokio`, `tokio-util`, `tokio-rustls`, `postcard`, `serde` and `tracing`, and on no other workspace crate, like `vizier-bus-nats`. Features: `client`, `server`.
- The binary registers kind `vizier` in `BusKinds` under feature `bus-vizier`, and starts the server under feature `role-bus`.
- Role sets: `bus` and `master` are binary-level names. `vizier_core::server_role::ServerRoleSet` stays the engine's five roles, so `all` keeps its meaning (the whole engine, in-process bus), and core never learns about sockets. The binary's `--role` parser produces `NodeRoles { engine: ServerRoleSet, bus: bool }`; `master` expands to the four non-worker engine roles plus `bus`.
- A node with `bus` and no engine role runs a bus-only path: it starts no runtime, opens no storage and needs no encryption key (FR-010).

**Rationale**: It keeps tokio-rustls listeners out of core (the `policy` job's rule) and leaves the engine role model alone. Adding `Bus` to `ServerRole::ALL` would have made `all` start a listener, or forced `all` to stop meaning "every role".

**Alternatives considered**: a `ServerRole::Bus` in core (see above); putting the server in `vizier-fleet` (pulls a network listener into the roles crate, whose roles depend only on trait seams).

## R8. A node that runs the bus uses it in-process

**Decision**: When `bus` is among a node's roles, the binary builds the server's `InProcess`, starts the listener on it, and hands `InProcess::bus()` to the engine as the node's bus. The node's own roles never go through the socket (FR-004). `fleet.bus` may be omitted on such a node; if present, its kind must be `vizier`. Node status reports the kind as `vizier (local)`.

## R9. Draining reuses the existing lease and placement flow

**Finding**: A move today is "the record names another node": the old worker's `apply` stops the owner task, which calls `AgentHost::release`. That aborts running turns (`agents/mod.rs` `release`). The new worker's `LeaseKeeper` already waits on `LeaseHeld` until the old holder releases. A deleted agent shows up as a missing record (`apply(agent, None)`).

**Decision**:
- The old worker distinguishes **moved** (the record names another node), which drains, from **gone** (no record), which releases at once.
- To drain, the owner task keeps its `LeaseKeeper` running and sends `AgentHost::drain(agent, deadline)`. The host marks the agent's process as draining. A session whose turn ends does not claim its next queued turn, and a new request is stored as a queued turn and not started. Requests are still answered because the owner remains subscribed to the agent's commands, so aborts, history reads and the like keep working. When no turn is running, or at the deadline, the host releases the agent as today. Lease loss during a drain cancels it and releases at once.
- Queued turns are already in storage and run by the next owner's recovery in order (spec 082 US2), so FR-021 needs no new store.
- Detached scripts, subagents and consultations are not counted as running (FR-029); `release` already leaves them for the next owner.
- Graceful shutdown: the worker writes its node record with `draining: true`. The leader treats a draining node as not live for placement, so it re-places the node's agents and every one of them drains in parallel. The worker then releases, deletes its record and exits. FR-019 holds without waiting for heartbeat expiry.
- Rebalance preference: `placement::plan` takes the set of busy agents; when moving agents off the most-loaded worker it picks idle ones first. The leader computes the set from storage (`pending_turns`, running state) only for the candidate worker's agents, and only when a rebalance is due.
- Status: a draining worker writes `drain.agent.{id}` with a TTL (renewed with the lease), holding the destination, start and deadline. `vizier agent ps` and the health endpoint read it.

**Rationale**: No change to lease semantics or to the storage fence: ownership and the agent's write fence stay with the old worker until release (FR-023), so draining cannot cause a double owner. "Moved" against "gone" falls out of the record the worker already reads, and a leader failover mid-drain changes nothing, because the drain follows the record, not the leader.

**Alternatives considered**: a two-phase handshake in placement records (`draining_from`); it adds states the leader must drive and recover, when the lease already sequences the handover. Finishing turns on the new owner (the turn would need to migrate live).

## R10. Drain deadline configuration

**Decision**: `fleet.drain_deadline`, a duration, default `60s`, read by workers. `0s` disables draining (today's behaviour). The guide tells operators to set the platform's shutdown grace period (`terminationGracePeriodSeconds`, `stop_grace_period`) above the deadline plus 5 s.

## R11. Protocol version

**Decision**: Raise `FLEET_PROTOCOL` to 2: node records gain `draining`, the `drain.agent.*` keys are new, and placement epochs change their first value. The vizier bus refuses a `Hello` with a different `FLEET_PROTOCOL`, and NATS clusters keep the existing cluster version check (`cluster.rs`).

## R12. Constitution: feature flag names

**Finding**: The constitution's flag rule lists `bus-nats` by name, not a `bus-*` family.

**Decision**: Amend the rule to `bus-*` in this change (a wording-level MINOR bump, 2.5.0 → 2.6.0), with the sync report, CLAUDE.md and `build-flavours.md` updated together. `role-bus` already fits `role-*`.

## R13. Testing

**Decision**:
- `vizier-bus-vizier/tests/conformance.rs` runs `vizier_schema::conformance::run` with each check's bus being a fresh server plus a client over `tokio::io::duplex`, on a paused-clock runtime: deterministic and fast.
- A second test does the same over real TCP with TLS (a checked-in test CA and server certificate with a long expiry under `tests/fixtures/`; `rcgen` is not in the tree and is not worth adding for a test) on the real clock; it is gated like the NATS one, behind `VIZIER_BUS_SLOW_TESTS`.
- Unit tests: auth refusal paths with no secret in output; reconnect resubscription; the watch snapshot diff; the token floor across restarts (R4); first epoch from the leader token (R5); drain outcomes (finished, deadline, lease lost, deleted); idle-first rebalancing.
- `vizier-fleet/tests/two_nodes.rs` gains a vizier-bus variant and the drain scenario.
- End-to-end, `quickstart.md`: master + two workers in docker compose with dummyplug agents; scale-out, graceful scale-in, master restart.
