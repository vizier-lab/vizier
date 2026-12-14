# Contract: configuration, roles and validation (changes to spec 082)

Only what this feature adds or changes. The rest of `specs/082-fleet-cluster-roles/contracts/fleet-config.md` stands.

## `vizier.yaml`

Master node:

```yaml
fleet:
  bus_server:
    listen: 0.0.0.0:7420
    tls:
      cert_file: /etc/vizier/bus.pem
      key_file: /etc/vizier/bus-key.pem
    allow_insecure_network: false   # only for a private network without TLS
  drain_deadline: 60s               # used by worker roles; harmless elsewhere
  # fleet.bus may be omitted on a node that runs the bus: it uses its own, in-process
```

Worker node:

```yaml
fleet:
  bus:
    kind: vizier
    url: vizier://master.internal:7420
    tls:
      ca_file: /etc/vizier/bus-ca.pem
      require: true
  drain_deadline: 60s
```

Switching a cluster to NATS changes only `fleet.bus` (kind `nats`, its urls), removes `bus` from the master's roles (`--role gateway-http,gateway-grpc,channels,control`), and swaps the token variables for the NATS ones. No data moves.

## Environment

| Variable | Use |
|---|---|
| `VIZIER_BUS_TOKEN` | the cluster's bus secret, on the bus node and every client of kind `vizier` |
| `VIZIER_BUS_TOKEN_FILE` | a file holding it (trailing newline ignored); exactly one of the two |
| `VIZIER_ROLE` | now also accepts `master` and `bus` |

## `--role`

`all` (default), `master`, `bus`, or a comma list of `gateway-http, gateway-grpc, worker, channels, control, bus, master`. The help text lists `master` as "gateway-http, gateway-grpc, channels, control and bus".

## Validation (added codes)

All are collected and reported together with the existing ones, before any write. Messages name settings, never values.

| Code | Message (shape) |
|---|---|
| `bus_role_with_all` | `--role: bus cannot be combined with all, which runs on its in-process bus; use master,worker for one node that also serves the bus` |
| `bus_token_missing` | `bus: set VIZIER_BUS_TOKEN or VIZIER_BUS_TOKEN_FILE; the vizier bus never runs without a secret` |
| `bus_token_ambiguous` | `bus: set only one of VIZIER_BUS_TOKEN and VIZIER_BUS_TOKEN_FILE` |
| `bus_server_open_bind` | `fleet.bus_server.listen: refusing a non-loopback address without TLS (set fleet.bus_server.tls, or allow_insecure_network on a private network)` |
| `bus_server_tls_incomplete` | `fleet.bus_server.tls: set both cert_file and key_file` |
| `bus_kind_with_local_bus` | `fleet.bus.kind: this node runs the bus, so its bus kind can only be vizier (or leave fleet.bus out)` |
| `bus_url_list` | `fleet.bus.url: the vizier bus has one address; a list is for nats` |
| `bus_refused` | `fleet.bus: the bus refused this node ({reason class}: wrong token, or a different vizier version)` |
| `role_not_built` | (existing) also covers `bus` → `role-bus`, and `master` names the first missing role |

The existing `bus_unreachable` covers a vizier bus that does not answer in 10 s. The existing `bus_in_process` is unchanged; a node with the bus role is not "in-process" in its sense, since others connect to it.

A bus-only node (`--role bus`) validates only `fleet.bus_server`, the token and `--role`; it needs neither PostgreSQL, S3, nor an encryption key.

## Build features (binary)

| Feature | Brings | In default |
|---|---|---|
| `bus-vizier` | the `vizier` bus kind (client) | yes |
| `role-bus` | the `bus` role (server); implies the server half of `vizier-bus-vizier` | yes, through `role-all` |

`master` needs `role-gateway-http`, `role-gateway-grpc`, `role-channels`, `role-control` and `role-bus`.
