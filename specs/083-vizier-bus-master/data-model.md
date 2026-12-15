# Data model: Vizier bus, master role and draining

Nothing here is stored in the database. Bus-side records live in the bus's memory (shared state) and vanish when it restarts. Configuration lives in `vizier.yaml` and the environment.

## Node roles (binary)

`NodeRoles { engine: ServerRoleSet, bus: bool }`, parsed from `--role` / `VIZIER_ROLE`.

| Input | engine | bus |
|---|---|---|
| `all` (default) | all five | false |
| `master` | gateway-http, gateway-grpc, channels, control | true |
| `bus` | none | true |
| `worker,bus` (any list) | the listed engine roles | true if `bus` listed |
| `all,bus`, `master,all` | refused: `all` is a whole single node on its in-process bus |

Rules: `master` may be combined with `worker` (`master,worker` = every role plus the bus: one node that also takes workers). A name may appear twice; the set is a union. Display order: engine roles in `ServerRole::ALL` order, then `bus`; a set equal to `master` displays as `master`.

## Bus server configuration (`fleet.bus_server`)

| Field | Type | Default | Rule |
|---|---|---|---|
| `listen` | socket address | `0.0.0.0:7420` | read only when the node runs `bus` |
| `tls.cert_file`, `tls.key_file` | paths | unset | both or neither |
| `allow_insecure_network` | bool | false | a non-loopback `listen` without TLS is refused unless true |

Secret: `VIZIER_BUS_TOKEN` or `VIZIER_BUS_TOKEN_FILE` (exactly one), required on the bus node and on every client node.

## Bus client configuration (`fleet.bus`, kind `vizier`)

Existing fields: `kind: vizier`, `url: vizier://host:7420` (one address; a comma list is refused for this kind), `tls.ca_file`, `tls.require`. `replicas` is ignored for this kind; a value other than the default is a validation warning, not an error.

## Drain deadline (`fleet.drain_deadline`)

Duration, default `60s`; `0s` turns draining off. Read by worker nodes.

## Connection (client side, per node)

| Field | Meaning |
|---|---|
| state | `connecting`, `connected`, `disconnected` |
| since | local timestamp of the last state change |
| instance | the server instance id from `Welcome`; a change means the bus restarted |
| lagged | messages dropped while disconnected, summed over subscriptions |

Transitions: `connecting → connected` on `Welcome`; `connected → disconnected` on any read/write error or close; `disconnected → connecting` after the backoff wait (100 ms doubling to 5 s, ±20 % jitter). A `Refused` answer is terminal at startup (the node exits) and retried with backoff after startup, logged once per reason.

The status is exposed through `Bus` as an optional connection watch: the NATS backend reports its client's state there too, and the in-process bus reports always-connected.

## Node record (shared state `node.{id}`) — changed

Adds `draining: bool` (default false). A draining node is live, but not a placement target. Written with `draining: true` when a worker starts a graceful shutdown.

## Placement record (shared state `placement.agent.{id}`) — meaning changed

Fields unchanged. The first epoch written for an agent with no record is the leader's current lease token rather than 1; every later write adds one.

## Drain record (shared state `drain.agent.{id}`) — new

| Field | Type | Meaning |
|---|---|---|
| `from` | node id | the worker draining the agent |
| `to` | node id or null | the worker placement named; null during shutdown before re-placement |
| `started_at` | stored time text | when the drain began |
| `deadline_at` | stored time text | when it ends at the latest |

Written with `put_ttl` (agent lease TTL) and rewritten with each lease renewal; deleted on release. If the worker dies, it expires with the lease.

Drain outcome (logged and counted in a metric, not stored): `finished` (no turn running), `deadline` (turns cut, resumed by next owner), `lease_lost`, `gone` (record removed: no drain), `disabled` (deadline 0).

## Agent process state — changed (worker, in memory)

`draining: Option<Instant>` (the deadline). While set: a session whose turn ends does not claim its next queued turn; a new request is stored as a queued turn and not started; the host is woken whenever a turn ends so it can release once none run.

## Lease token floor — new (bus server, in memory)

`InProcess::with_token_floor(u64)`: the lease table hands out `max(previous + 1, floor_now())`, where the bus server's floor is microseconds since the Unix epoch. Default floor is 0, giving today's 1, 2, 3, … for every other use.
