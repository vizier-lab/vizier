# Contract: the NATS backend

How `vizier-bus-nats` implements `Messaging`, `Leases` and `SharedState`. Callers never see a NATS type; this page is for the backend and for operators.

## Server requirements

- NATS server **2.11 or later** (per-key TTL in KV). Checked at connect from the server's `INFO`; an older server is refused naming both versions.
- JetStream enabled (KV is built on it), but no streams of ours besides the two KV buckets.
- `max_payload` ≥ 2 MiB (envelope plus `MAX_PAYLOAD`). Checked at connect.
- Production: a 3-node cluster; KV buckets created with 3 replicas (`fleet.bus.replicas`, default 3, 1 allowed for development).

## Connection

| Setting | Source |
|---|---|
| URL(s) | `fleet.bus.url` (comma-separated seeds) |
| TLS | `fleet.bus.tls: {ca_file, require}` |
| Credentials | env only: `VIZIER_NATS_CREDS` (path to a `.creds` file), or `VIZIER_NATS_TOKEN`, or `VIZIER_NATS_USER` + `VIZIER_NATS_PASSWORD` |
| Client name | `vizier/{version} {node_id} {roles}` |

Logs show the URL with userinfo removed. Reconnect is automatic; while disconnected, `publish` and `request` return `Closed`, and lease holders lose their leases after the safety window.

## Messaging

| Contract | NATS |
|---|---|
| `publish(subject, env)` | `PUB subject` (with `env.reply_to` as the NATS reply subject); body = the raw payload bytes; header `Vizier-Envelope` = JSON of the other fields (`v`, `kind`, `headers`, `queued_at_ms`); copies in `Vizier-V`, `Vizier-Kind`, `traceparent`, `tracestate` for tooling. JSON of the payload itself would be a number array up to 4x its size, so a 1 MiB payload would not fit a 2 MiB `max_payload` |
| `request(subject, env, timeout)` | NATS request with a fresh inbox; `No Responders` status → `NoResponders`; elapsed → `Timeout` |
| `subscribe(pattern)` | `SUB pattern` (same grammar); a task feeds `Subscription::channel(SUBSCRIPTION_DEPTH)` with `try_send`, counting lag |
| `MAX_PAYLOAD` | checked before send, as in-process |

## Leases (bucket `vizier_leases`, history 1, per-key TTL allowed)

| Contract | NATS KV |
|---|---|
| `acquire(name, ttl)` | `create(key, value, ttl)`; key exists → `LeaseHeld`; token = returned revision |
| `renew(lease)` | `update(key, value, expected = lease.revision, ttl)`; mismatch or missing → `LeaseLost`. `Lease.revision` moves on every renew; the token does not |
| `release(lease)` | `delete(key, expected = lease.revision)`; mismatch ignored |
| `watch(name)` | KV watch: put after none → `Acquired`, TTL purge marker → `Expired`, delete → `Released` |

## Shared state (bucket `vizier_state`, history 1, per-key TTL allowed)

| Contract | NATS KV |
|---|---|
| `get` / `put` / `delete` | `entry` / `put` / `delete` |
| `put_ttl(key, value, ttl)` | `put` with per-key TTL |
| `cas(key, None, v)` | `create` |
| `cas(key, Some(r), v)` | `update(expected = r)`; mismatch → `Conflict` |
| `watch(prefix)` | KV watch on the whole tokens of `prefix` + `.>` (or `>`), filtered by the decoded key |

Keys and lease names are encoded so any string round-trips: `.` stays the token separator, bytes outside `[-/_a-zA-Z0-9]` become `=XX`, and an empty token is a lone `=`.

## Registration

`vizier` binary: `BusKinds::builtin()` holds `("in-process", …)` and, with `bus-nats`, `("nats", vizier_bus_nats::connect)`. `fleet.bus.kind` selects; an unknown kind is a startup error listing the kinds this build has.

## Conformance

`crates/vizier-bus-nats/tests/conformance_nats.rs` runs `vizier_schema::conformance` against a server at `NATS_URL`; skipped (with a printed reason) when unset locally, required in the CI `bus-nats` job. The 3-node job adds: kill one node while a lease is held → no `LeaseLost` before TTL, and two `acquire`s never both succeed.
