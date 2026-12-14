# Contract: Fleet configuration and startup validation

## `vizier.yaml`

```yaml
fleet:
  node_id: worker-1            # optional; default hostname + random suffix per start
  bus:
    kind: nats                 # a registered bus kind; `in-process` only with --role all
    url: nats://nats-1:4222,nats://nats-2:4222,nats://nats-3:4222
    replicas: 3                # KV bucket replicas (1 for development)
    tls:
      ca_file: /etc/vizier/nats-ca.pem
      require: true
  leases:
    leader_ttl: 15s
    agent_ttl: 15s
    reader_ttl: 15s
  grpc:                        # only read when the gateway-grpc role runs
    listen: 0.0.0.0:50051
    auth: required             # required | none
    act_as: null               # username every call runs as; required when auth is none
    allow_unauthenticated_network: false
    tls:
      cert_file: /etc/vizier/grpc.pem
      key_file: /etc/vizier/grpc-key.pem
```

With no `fleet` section, `--role all` behaves exactly as today (in-process bus).

## Environment (never in the file, never on the command line)

| Variable | Use |
|---|---|
| `VIZIER_ROLE` | role set when `--role` is absent (existing) |
| `VIZIER_ENCRYPTION_KEY` / `VIZIER_ENCRYPTION_KEY_FILE` | required for any role other than `all` |
| `VIZIER_NATS_CREDS` | path to a NATS `.creds` file |
| `VIZIER_NATS_TOKEN` | NATS token |
| `VIZIER_NATS_USER` / `VIZIER_NATS_PASSWORD` | NATS user/password |
| PostgreSQL / S3 variables | existing (#157) |

## Validation (roles other than `all`)

All problems are collected and reported together, before any write. Each line names a setting, never a value.

| Code | Message (shape) |
|---|---|
| `storage_not_shared` | `storage: the {role} role needs PostgreSQL; this config uses SQLite` |
| `blobs_not_shared` | `blobs: the {role} role needs S3-compatible storage; this config uses local files` |
| `bus_missing` | `fleet.bus: a cluster role needs a bus; set fleet.bus.kind and fleet.bus.url` |
| `bus_kind_unknown` | `fleet.bus.kind: "{kind}" is not in this build (have: {kinds})` |
| `bus_in_process` | `fleet.bus.kind: in-process only works with --role all` |
| `bus_unreachable` | `fleet.bus.url: could not reach the bus within 10s ({error class})` |
| `bus_too_old` | `fleet.bus: NATS server {have} is older than the required 2.11` |
| `encryption_key_missing` | `encryption: set VIZIER_ENCRYPTION_KEY or VIZIER_ENCRYPTION_KEY_FILE; a cluster never uses a generated key` |
| `projects_unsupported` | `projects: projects are not supported in a cluster ({n} agents use one)` |
| `apps_unsupported` | `apps: agent apps are desktop-only` |
| `grpc_act_as_missing` | `fleet.grpc.act_as: required when fleet.grpc.auth is none` |
| `grpc_open_bind` | `fleet.grpc.listen: refusing a non-loopback address without authentication (set allow_unauthenticated_network to override)` |
| `role_not_built` | `this build has no {role} role: rebuild with --no-default-features --features role-{role}` |
| `protocol_mismatch` | `cluster: this node speaks protocol {mine}, the cluster {theirs}` |
| `schema_mismatch` | `cluster: this node's schema is {mine}, the database's {theirs}` |
| `capabilities_mismatch` | `cluster: this build differs from the cluster's (missing: {a}; extra: {b})` |

`role_not_built` runs first, as the roles are read. The first eleven run before the runtime starts; the last three run after the bus connects and before the node registers. Exit code 2 for a configuration refusal (distinct from 1, a stopped subsystem), so a supervisor does not restart-loop on it.

## CLI

- `vizier run --role <set>`: every role this feature delivers is accepted; `vizier_fleet::pending` returns `None` for all five.
- `vizier fleet nats-permissions [--role <role>]`: prints the NATS authorization block for each role from its contract.
- `vizier agent ps`: adds `NODES` (id, roles, version, load, age), `LEASES` (leader, readers), and per agent its node or `unplaceable (reason)`.
