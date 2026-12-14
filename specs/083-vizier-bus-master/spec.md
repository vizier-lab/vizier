# Feature Specification: Vizier bus, master role and draining

**Feature Branch**: `083-vizier-bus-master`

**Created**: 2026-12-14

**Status**: Draft

**Input**: User description: "our own bus role, that doesnt requires something like nats; a "master" role, basically a role that act as everything but worker, act as alternative yet simpler scalable deployment setup" — refined in brainstorming: NATS stays the recommended bus for high availability; master is only an alias for the existing non-worker roles plus the new bus role; PostgreSQL and S3 stay required for every cluster role; planned agent moves drain the running turn instead of cutting it.

## Context

Spec 082 made vizier run as a cluster of roles (`gateway-http`, `gateway-grpc`, `worker`, `channels`, `control`) over a network bus, and that bus is NATS. A cluster therefore needs four pieces of infrastructure besides vizier: NATS, PostgreSQL, S3-compatible storage and a load balancer. For an operator who wants "one coordinator and a few machines running agents", NATS is the piece that is new to them and that they must run, secure and upgrade.

This feature adds a third bus backend, vizier's own, served by a new `bus` role from the same binary, and a `master` role name that bundles every role except `worker` together with the bus. The simplest cluster becomes one master and any number of workers, sharing one database and one blob store.

It also closes a gap that a dynamic cluster makes visible: when an agent moves between workers on purpose (a worker joined, or one is shutting down), its running turn is cut today and restarted from its last saved step by the next owner. This feature lets the turn finish first.

Decisions taken before this spec, not open questions:

- NATS stays the recommended bus for high availability. The vizier bus is a single process with no replication; its loss stops the cluster until it returns. There is no plan to add replication to it.
- `master` is an alias with no behaviour of its own: exactly `gateway-http, gateway-grpc, channels, control, bus`.
- Storage does not change: every role other than `all` still requires PostgreSQL and S3-compatible storage. The `bus` role on its own needs neither.
- The vizier bus keeps the bus contract of spec 082 unchanged: at-most-once delivery, durability in the database, the same leases and shared state with expiry.
- Draining applies to planned moves only. A worker that loses its lease or crashes still stops at once; ownership safety depends on it.

## User Scenarios & Testing *(mandatory)*

The users are the **operator** who deploys and scales a cluster and the **people** who chat with agents while it changes shape. Their experience is the test.

### User Story 1 - An operator runs a cluster with no NATS (Priority: P1)

An operator starts one node with `--role master` and two nodes with `--role worker`, pointing the workers at the master's bus address and giving every node the same bus secret. People use the WebUI on the master and chat with agents exactly as on a single node or on a NATS cluster: turns run on the workers, replies stream back, scheduled tasks fire once, bots have one reader.

**Why this priority**: This is the feature's promise. Without a working vizier bus, master is only a shorthand.

**Independent Test**: Start a master and two workers on the vizier bus with PostgreSQL, S3-compatible storage and a dummyplug agent. Chat through the WebUI, run a scheduled task, and compare with the same steps on a NATS cluster: every observable result matches.

**Acceptance Scenarios**:

1. **Given** a master and two workers on the vizier bus, **When** a person sends a message, **Then** the turn runs on the agent's owner worker and the reply streams to every open page on that conversation.
2. **Given** the same cluster, **When** the operator runs the bus contract's conformance suite against the vizier bus, **Then** every case passes, the same as for the in-process and NATS backends.
3. **Given** a node configured with a wrong bus secret, **When** it starts, **Then** it refuses to start with a message naming the bus setting, never the secret, and the bus logs the rejected connection without the secret.
4. **Given** a master, **When** the operator lists the running roles of its node, **Then** they are exactly gateway-http, gateway-grpc, channels, control and bus.

---

### User Story 2 - Workers come and go while the cluster runs (Priority: P1)

The operator adds a worker by starting it with the bus address and secret, nothing else; no other node is reconfigured or restarted. Agents are spread onto it. Later the operator removes a worker (scale-in, a rolling upgrade); its agents move to the remaining workers. This works the same on the vizier bus and on NATS.

**Why this priority**: Scaling out and in without touching the master is what makes the master/worker shape useful.

**Independent Test**: With a master, one worker and six dummyplug agents, start a second worker: within the placement time it holds about half of the agents. Stop it gracefully: its agents return to the first worker. Repeat on NATS.

**Acceptance Scenarios**:

1. **Given** a running cluster, **When** a new worker starts with only the bus address and secret, **Then** it joins and receives agents until loads differ by at most one, with no change to any other node.
2. **Given** a worker that is stopped gracefully, **When** it shuts down, **Then** its agents are placed on the remaining workers without waiting for its heartbeat to expire.
3. **Given** a worker that crashes, **When** its heartbeat expires, **Then** its agents are placed on the remaining workers and their turns resume from the last saved step, as in spec 082.
4. **Given** a cluster whose last worker leaves, **When** a person messages an agent, **Then** they get a clear "no worker available" error rather than a hang, health lists the agent as unplaceable, and the agent runs again once a worker joins.

---

### User Story 3 - A planned move lets the running turn finish (Priority: P2)

When an agent moves on purpose, because a worker joined and the cluster rebalances or because its worker is shutting down, the worker that holds it stops taking new turns for it, lets the turn in progress finish, then hands the agent over. Messages that arrive in the meantime wait and run on the next owner in their original order. If the turn does not finish within the drain deadline, the move happens anyway and the next owner resumes the turn as it does today.

**Why this priority**: Without it every scale-out and every rolling upgrade interrupts the busiest agents mid-reply. The cluster is still correct without it, which is why it is P2.

**Independent Test**: With a dummyplug agent mid-turn on worker A and a turn that takes 10 seconds, start worker B so that rebalancing moves the agent. The reply completes on A without being restarted, a message sent during the drain runs on B afterwards, and the move completes within 10 seconds of the turn's end.

**Acceptance Scenarios**:

1. **Given** an agent with a running turn that rebalancing moves, **When** the move starts, **Then** the turn finishes on its current worker, is saved once, and is not marked as resumed.
2. **Given** an agent being drained, **When** a new message arrives for it, **Then** the message waits and runs on the next owner after the drained turn, in order.
3. **Given** a turn that is still running when the drain deadline passes, **When** the deadline passes, **Then** the agent moves and the next owner resumes the turn from its last saved step, marked as resumed.
4. **Given** a worker asked to shut down gracefully, **When** it has agents with running turns, **Then** it drains all of them at once under one deadline and exits as soon as the last one is handed over.
5. **Given** a worker draining an agent, **When** it loses that agent's lease, **Then** it stops the agent at once and does not finish the turn.
6. **Given** rebalancing must move some agents, **When** some candidate agents are idle, **Then** idle agents are moved before busy ones.

---

### User Story 4 - The bus restarts and the cluster recovers by itself (Priority: P2)

The master (and with it the vizier bus) restarts, for an upgrade or after a crash. While it is gone the workers stop running agents, because they cannot renew their leases. When it returns, every node reconnects on its own, workers are placed again and interrupted turns resume. No operator action is needed, and no saved data is lost.

**Why this priority**: The vizier bus has no replication, so its restart is a normal event that must be survivable. Recovery depends on the ownership rules of spec 082 and needs testing on this bus, not new rules.

**Independent Test**: With a master, two workers and a dummyplug agent mid-turn, restart the master. Within the reconnect time plus the lease time after it returns, the agent runs on a worker again, its turn resumes from the last saved step, and no saved step is repeated.

**Acceptance Scenarios**:

1. **Given** a running cluster, **When** the bus becomes unreachable, **Then** no worker keeps running an agent past its lease's expiry.
2. **Given** the bus returns, **When** nodes reconnect, **Then** they do so without restarting, with growing waits between attempts, and agents are placed and resumed.
3. **Given** the bus is unreachable, **When** an operator checks a node's health, **Then** it reports the bus as disconnected and since when.

---

### User Story 5 - An operator chooses between the two buses knowingly (Priority: P3)

The operator guide explains both deployment shapes: master and workers on the vizier bus for few machines and simple operations, and NATS for high availability. It states plainly what the vizier bus gives up, and how to move a cluster from one bus to the other.

**Why this priority**: Documentation, but without it operators pick the simple bus for a setup that needs high availability.

**Independent Test**: An operator who has not read the code follows the guide to run a master and two workers, then switches the same cluster to NATS by changing only bus settings and restarting.

**Acceptance Scenarios**:

1. **Given** the guide, **When** an operator reads the bus section, **Then** it says that the vizier bus is a single point of failure and NATS is recommended for high availability.
2. **Given** a cluster on the vizier bus, **When** the operator changes the bus settings to NATS and restarts every node, **Then** the cluster runs with no data migration.

---

### Edge Cases

- Two nodes both run the `bus` role and some nodes connect to each: the cluster would split into two clusters on one database. Startup validation cannot see this; each control leader's claim on the database fences the other, and the guide warns against it. Running master twice is the common way to cause it, and the guide says so.
- A node's build or protocol version differs from the bus's: the node refuses to start with both versions named, as for NATS.
- A message larger than the bus contract's size limit is refused with the same error on the vizier bus as on NATS.
- A slow subscriber falls behind: it loses messages and counts them as lag, as the contract already allows, and never slows the bus for other nodes.
- A worker shutting down gracefully while the bus is unreachable cannot hand agents over: it waits until the drain deadline at most, then exits, and its leases expire as after a crash.
- A drain is in progress when the control leader changes: the new leader continues the move rather than starting a second one.
- A drained agent's configuration is changed or the agent is deleted during the drain: the change applies to the next owner; a deleted agent is stopped at once.
- A turn waiting for a person's answer (a client tool or an approval) is being drained: it counts as running and is subject to the deadline.
- The `bus` role is started with `--role all`: refused, since `all` uses the in-process bus.
- A `worker`-only cluster with no master but a separate `bus` node and a separate `control` node: supported; master is only one way to group roles.

## Requirements *(mandatory)*

### Functional Requirements

**The vizier bus**

- **FR-001**: The binary MUST offer a `bus` role that serves the bus contract of spec 082 (messaging with request/reply and subscriptions, leases, shared state with expiry and watches) to other nodes over the network.
- **FR-002**: Nodes MUST be able to select the vizier bus as their bus kind, with the bus address, in the same configuration section used for NATS; nothing else about the cluster configuration changes.
- **FR-003**: The vizier bus MUST pass the same bus conformance suite as the in-process and NATS backends, including expiry, lease watch and no-responder cases.
- **FR-004**: Roles that run in the same process as the `bus` role MUST use it directly, without going over the network.
- **FR-005**: Every connection to the vizier bus MUST be authenticated with a shared cluster secret supplied through the environment or a file, never through the configuration file or command line, and never written to logs or errors.
- **FR-006**: The vizier bus MUST support encrypted connections, and MUST refuse to listen on a non-loopback address without encryption unless the operator explicitly allows it.
- **FR-007**: A node MUST refuse to start when the vizier bus is unreachable within the existing startup timeout, when its secret is rejected, or when its protocol version is incompatible, with the existing validation codes where they apply.
- **FR-008**: A node that loses its connection to the vizier bus MUST reconnect by itself with increasing waits, and while disconnected MUST behave as the ownership rules require (a lease that cannot be renewed is not acted on).
- **FR-009**: The vizier bus MUST keep no durable data: on restart all leases and shared state start empty, and the cluster recovers through the existing lease and placement rules.
- **FR-010**: The `bus` role MUST NOT require the database or blob store; it MUST start with only its listen address, secret and optional encryption settings.
- **FR-011**: The `bus` role MUST be rejected in combination with `--role all`.
- **FR-012**: A node's health and the cluster status command MUST show the bus kind and whether the node is connected to it, and since when.
- **FR-013**: The vizier bus MUST be its own build feature, included in the default build, like the NATS bus; the `bus` role MUST be its own role feature, included in the full role set.

**The master role**

- **FR-014**: `--role master` MUST start exactly the roles gateway-http, gateway-grpc, channels, control and bus, and MUST be accepted anywhere a role set is accepted (command line, environment).
- **FR-015**: A master MUST behave identically to a node started with that explicit list of roles; it has no behaviour of its own.
- **FR-016**: A master MUST be refused, naming the missing role feature, by a build that lacks any of its roles.
- **FR-017**: A master with no worker connected MUST keep running, answer requests for agents with a clear "no worker available" error instead of hanging, and list those agents as unplaceable in health, as spec 082 does for agents no worker can run.

**Dynamic workers**

- **FR-018**: Adding a worker MUST require only starting it with the bus settings, storage settings and secrets; no other node is reconfigured or restarted. This holds for every bus kind.
- **FR-019**: A worker that stops gracefully MUST hand its agents over without waiting for its heartbeat to expire.

**Draining planned moves**

- **FR-020**: When placement moves an agent away from a live worker on purpose (rebalancing after a join, or the worker shutting down), the worker MUST stop starting new turns for that agent, let the running turn finish, and only then release the agent.
- **FR-021**: Messages and other requests that arrive for an agent while it drains MUST be kept in order and run by the next owner.
- **FR-022**: A drain MUST end at a drain deadline (default 60 seconds, configurable per cluster). When it passes, the agent is released as today and the next owner resumes the turn from its last saved step.
- **FR-023**: While draining, the worker MUST keep renewing the agent's lease; ownership and the agent's write fence do not change until the release.
- **FR-024**: A worker that loses an agent's lease during a drain MUST stop the agent at once, as for any lost lease.
- **FR-025**: A worker shutting down gracefully MUST drain all its agents in parallel under one deadline and exit as soon as the last is released or the deadline passes.
- **FR-026**: When rebalancing chooses which agents to move, it MUST prefer agents with no running turn.
- **FR-027**: A turn that finished during a drain MUST be saved once and not marked as resumed; a turn cut at the deadline MUST be marked as resumed, as today.
- **FR-028**: An agent's status MUST show while it is draining and which worker it is moving to.
- **FR-029**: Detached scripts, subagents and consultations MUST NOT extend a drain; the next owner takes them over through existing recovery.

**Operations and documentation**

- **FR-030**: The operator guide MUST describe the master-and-workers deployment, the NATS deployment, when to choose which, the single point of failure of the vizier bus, the drain deadline and its relation to the platform's shutdown grace period, and how to switch buses.
- **FR-031**: The example deployment MUST include a master-and-workers variant with no NATS.

### Key Entities

- **Bus node**: the process running the `bus` role; has a listen address, a secret and optional encryption settings; holds all leases and shared state in memory.
- **Bus connection**: one node's authenticated connection to the bus node; has a connected state and a time it last changed.
- **Master**: a role-set name standing for gateway-http, gateway-grpc, channels, control and bus.
- **Drain**: a planned move in progress for one agent; has the agent, the worker it leaves, the worker it goes to, when it started and its deadline.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An operator brings up a working master-and-two-workers cluster from the guide with no infrastructure besides the database and object storage, in under 15 minutes.
- **SC-002**: Every scenario of spec 082's cluster checks that does not involve high availability of the bus passes unchanged on the vizier bus.
- **SC-003**: A reply's first frame reaches a person on the master within 50 ms of a worker producing it on a local network, matching the NATS target.
- **SC-004**: A cluster of one master, 8 workers and several hundred agents runs on the vizier bus without lag being reported by any node under normal chat load.
- **SC-005**: After the master restarts, every agent runs again within the lease time plus 10 seconds of the master returning, with no saved step repeated and no operator action.
- **SC-006**: Adding a worker moves agents without cutting any turn that finishes within the drain deadline: in the scale-out test, zero replies are marked as resumed.
- **SC-007**: A graceful worker shutdown completes within the drain deadline plus 5 seconds, every time.
- **SC-008**: No log line, error or status output of any node contains the bus secret.

## Assumptions

- Spec 082's roles, ownership rules, placement and validation are shipped and are the base of this feature.
- The vizier bus targets the scale stated in spec 082 for its first cluster (a few gateways, up to about 8 workers, hundreds of agents); larger or highly available clusters use NATS.
- The master's single point of failure is acceptable for the deployments this feature targets; operators who need otherwise use NATS.
- The drain deadline default of 60 seconds covers most turns; long-running turns are cut and resumed as today, which is already correct.
- The desktop app and `--role all` are unaffected: they keep the in-process bus and never drain.
- Draining applies with either bus kind, since it lives in placement and the worker, not in the bus.
