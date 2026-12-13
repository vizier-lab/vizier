# vizier-bus-nats

The NATS backend of Vizier's Fleet bus (vizier-lab/vizier#165).

It implements the three traits of [`vizier-schema`](../vizier-schema) on NATS:

| Contract | NATS |
|---|---|
| `Messaging` | NATS core subjects; the payload is the JSON envelope |
| `Leases` | KV bucket `vizier_leases`, one key per lease, per-key TTL |
| `SharedState` | KV bucket `vizier_state` |

It needs a NATS server 2.11 or later (per-key TTL in KV), with JetStream enabled and a
`max_payload` of at least 2 MiB. Credentials are never read from the config file: the `vizier`
binary reads them from the environment and passes them in.

This crate is the only one in the workspace that depends on `async-nats`. The engine
(`vizier-core`) and the roles (`vizier-fleet`) depend only on the bus traits.

**Status:** a skeleton. The modules exist and the crate builds; the backend arrives next, and
must then pass `vizier_schema::conformance` against a live server (`NATS_URL`), as the CI
`bus-nats` job runs it.
