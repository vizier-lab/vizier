# Feature Specification: Fleet cluster roles

**Feature Branch**: `082-fleet-cluster-roles`

**Created**: 2026-12-13

**Status**: Draft

**Input**: User description: "can we complete 165 to 173? skip 172 for now — https://github.com/vizier-lab/vizier/issues/159" (the Fleet epic #159: the network bus #165, the control role #166, the channels role #167, the worker role #168, the HTTP gateway on the bus #169, the gRPC gateway #170, configuration, validation and operations #171, and build capabilities with WebUI feature gating #173. Load and chaos verification, #172, is out of this feature.)

## Context

Vizier today runs as one process on one machine. The Fleet epic runs the *same* binary as a cluster by splitting it into roles (`gateway-http`, `gateway-grpc`, `worker`, `channels`, `control`) that talk over a network bus and share one database and one blob store. The groundwork is done: role selection and the always-yes gate (#161), the bus contract and its in-process backend with a conformance suite (#162), the agent service seam (#163), and row ownership, fencing and lease-based recovery (#164). Each role exists today as a skeleton that `vizier run --role <role>` refuses to start.

This feature turns the skeletons into working roles over a real network bus, makes a cluster refuse configurations that cannot work, makes it observable, and lets the WebUI show only what the server it talks to was built with. Single node (`--role all`, the default) and the desktop app stay exactly as they are.

The decisions already recorded on #159 and its sub-issues are inputs to this spec, not open questions: the bus is NATS (core + KV, no JetStream), at-most-once with durability in the database; one owner worker per agent; one reader per bot token; one control leader plus standby; any gateway serves any socket; authorization lives in the core service layer; every node of a cluster is built with the same features; projects are not supported in a cluster; rate limiters are per node; worker caching and capability-based placement come after this feature.

## User Scenarios & Testing *(mandatory)*

The users are the **operator** who deploys and runs a cluster, the **people** who chat with agents through the WebUI, Discord or Telegram, **other software** that drives vizier over gRPC, and the **self-hoster** running a lean single-node build. Their experience is the test.

### User Story 1 - An operator runs vizier as a cluster (Priority: P1)

An operator starts gateway, worker, channels and control nodes from the same binary, pointed at one bus, one database and one blob store. People use the WebUI through any gateway behind a load balancer and chat with agents exactly as on a single node: the turn runs on whichever worker owns the agent, and the reply streams back to their page, even if their page is connected to a different gateway than the one that received the message.

**Why this priority**: This is the epic's promise. Without the bus and the worker and gateway roles, nothing else in this feature is usable.

**Independent Test**: Start two gateways, two workers and one control node on the bus with a dummyplug agent. Send a message through gateway A while a second tab watches the same conversation through gateway B; both tabs receive every frame of the reply, and the reply is saved once.

**Acceptance Scenarios**:

1. **Given** a cluster with two gateways and two workers, **When** a person sends a message through gateway A, **Then** the turn runs on the agent's owner worker and the reply streams to every open page on that conversation, on gateway A or B.
2. **Given** a page that loses some frames of a reply in transit, **When** it receives later frames or reloads, **Then** it shows the complete reply, repaired from saved history.
3. **Given** a cluster, **When** the operator compares the WebUI and the API to a single-node install of the same version, **Then** they behave identically.
4. **Given** an agent with a client tool declared by a page on gateway A, **When** the agent calls that tool from a worker, **Then** the call reaches that page on gateway A and its answer returns to the worker.

---

### User Story 2 - Work survives the loss of a worker (Priority: P1)

A worker node dies mid-turn. Control notices the worker is gone and gives its agents to the remaining workers. The new owner resumes each running turn from its last saved step; queued messages run in their original order. If the old worker was only paused and wakes up, it stops on its own and cannot write anything.

**Why this priority**: Surviving the loss of a machine is the reason to run a cluster at all.

**Independent Test**: With two workers and a dummyplug agent mid-turn on worker A, stop worker A. The agent moves to worker B within the lease time, the turn finishes from its last saved step with no saved step repeated, and a message queued behind it runs afterwards.

**Acceptance Scenarios**:

1. **Given** worker A owns an agent with a turn in progress, **When** A stops renewing its lease, **Then** control assigns the agent to another worker, which resumes the turn from its last saved step and marks the reply as resumed.
2. **Given** worker A loses its lease but keeps running, **When** it notices the failed renewal, **Then** it stops the agent immediately and does not resume the turn itself.
3. **Given** a new worker joins, **When** control rebalances, **Then** agents move only because a worker joined or left, never because of load alone.
4. **Given** an agent whose configuration changes, **When** the operator updates, restarts or deletes it, **Then** the change reaches the agent's current owner and any aborted turn resumes on the next instance.

---

### User Story 3 - Scheduled work fires exactly once, even across a control failover (Priority: P1)

Two control nodes run; one is the leader. The leader fires cron tasks, one-shot tasks and dreams, runs the retention purge and the notification projection, and places agents. When the leader dies, the standby takes over within the lease time and continues without firing anything twice or skipping anything due.

**Why this priority**: A cluster that double-fires a scheduled task or drops a dream is worse than a single node.

**Independent Test**: Run two control nodes with scripted workers. Schedule a one-shot task just after the moment the leader is stopped. The standby becomes leader within the lease time, the task fires once, and is recorded once.

**Acceptance Scenarios**:

1. **Given** two control nodes, **When** the leader stops renewing its lease, **Then** it stops all leader work immediately, and the standby takes over after the lease expires.
2. **Given** a task due during a failover, **When** the new leader starts, **Then** the task fires exactly once and its run is recorded exactly once.
3. **Given** a running task run owned by the old leader, **When** the new leader takes over, **Then** it is recovered once under the ownership rules already in place.
4. **Given** an agent that no worker can run, **When** the operator checks health, **Then** the agent is listed as unplaceable.

---

### User Story 4 - Each bot has exactly one reader across the cluster (Priority: P2)

An operator runs one or more channels nodes. Each Discord or Telegram integration is read by exactly one channels node at a time; if that node dies, another takes the reader over. A person writing to the bot gets the reply in the same chat, whichever worker produced it, and background reports and reactions reach the right chat too.

**Why this priority**: Bots are a main way people reach agents, but a cluster serving only the WebUI is already useful.

**Independent Test**: Run two channels nodes against a fake Discord endpoint with one integration. Exactly one connection exists; stop the holder and exactly one connection exists again on the other node within the lease time. A reply from a scripted worker reaches the fake chat.

**Acceptance Scenarios**:

1. **Given** two channels nodes and one bot token, **When** both are running, **Then** exactly one of them holds the reader.
2. **Given** a channels node built without Telegram, **When** a Telegram integration is enabled, **Then** that node never tries to read it.
3. **Given** a reader whose token is rejected by the platform, **When** it fails fatally, **Then** it is marked failed and not retried until the token changes, as on a single node.
4. **Given** reader health, **When** a person opens agent health from any gateway, **Then** it shows each channel's state as reported by the node holding it.

---

### User Story 5 - A cluster refuses configurations that cannot work, and is observable (Priority: P2)

An operator who starts a cluster node with a local database, no bus, a generated encryption key, a mismatched version or a different build is refused at startup with a clear message that names the problem and contains no secret. Once the cluster runs, `vizier agent ps` and health show nodes, roles, lease holders, where each agent runs, unplaceable agents and channel reader holders. Traces follow a turn across gateway, bus and worker.

**Why this priority**: Clusters fail in ways a single node cannot; without refusal and visibility, operators cannot run one safely.

**Independent Test**: Start a worker role against SQLite, then without a bus, then without an encryption key, then with a different protocol version: each refuses before writing anything, with a message naming the cause. A docker-compose example brings up a working cluster end to end.

**Acceptance Scenarios**:

1. **Given** any role other than `all`, **When** storage is not the shared database and blob store, the bus is missing or unreachable, or the encryption key does not come from the environment or a key file, **Then** the node refuses to start, naming what is missing, before any write.
2. **Given** a node whose protocol or database schema version differs from the cluster's, **When** it starts, **Then** it refuses to join with a message naming both versions.
3. **Given** a node built with a different feature set from the cluster, **When** it registers, **Then** it is refused with a message naming the difference.
4. **Given** a running cluster, **When** the operator runs `vizier agent ps` against any node, **Then** it lists nodes, roles, lease holders, agent placement, unplaceable agents and channel reader holders.
5. **Given** a configuration error mentioning a credential, **When** it is reported, **Then** no password, token or key appears in the message, logs or traces.

---

### User Story 6 - The WebUI shows only what the build can do (Priority: P2)

A self-hoster runs a lean build without, say, Docker shells, voice or Discord. The WebUI does not show those options anywhere. If a request needing a missing feature reaches the server anyway, it is refused with an error that names the feature to build with. The default build shows everything, as today, and the desktop app reflects the desktop build.

**Why this priority**: Independent of the bus work and useful on a single node today; it also feeds the cluster's same-build check.

**Independent Test**: Build without the Discord feature. The integration picker does not offer Discord; creating a Discord integration through the API is refused with `capability_unavailable` naming the feature.

**Acceptance Scenarios**:

1. **Given** a build without a feature, **When** a person opens any screen that would offer it, **Then** the option is not shown at all (no disabled placeholder).
2. **Given** a build without a feature, **When** a request to create or update an agent, integration or provider setting needs that feature, **Then** the server refuses it with `capability_unavailable` naming the build flag, through HTTP, gRPC and the desktop app alike.
3. **Given** the default build, **When** a person uses the WebUI, **Then** every option is shown as today.
4. **Given** any client, **When** it asks the server for its capabilities, **Then** it receives the capability names, the vizier version and the build flavour.

---

### User Story 7 - Other software drives vizier over gRPC (Priority: P3)

A developer integrates vizier into their own system through gRPC: the same operations as the HTTP API, each a typed call with typed messages, and chat as a typed two-way stream. Authentication is either required (same accounts, API keys and permissions as HTTP) or off for a trusted network, chosen in config.

**Why this priority**: Valuable for integrators, but people and bots are served without it.

**Independent Test**: Run every conformance vector through gRPC and compare it with the recorded REST baseline; with auth on, an unauthenticated and a revoked caller are refused.

**Acceptance Scenarios**:

1. **Given** the gRPC gateway with auth required, **When** a caller without valid credentials, or whose access was just revoked, calls any operation, **Then** it is refused, with revocation taking effect on the next call.
2. **Given** the gRPC gateway, **When** a caller opens a chat stream and sends a message, **Then** it receives the same frames a WebSocket client would.
3. **Given** auth set to none, **When** the gateway is asked to listen on a non-loopback address without an explicit override, **Then** it refuses to start.
4. **Given** an error from the service layer, **When** it is returned over gRPC, **Then** its kind maps to one status code, matching the HTTP error envelope.
5. **Given** a build without the gRPC gateway feature, **When** it is compiled and tested, **Then** it still builds and passes.

### Edge Cases

- The bus loses its connection: after the safety window every lease the node holds counts as lost, and leased work stops; nothing continues on a lease that cannot be renewed.
- One node of a three-node bus cluster dies: no lease is lost spuriously beyond its expiry, and two holders never exist at once.
- A request is sent to an agent with no owner (between leases): the caller gets a typed "no responder" error rather than hanging, and the client retries or reports it.
- A message larger than the bus payload limit: it is refused by the contract; attachments and artifacts go through the blob store and the bus carries ids.
- A paused worker wakes after takeover: its writes are refused by fencing and it stops.
- Every worker is gone: agents are reported unplaceable; messages to them are refused with a clear error, not lost silently.
- A worker joins while turns run: existing agents stay where they are unless rebalancing on join moves them; a moved agent's turns abort and resume on the new owner.
- A gateway dies mid-stream: the page reconnects to another gateway and repairs missing frames from history.
- A deferred client tool call with no socket open: it is delivered to the first socket that opens on the session, claimed once across all gateways.
- A Discord or Telegram integration is added, changed or removed while running: readers are reconciled across the cluster from the change event and from storage.
- Local models: each worker downloads them on first use; the cost is documented.
- An agent in a project (a folder on one machine): refused in a cluster, with a clear reason.
- A cluster node finds a generated encryption key on disk: it is not used.
- The capabilities endpoint is called before login: it answers, since it holds nothing sensitive.

## Requirements *(mandatory)*

### Functional Requirements

**Network bus (#165)**

- **FR-001**: The system MUST provide a network implementation of the bus contract (messaging, leases, shared state) that passes the same conformance suite as the in-process implementation.
- **FR-002**: Requests MUST time out with the caller's timeout and report "no responder" as a distinct error; message headers MUST carry the envelope version and trace context.
- **FR-003**: Leases MUST support acquire with expiry, renew, release and watch, with a fencing token that increases on every change of holder; a failed renewal MUST surface as "lease lost" to the holder.
- **FR-004**: Shared state MUST support get, put, compare-and-swap, delete and watch, with expiry where requested.
- **FR-005**: After a lost bus connection exceeds the safety window, the node MUST treat every lease it holds as lost.
- **FR-006**: Bus connection settings MUST be part of the fleet config; credentials MUST come only from the environment or a file, never from serialized config or command-line arguments.
- **FR-007**: The project MUST ship per-role subject-permission templates generated from the role contract files, so a role can reach only the subjects its contract names.
- **FR-008**: A new bus backend MUST be addable as one module plus one registration, without changing callers.

**Control role (#166)**

- **FR-010**: Control nodes MUST compete for the leader lease; only the holder runs the scheduler (cron, one-shot, dreams), retention purge, notification projection, migrations, catalogue refresh and agent placement.
- **FR-011**: A leader that fails to renew MUST stop all leader work immediately; a standby MUST take over after the lease expires.
- **FR-012**: Task runs and dream cycles MUST be dispatched to the agent's owner over the bus and recorded exactly once per firing, including across a failover.
- **FR-013**: Control MUST keep a registry of workers from their heartbeats (node id, protocol version, load) and assign each agent to the least-loaded worker by granting its agent lease.
- **FR-014**: Control MUST rebalance only when a worker joins or leaves, and reassign a lost worker's agents.
- **FR-015**: Agent create, update, delete and restart MUST be delivered to the agent's current owner.
- **FR-016**: Agents with no eligible worker MUST be reported as unplaceable in health.

**Channels role (#167)**

- **FR-020**: For each enabled channel integration whose kind the node was built with, channels nodes MUST compete for a per-integration reader lease; only the holder runs that reader.
- **FR-021**: A reader that loses its lease MUST stop immediately; the existing restart-with-backoff and fatal-error rules MUST be kept.
- **FR-022**: Readers MUST reconcile against storage and integration-change events received over the bus.
- **FR-023**: A reader MUST send each incoming message to the agent's owner over the bus and deliver replies, background reports and reactions produced on any worker to the right chat.
- **FR-024**: Reader health MUST live in shared state with a short expiry so any gateway can report it.
- **FR-025**: Only the reader's lease holder MUST sync platform commands; side-chat memory MUST stay on the reader's node and be documented as per node.

**Worker role (#168)**

- **FR-030**: A worker MUST register with control and send heartbeats, and serve only agents whose lease it holds.
- **FR-031**: On acquiring an agent lease a worker MUST build the agent, start receiving its requests, resume running turns from their last saved step and re-send queued messages in order.
- **FR-032**: On a failed renewal a worker MUST stop the agent immediately and MUST NOT resume its turns locally.
- **FR-033**: A worker MUST publish a turn's frames to the session's event stream, batching token deltas, so any gateway can serve the conversation.
- **FR-034**: Client tool calls MUST be addressed to the gateway node holding the declaring socket and answered over the bus; deferred calls MUST use the shared database record.
- **FR-035**: Setup board and health MUST move to shared state and claims to database rows; nothing an agent must see after a move may live only on a worker's disk.
- **FR-036**: Installed skills MUST be available to an agent on whichever worker owns it, because installed skills live in the shared blob store; a worker's copy on disk is only a cache, and installing or removing a skill on one node is visible to every worker.
- **FR-037**: Local models MUST download per worker on first use, documented with their cost, and be warmed at placement where possible.

**HTTP gateway (#169)**

- **FR-040**: The HTTP gateway role MUST serve the REST API, WebSocket and WebUI using the remote agent client; single node MUST keep its in-process path unchanged.
- **FR-041**: The chat socket MUST send a person's turn to the agent's owner over the bus and subscribe to the session's event stream for the socket's lifetime, so any gateway can serve any socket.
- **FR-042**: Health, `agent ps`, setup state and other agent-side reads MUST come from storage, shared state or the bus, never a gateway's local memory.
- **FR-043**: Gateways MUST NOT cache authorization; a network gateway MUST keep refusing desktop principals.
- **FR-044**: The existing API conformance suite MUST give identical answers with the bus-backed client as on a single node.

**gRPC gateway (#170)**

- **FR-050**: A gRPC gateway MUST offer the same operations as the HTTP gateway as a typed API: one typed call per operation, with typed request and response messages, served over the core service layer; chat and other streams MUST be typed streams. A generic call that carries an untyped request is not acceptable. It MUST be in the default build and removable by a build flag.
- **FR-051**: The service definition MUST be versioned, derived from the same API description as the HTTP API so the two cannot drift silently, keep field numbering stable across releases, and be checked by running every conformance vector through gRPC against the same baseline.
- **FR-052**: Service error kinds MUST map one to one onto gRPC status codes, mirroring the HTTP error envelope.
- **FR-053**: Authentication MUST be configurable as required or none; when required, the caller MUST be resolved as the HTTP gateway does, with permissions re-read per call; when none, binding a non-loopback address MUST be refused unless explicitly allowed.
- **FR-054**: The gateway MUST offer health and reflection, and TLS options.

**Configuration, validation and operations (#171)**

- **FR-060**: Any role other than `all` MUST refuse to start unless storage is the shared database and blob store, the bus is configured and reachable, and the encryption key comes from the environment or a key file; a generated on-disk key MUST never be used. Projects and desktop features MUST be refused.
- **FR-061**: Startup errors MUST name the problem and MUST NOT contain any credential.
- **FR-062**: A node MUST compare its protocol and database schema versions with the cluster's at startup and registration and refuse to join on a mismatch, naming both. The supported skew is exact match: a rolling upgrade across a protocol or schema change stops the old nodes first.
- **FR-063**: Every node MUST register its capability set; a node whose set differs from the cluster's MUST be refused, naming the difference.
- **FR-064**: Traces MUST continue across the bus and carry node, role and lease attributes; content-bearing attributes MUST stay behind the existing content-capture switch.
- **FR-065**: Metrics MUST cover bus request latency, lease renewals and losses, queue depth per agent, worker load and placement decisions.
- **FR-066**: `vizier agent ps` and health MUST show nodes, roles, lease holders, agent placement, unplaceable agents and channel reader holders, read from shared state or storage.
- **FR-067**: The project MUST ship a Fleet guide (roles, prerequisites, config reference, sizing, the three-node bus recommendation, backups and the encryption key, rolling upgrades, documented limits) and a docker-compose example for a small cluster; build-flavour docs MUST gain the role flags and a lean build per role.

**Build capabilities (#173)**

- **FR-070**: Each build feature MUST register its capability name in one registry, generated from the build; a test MUST fail if a feature has no name.
- **FR-071**: The server MUST expose its capability names, version and build flavour through an unauthenticated read-only endpoint described in the API schema.
- **FR-072**: Creating or updating an agent, integration or provider setting that needs a missing capability MUST be refused by the core service layer with `capability_unavailable`, naming the build flag, on every gateway and in the desktop app.
- **FR-073**: The WebUI MUST load capabilities once at startup through its transport seam and hide every control for a missing capability; hidden means not shown, with no disabled placeholder and no new empty state.
- **FR-074**: The audit of hard-coded WebUI options (agent form, integration kinds and addons, provider settings needing media, telemetry settings) MUST be recorded, and each gated area MUST have a test.

**Shared**

- **FR-080**: Each role MUST be startable and testable alone with only the bus and storage and a scripted peer, and MUST fill in its bus contract file.
- **FR-081**: `vizier run --role <role>` MUST start each role this feature delivers instead of refusing it.
- **FR-082**: Single-node behaviour and the desktop app MUST be unchanged.

### Key Entities

- **Node**: one running process; has an id, the roles it runs, its protocol and schema versions, its capability set and its load.
- **Lease**: exclusive, expiring ownership of a named piece of work (control leadership, one agent, one channel reader) with a fencing token.
- **Worker registry entry**: a worker's latest heartbeat as control sees it: node id, protocol version, load, last seen.
- **Agent placement**: which worker holds an agent's lease, or that the agent is unplaceable and why.
- **Session event stream**: the frames of a conversation's turns, published by the owner worker and read by any gateway or reader.
- **Reader state**: a channel integration's reader health and holder, kept in shared state with a short expiry.
- **Capability set**: the build features a node was compiled with, by name, plus version and build flavour.
- **Role contract file**: the subjects a role subscribes to and publishes, and the leases it takes; source of its bus permissions.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The same binary runs unchanged as a single node, and as a cluster with at least two gateways, two workers, one channels node and two control nodes.
- **SC-002**: Each of the five roles passes its own tests with only the bus and storage, no other role running.
- **SC-003**: The network bus passes 100% of the bus conformance suite that the in-process bus passes.
- **SC-004**: After a worker is stopped mid-turn, its agents are running on another worker within the lease time plus 10 seconds, and the turn completes with no saved step repeated.
- **SC-005**: After the control leader is stopped, the standby leads within the lease time; across 20 failovers with tasks due during each, every task fires exactly once.
- **SC-006**: At every moment of a channels-node failover, at most one reader exists per bot token, and within the lease time exactly one exists again.
- **SC-007**: A page connected to gateway B receives 100% of the frames of a turn sent through gateway A, after history repair.
- **SC-008**: Every API conformance vector answers identically on a single node, through the bus-backed HTTP gateway, and through gRPC.
- **SC-009**: Every invalid cluster configuration covered by the validation list fails at startup with a message naming the cause, and none of those messages contains a credential.
- **SC-010**: In a build missing a feature, 100% of audited WebUI areas hide its controls, and the matching server request is refused with `capability_unavailable`; the default build shows everything.
- **SC-011**: An operator new to Fleet brings up the docker-compose example and chats with an agent through it by following the Fleet guide alone.

## Assumptions

- The network bus is NATS core + KV, as decided on #159 and #165; the bus contract keeps NATS out of every caller.
- The shared database and blob store (#157), the bus contract (#162), the agent seam (#163) and ownership and fencing (#164) are in place and are built on, not changed in approach.
- Load and chaos verification (#172) is a later feature; this feature's own tests are role tests alone plus small multi-node tests, not the full chaos suite or the throughput claim.
- Placement is by load alone; capability labels, worker caching, a database-only bus and sharding an agent across workers are out of scope.
- Every node in a cluster is built with the same features, so the WebUI's capabilities are the build's own.
- Version skew is exact match, the simplest rule (FR-062); N-1 compatibility can come later.
- The capabilities endpoint needs no authentication: it holds nothing sensitive and the login page may use it.
- The WebUI part only hides existing controls and adds no new visual, so it needs no mockup; if the audit finds a place where hiding leaves an empty area that needs explaining, that area gets a mockup first.
- Rate limiters stay per node; approximate limits across the cluster are acceptable.
- Projects stay single node; local and Docker shells are documented as bound to the worker's host.
- The desktop app stays single node and keeps its in-process path.
