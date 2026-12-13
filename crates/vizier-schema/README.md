# vizier-schema

The contract of the Fleet bus (vizier-lab/vizier#162): subjects, envelopes, the `Messaging`,
`Leases` and `SharedState` traits, an in-process backend and a conformance suite any backend
can run. It depends on no other workspace crate, so the engine, the roles and a future network
backend can all share it.

It also holds each role's `RoleContract`: the subjects a role subscribes to and publishes and the
leases it takes, plus what every node uses whatever its roles. `vizier fleet nats-permissions`
builds NATS permissions from them, and `vizier-fleet`'s `tests/contracts.rs` checks the roles stay
inside them. The NATS backend is `vizier-bus-nats`.
