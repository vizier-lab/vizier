# Data model: Fleet cluster roles

Nothing here is a new database table. The durable data (agents, turns, task runs, history, fences) is unchanged from #157 and #164. What is new lives in the bus's shared state (small, expiring, rebuildable) or in config.

## Node (`SharedState` key `node.{node_id}`, TTL 15 s, rewritten every 5 s)

| Field | Type | Notes |
|---|---|---|
| `node_id` | string | `fleet.node_id`, else hostname + random suffix per start |
| `roles` | string[] | `ServerRoleSet` names |
| `protocol` | u32 | `FLEET_PROTOCOL` |
| `schema` | string | latest applied migration |
| `capabilities` | string[] | build capability names, sorted |
| `version` | string | vizier version |
| `load.running_turns` | u32 | workers only |
| `load.held_agents` | u32 | workers only |
| `started_at` | timestamp | `time::stored` text |

Lifecycle: written on start (after validation), rewritten every 5 s, deleted on graceful shutdown, expires on crash. Expiry = the node **left**.

## Cluster record (`SharedState` key `cluster.version`, no TTL)

| Field | Type | Notes |
|---|---|---|
| `protocol` | u32 | must equal every node's |
| `schema` | string | must equal every node's; the leader rewrites it after migrating |
| `capabilities` | string[] | must equal every node's set |

Created by the first node with `cas(None)`. A node whose values differ is refused (FR-062, FR-063).

## Lease (`Leases`, NATS bucket `vizier_leases`)

| Name | Holder | TTL | Protects |
|---|---|---|---|
| `lease.leader` | a control node | 15 s | scheduler, purge, projection, migrations, catalogue refresh, placement, `agents.cmd` |
| `lease.agent.{id}` | a worker | 15 s | the agent instance and its in-flight writes (token = fence) |
| `lease.reader.{integration}` | a channels node | 15 s | the one platform connection for that token |

Value: `{holder: node_id, ttl_ms}`. Token: the KV revision at acquire. Rules 8–12 of the bus contract.

States held by a `LeaseKeeper`: `Competing → Held(token) → Lost`. `Held → Lost` on a `LeaseLost` renew or when the safety window passes without a successful renew; `Lost → Competing` after the work has stopped.

## Placement (`SharedState` key `placement.agent.{id}`, written by the leader only)

| Field | Type | Notes |
|---|---|---|
| `node` | string \| null | desired owner; null when unplaceable |
| `epoch` | u64 | raised on every change; a worker ignores an older epoch |
| `unplaceable` | string \| null | reason, e.g. `no worker` |

Transitions: `unassigned → assigned(node)` (new agent, or orphaned agent), `assigned(a) → assigned(b)` (join rebalance or `a` left), `assigned → unplaceable` (no live worker), `* → deleted` (agent deleted: key removed).

Invariant: placement is the *desired* owner; the *actual* owner is the lease holder. They differ only during a move.

## Reader state (`SharedState` key `reader.{integration}`, TTL 30 s, rewritten every 10 s by the holder)

| Field | Type | Notes |
|---|---|---|
| `node` | string | lease holder |
| `state` | `connecting` \| `connected` \| `failed` \| `backoff` | today's `channel_board` states |
| `detail` | string \| null | the fatal error class for `failed`, no secret |
| `since` | timestamp | |

Replaces the in-memory `deps.channel_board` in a cluster; a single node keeps the board.

## Build capabilities (`vizier_core::build::FEATURES`, compile time)

| Field | Notes |
|---|---|
| `flag` | Cargo feature, e.g. `addon-docker` |
| `name` | capability name, e.g. `addon/docker` |
| `enabled` | `cfg!(feature = …)` |

Plus the binary's own rows (`role-*`, `gateway-grpc`, `bus-nats`). Exposed as the node's `capabilities` and by the capabilities endpoint.

## Fleet config (`vizier.yaml`, section `fleet`)

See [contracts/fleet-config.md](contracts/fleet-config.md). Pure data in `vizier-core::config` (no NATS types): `node_id`, `bus {kind, url, tls}`, `leases {leader_ttl, agent_ttl, reader_ttl}`, and `grpc {listen, auth, act_as, allow_unauthenticated_network, tls}`.

## Skills in the blob store (cluster only)

| Blob prefix | Holds |
|---|---|
| `skills/global/{slug}/…` | workspace-wide installed skills |
| `skills/agent/{agent_id}/{slug}/…` | an agent's own skills |

A worker mirrors the prefixes into `{workspace}/.cache/skills/` and rediscovers on `skill.changed`. Install/remove write the blob first, then publish. Built-in skills stay in the binary.

## Existing rows touched

- `task_run`: the `running` row (overlap lock) records `owner_node` (#164 added the column; control now fills it with its node id instead of `local`).
- `owner_fence`: claimed with the lease token for `agent:{id}` (worker) and `control` (leader), instead of the single-node `None`.
