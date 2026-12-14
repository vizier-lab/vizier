# vizier-bus-vizier

Vizier's own backend of the Fleet bus: no broker to install. One node runs the `bus` role and
serves an in-process bus (`vizier_schema::InProcess`) over TCP, optionally inside TLS; the other
nodes connect to it with bus kind `vizier`.

| Contract | vizier bus |
|---|---|
| `Messaging` | forwarded to the bus node's in-process bus; a request is one round trip |
| `Leases` | the bus node's lease table; tokens rise with the clock, so they keep rising across a restart |
| `SharedState` | the bus node's key/value store; watches catch up after a reconnect |

It has no replication: when the bus node stops, the cluster waits for it. Nodes reconnect on
their own and the cluster recovers through its lease and placement rules. Use NATS
(`vizier-bus-nats`) where the bus must survive the loss of a machine.

Every connection authenticates with one shared secret, which the `vizier` binary reads from
`VIZIER_BUS_TOKEN` or `VIZIER_BUS_TOKEN_FILE`, never from the config file.

The conformance test runs `vizier_schema::conformance` against a server and client joined in
memory. Set `VIZIER_BUS_SLOW_TESTS=1` to also run it over TCP with TLS on the real clock.
