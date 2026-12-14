# vizier-fleet

The Fleet roles (vizier-lab/vizier#159): the *same* engine, run as a cluster.

Each role is one piece of the server that can live on its own node — the HTTP gateway, the gRPC
gateway, the workers that run agents, the channel readers, and control. A role is built from the
bus traits, the storage traits and its own config, and never imports another role's code.

The bus traits live in `vizier-schema`. A process that runs a subset of the roles, or names a
bus in `fleet.bus`, is a `Node`: one engine with every role it was given, plus what each role
adds around it (the leader lease and placement for control, the placement follower and agent
leases for a worker). `vizier run --role all` without a bus is today's single node.

| Role | State | Sub-issue |
|---|---|---|
| `gateway-http` | runs: REST, WebSocket and the WebUI, reaching agents over the bus | #169 |
| `gateway-grpc` | refused by `vizier run` until its server lands | #170 |
| `worker` | runs: holds the agents placed on it, each under its lease | #168 |
| `channels` | runs: one reader per bot, each under its lease; reader health is shared | #167 |
| `control` | runs: one leader, standbys, placement and the scheduler | #166 |

## Testing a role

Every role takes the bus first, so one can be built and tested alone with an in-process bus,
embedded storage and a scripted peer. The guide is the module documentation of
[`src/testing.rs`](src/testing.rs) (`cargo doc -p vizier-fleet --open`), and
[`tests/roles.rs`](tests/roles.rs) is a worked example.
