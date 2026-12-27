# Fleet: Running a Cluster

> **Server edition.** The desktop app always runs as one node.

One `vizier` process runs every part of the server: the HTTP gateway, the agents, the chat
readers and the scheduler. A **cluster** runs those parts as separate processes, called
**nodes**, on as many machines as you need. Every node runs the same binary. What a node does
is set by its **roles**.

You do not need a cluster to run vizier. Use one when a single machine is not enough, or when
losing that machine must not stop your agents.

## Roles

| Role | What it does | How many |
|---|---|---|
| `gateway-http` | REST, WebSocket and the WebUI. Reaches agents over the bus and runs none itself. | Any number, behind a load balancer |
| `worker` | Runs agents. Each agent is held by exactly one worker at a time. | Any number |
| `channels` | Reads Discord, Telegram and WhatsApp. Each bot is read by exactly one channels node at a time. | Two or more, for failover |
| `control` | Scheduler, dreams, retention and agent placement. One leader at a time; the others stand by. | Two or more, for failover |
| `gateway-grpc` | The same API over gRPC, with the same checks. See [the gRPC API](./grpc.md). | Any number, behind a load balancer |
| `bus` | Serves the **vizier bus** to the other nodes, so the cluster needs no NATS. | Exactly one |

Two names stand for several roles:

| Name | Means |
|---|---|
| `all` | Every role on its own in-process bus: a single node, the default. |
| `master` | `gateway-http`, `gateway-grpc`, `channels`, `control` and `bus`: every role but the worker. |

Choose the roles with `--role` or `VIZIER_ROLE`, separated by commas:

```sh
vizier run --role worker
VIZIER_ROLE=control,channels vizier run
vizier run --role master
```

`--role all`, the default, is a single node and works exactly as before. A node can run several
roles. It then has one engine that does each role's work. `all` takes no other role:
`--role master,worker` is the way to run everything on one node that also serves the bus.

## Two ways to deploy

| | Master and workers | Roles on NATS |
|---|---|---|
| Nodes | One `master`, then any number of `worker` nodes | Each role on its own nodes, two or more of most |
| Bus | The vizier bus, served by the master | A three-server NATS cluster |
| If the bus node stops | Agents pause until it is back (see below) | Nothing stops: NATS keeps a quorum |
| Use it for | Scaling out agents simply | High availability |

PostgreSQL, an S3-compatible store and one encryption key are needed either way.

### Master and workers

The master runs every role but the worker, and serves the bus. Workers join it and take agents:

```yaml
vizier:
  fleet:
    bus:
      kind: vizier
      url: vizier://master-1:7420     # the master's address; one address, never a list
      tls:
        ca_file: /etc/vizier/bus-ca.pem   # leave tls out on a private network without TLS
    bus_server:                       # read only by the node that runs the bus
      listen: 0.0.0.0:7420
      tls:
        cert_file: /etc/vizier/bus.pem
        key_file: /etc/vizier/bus-key.pem
      allow_insecure_network: false   # true only on a private network without TLS
```

Every node, the master included, takes the same secret from `VIZIER_BUS_TOKEN` (or a file named by
`VIZIER_BUS_TOKEN_FILE`). A node with a wrong secret, or of another vizier version, is refused
when it connects. A worker can be added or removed at any time: placement gives it agents, or
moves them off, by itself.

[`examples/fleet/single-master`](https://github.com/vizier-lab/vizier/tree/master/examples/fleet/single-master)
runs one master, two workers, PostgreSQL and an S3 store on one machine.

**When the master stops.** The vizier bus keeps its state in the master's memory. While the master
is away, workers keep their running turns but cannot save them under a lease, so agents pause; the
WebUI and API are on the master, so they are away too. Workers reconnect by themselves when the
master is back, with its state empty: leases and placement are taken again from scratch and every
agent resumes its interrupted turns, as after any move. Nothing stored is lost, since everything
that matters is in PostgreSQL and the blob store. If that pause is not acceptable, use NATS.

### How work moves

- **Agents.** The control leader places each agent on the least loaded worker. A worker runs an
  agent only while it holds that agent's lease (`lease.agent.{id}`). If a worker stops or loses
  the lease, the leader places the agent on another worker. The new worker resumes in-flight
  turns from their last saved step.
- **Bots.** A channels node reads a bot only while it holds the bot's lease
  (`lease.reader.{integration}`). If it stops, another channels node takes the bot about one
  lease TTL later (see below).
- **Scheduled work.** Only the control node holding `lease.leader` runs the scheduler. A leader
  that cannot renew its lease stops before the lease expires. A standby takes over after expiry,
  so a task never fires twice.

### Planned moves drain

When placement moves an agent on purpose (a worker joined, or a worker is shutting down), the old
worker **drains** it: it keeps the agent, starts no new turn, and lets the running turns end. Then
it lets the agent go and the new worker takes it, with nothing cut short. Messages that arrive
meanwhile wait and run on the new worker, in order. Idle agents are moved first.

```yaml
vizier:
  fleet:
    drain_deadline: 60s    # the default; 0s turns draining off
```

A turn still running at the deadline is stopped and resumed by the new worker, as after a crash.
A deleted agent, or a worker that lost the agent's lease, does not drain: it lets go at once. A
worker stopped with `SIGTERM` drains all its agents at once, so give it the deadline plus a few
seconds to stop (`stop_grace_period` in Docker Compose, `terminationGracePeriodSeconds` in
Kubernetes). `vizier agent ps` shows a draining agent as `draining → <worker> (deadline in Ns)`.

`vizier agent ps` shows the nodes, the bus this node is on and whether it is connected, the
leases and where each agent runs. `GET /health/cluster` on any gateway returns the same view as
JSON.

## Prerequisites

| Piece | Why |
|---|---|
| **PostgreSQL** (with pgvector) | Every node shares one database. SQLite is one file on one machine, so a cluster refuses it. |
| **S3-compatible blob store** | Files, artifacts and installed skills must be readable from any node. |
| **A bus**: the vizier bus (a `master` or `bus` node), or **NATS 2.11 or later**, three nodes, JetStream on, `max_payload: 2MB` or more | Requests, events, leases and shared state. With NATS, version 2.11 adds the per-key expiry that leases need; a node refuses a server whose `max_payload` is below 2 MiB (the NATS default is 1 MiB). |
| **One encryption key** | Every node encrypts and decrypts the same database. |

## Configuration

Every node takes the same `vizier.yaml`, plus a `fleet` section:

```yaml
vizier:
  storage:
    type: postgres             # the URL is read from VIZIER_DATABASE_URL
  objects:
    type: s3
    bucket: vizier
    region: us-east-1
    endpoint: http://minio:9000
  fleet:
    node_id: worker-1          # unset: the host name and a random suffix
    bus:
      kind: nats
      url: nats://nats-1:4222, nats://nats-2:4222, nats://nats-3:4222
      replicas: 3              # copies of the shared state; 1 is for development only
      tls:
        ca_file: /etc/vizier/nats-ca.pem
        require: true
    leases:
      leader_ttl: 15s
      agent_ttl: 15s
      reader_ttl: 30s
```

A node's [reflection limits](../configuration/main-config.md#reflection) are its own: set them in
its file, or with `VIZIER_REFLECTION_MAX_PER_AGENT` and `VIZIER_REFLECTION_MAX_PER_NODE`. There is
no total for the cluster, so the most that run at once is the sum over its workers.

When upgrading to a version with the learning journal, upgrade every node before the next dream is
due.

A lease's TTL sets how long work waits after a node dies before another node takes it over. A
holder renews every third of a TTL and the lease expires one TTL after the last renewal; a
waiting node tries again every third of a TTL. A takeover therefore comes between two thirds of
a TTL and a third more than one: 10 to 20 seconds at `15s`.
Shorter TTLs mean faster failover. They also mean more renewals, and a short network pause
becomes more likely to move work.

### Credentials

Credentials never go in the config file. Every node reads them from the environment:

| Variable | For |
|---|---|
| `VIZIER_DATABASE_URL` | The PostgreSQL connection URL. |
| `VIZIER_S3_ACCESS_KEY_ID` and `VIZIER_S3_SECRET_ACCESS_KEY` | The blob store. |
| `VIZIER_ENCRYPTION_KEY` or `VIZIER_ENCRYPTION_KEY_FILE` | The shared encryption key. Required on every node of a cluster. |
| `VIZIER_BUS_TOKEN` or `VIZIER_BUS_TOKEN_FILE` | The vizier bus's shared secret. Required on the node serving the bus and every node joining it. |
| `VIZIER_NATS_CREDS` | A NATS credentials file. |
| `VIZIER_NATS_TOKEN` | A NATS token. |
| `VIZIER_NATS_USER` and `VIZIER_NATS_PASSWORD` | A NATS user. |

Give each role its own NATS user, allowed only the subjects that role uses:

```sh
vizier fleet nats-permissions            # every role
vizier fleet nats-permissions --role worker
```

The output is an `authorization` block for the NATS server configuration. Each role's password
is read from `$<ROLE>_NATS_PASSWORD`.

[`examples/fleet/high-availability`](https://github.com/vizier-lab/vizier/tree/master/examples/fleet/high-availability)
runs a whole cluster on one machine, for trying it out: two gateways, two workers, a channels node,
two control nodes, a gRPC gateway, three NATS servers, PostgreSQL and an S3 store.

### What a node refuses

A node checks its configuration before it writes anything. If a check fails, it logs every
problem it found and exits with code **2**. No message contains a credential. It refuses to
start when:

- the storage is SQLite, or the blob store is local;
- no bus is configured, the bus kind is unknown or in-process, or the bus cannot be reached;
- the vizier bus refused it, or no bus secret is set (or both variables are);
- it serves the bus on an address other machines can reach without TLS, unless
  `allow_insecure_network` says that is meant;
- `all` is combined with another role;
- no encryption key is set;
- the database still has projects (see the limits below);
- its protocol, schema or capabilities differ from the cluster's.

The first node to start records the cluster's version. Every later node must match it.

## Sizing

| Role | Start with | Grows with |
|---|---|---|
| `gateway-http` | 2 × (1 CPU, 512 MB) | Open WebSockets and request rate |
| `gateway-grpc` | 2 × (1 CPU, 512 MB) | Open streams and call rate |
| `worker` | 2 × (2 CPU, 2 GB) | Agents and concurrent turns; local models, live calls and Docker shells need more |
| `master` | 1 × (2 CPU, 2 GB) | All of the above but the agents; the bus itself is light |
| `channels` | 2 × (0.5 CPU, 256 MB) | Bots |
| `control` | 2 × (0.5 CPU, 512 MB) | Agents and scheduled tasks |

## Backups and the encryption key

Back up PostgreSQL and the blob store as you would for one node. The encryption key is not in
either of them. Keep it apart, in your secret manager. A backup restored without its key cannot
be read.

## Switching buses

Nothing a cluster keeps lives on the bus: placement, leases and node records are rebuilt within
a few lease TTLs on any bus. To move a cluster from the vizier bus to NATS, or back:

1. Stop every node.
2. Change `fleet.bus` on every node (and drop `fleet.bus_server` and the `bus` role, or add them).
3. Start the nodes again. Agents are placed afresh and resume their in-flight turns.

Never run nodes of one database on two buses at once. Nothing refuses it: each bus would place
the same agents, and their workers would keep taking them from each other. Ownership fencing keeps
the data correct, but the agents would keep restarting.

## Upgrades

All nodes of a cluster must run the **exact same version**. A node of another version is
refused at start, with both versions named. To upgrade:

1. Stop every node.
2. Start one control node on the new version. It brings the database to the new schema and
   records the new version for the cluster.
3. Start the other nodes on the new version.

## Limits

- **Projects** are folders on one machine, so they cannot work in a cluster. A database with
  live projects is refused until they are removed.
- **Host shells** run on the worker that holds the agent. When an agent moves, its shell starts
  fresh on the new worker. Files the agent should keep belong in its workspace, which is
  stored, not on the worker's disk.
- **Local models** (speech, embeddings) are downloaded by each worker the first time one of
  its agents uses them, and take memory on every worker that loads them. Prefer hosted models
  in a cluster, or size every worker for the models its agents use. Workers also hear and speak
  for [live calls](../configuration/live-voice.md) with their agents, so size them for the calls
  you expect: with the local models, one call can keep a few CPU cores busy while it hears or
  speaks. Gateways only carry the call and need nothing extra.
  If your people use the desktop app, [`local_speech: device`](../configuration/live-voice.md#on-device-speech)
  runs these models on their computers and takes them off the workers. Set it on every node.
- **Rate limits** per person are counted on each node, so with several gateways a person can
  send up to that many times the limit.
- **Side chats** keep their short-term memory on the node that runs them. A side chat whose
  agent moves starts with an empty memory.
- **File commands** are answered by any node, so a file that exists only on one node's disk
  may not be found. Keep agent files in the workspace, which is stored.

## Observing a cluster

With the `telemetry` build flag and an OTLP endpoint (see
[Observability](../configuration/observability.md)), a cluster reports through the same exporter
as one node:

- **Traces cross nodes.** A turn or command sent on a gateway carries its W3C trace headers over
  the bus, so the work a worker or control node does for it lands in the same trace. Node spans
  carry `vizier.node` and `vizier.role`, and lease spans carry `vizier.lease`.
- **Metrics:**

| Metric | Kind | Attributes |
|---|---|---|
| `vizier.bus.request.duration` | histogram, seconds | `vizier.bus.subject` (the subject's first token), `vizier.bus.outcome` (`ok`, `no_responders`, `timeout`, `error`) |
| `vizier.lease.renewals` | counter | `vizier.lease` (`agent`, `reader`, `leader`) |
| `vizier.lease.losses` | counter | `vizier.lease` |
| `vizier.worker.load` | gauge | `vizier.node`, `vizier.load` (`running_turns`, `held_agents`) |
| `vizier.agent.queue_depth` | gauge | `vizier.node`: turns waiting behind the agents that worker holds |
| `vizier.placement.decisions` | counter | `vizier.placement` (`placed`, `unplaceable`) |
| `vizier.drain.outcomes` | counter | `vizier.drain.outcome` (`finished`, `deadline`, `lease_lost`, `gone`, `disabled`) |

Attributes never name an agent, a person or a message, so the metrics stay small and carry no
content.
