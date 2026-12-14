# Contract: bus subjects, state keys and leases

Every name a role uses on the bus. `{id}` is always one token (`Subject::encode_token`). The role contract files in `crates/vizier-schema/src/contracts/` are generated to match this table, and a test fails if role code uses a subject its contract does not list. Changing a row's shape raises `FLEET_PROTOCOL`.

## Subjects

| Subject | Kind | Publisher | Subscriber |
|---|---|---|---|
| `agent.{id}.req` | request → `response_frame` stream | gateways, channels, control (task runs, dreams) | the agent's owner worker |
| `agent.{id}.cmd` | request | gateways, control | the agent's owner worker |
| `agents.cmd` | request (create) | gateways | the control leader (cluster); the local host (single node) |
| `dream.cmd` | request | control leader | owner workers |
| `session.{id}.events` | publish | workers | gateways, channels |
| `integration.changed` | publish | gateways (integration writes) | channels, workers |
| `inbox.events` | publish | any | gateways |
| `app.>` | publish | workers | gateways (single node only: apps are refused in a cluster) |
| `skill.changed` | publish | whoever installs/removes a skill | workers |
| `gateway.{node}.client` | request | workers (client tool call) | the gateway node holding the socket |
| `files.cmd` | request | gateways | workers |
| `process.cmd` | request | the local command socket | the node itself (never crosses nodes) |

## Role contracts (filled in)

| Role | Subscribes | Publishes | Leases |
|---|---|---|---|
| `gateway-http` | `session.>`, `inbox.events`, `gateway.{self}.client` | `agent.*.req`, `agent.*.cmd`, `agents.cmd`, `integration.changed`, `skill.changed`, `files.cmd` | — |
| `gateway-grpc` | `session.>`, `inbox.events`, `gateway.{self}.client` | `agent.*.req`, `agent.*.cmd`, `agents.cmd`, `integration.changed`, `skill.changed`, `files.cmd` | — |
| `worker` | `agent.*.req`, `agent.*.cmd`, `dream.cmd`, `integration.changed`, `skill.changed`, `files.cmd` | `session.*.events`, `inbox.events`, `gateway.*.client` | `lease.agent.*` |
| `channels` | `session.>`, `integration.changed` | `agent.*.req`, `agent.*.cmd` | `lease.reader.*` |
| `control` | `agents.cmd` | `agent.*.req`, `agent.*.cmd`, `dream.cmd`, `inbox.events` | `lease.leader` |

`{self}` is the node's own id; the contract lists the shape `gateway.*.client`, and the permission template narrows it to the node's id.

## Shared state keys (bucket `vizier_state`)

| Key | Writer | TTL | Readers |
|---|---|---|---|
| `node.{node}` | every node | 15 s | control (registry), gateways (`agent ps`, health) |
| `cluster.version` | first node; leader after migrating | — | every node at start |
| `placement.agent.{id}` | control leader | — | workers, gateways (health) |
| `reader.{integration}` | reader lease holder | 30 s | gateways (health, `agent ps`) |
| `agent.{id}.health` / `.setup` / `.tool_names` | owner worker | existing | gateways (existing, `agents/views.rs`) |

## Leases (bucket `vizier_leases`)

| Name | Taker |
|---|---|
| `lease.leader` | control |
| `lease.agent.{id}` | worker |
| `lease.reader.{integration}` | channels |

## Semantics added to the bus contract

- **Rule 15 (new number after the existing capability rule)**: `put_ttl(key, value, ttl)` writes like `put`; a key not rewritten within `ttl` is removed and `watch` yields `Delete`. A later `put` without TTL clears the expiry.
- Lease loss on a lost connection: a holder that cannot renew for `ttl − ttl/4` treats the lease as lost (implemented once, in `vizier-fleet::lease`, not per backend).
