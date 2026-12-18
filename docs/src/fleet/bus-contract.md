# Fleet Bus Contract

> [!WARNING]
> **Experimental, in progress.** Fleet (running Vizier as several cooperating processes) is not finished and is **not supported for production use**. Today the server runs every role in one process on an in-process bus, which behaves exactly as before; the networked roles are still being built. These pages describe the design contract for people building on it, and they may change. Kubernetes deployments must run exactly one replica.

The Fleet roles (HTTP gateway, gRPC gateway, workers, channel readers, control) talk to each other
over a **bus**. The contract lives in the `vizier-schema` crate, which depends on no other
workspace crate: the engine and the roles depend on it, never the other way round. This page is the
text of that contract. Every rule below is checked by a named test in the backend conformance suite
(see [Rules and checks](#rules-and-checks)).

The bus is three traits bundled in a `Bus`, plus a description of what the backend behind them
implements:

- `Messaging`: `publish`, `request` and `subscribe`.
- `Leases`: `acquire`, `renew`, `release` and `watch`, with fencing tokens.
- `SharedState`: `get`, `put`, `cas`, `delete` and `watch`.
- `Capabilities`: which of the three a backend implements.

Three backends exist, each passing the suite:

| Backend | Crate | For |
|---|---|---|
| `InProcess` | `vizier-schema` | One process; the single node (`--role all`) runs on it. |
| NATS (`kind: nats`) | `vizier-bus-nats` | A NATS 2.11 cluster: high availability. |
| vizier (`kind: vizier`) | `vizier-bus-vizier` | `InProcess` served over TCP (and TLS) by the node running the `bus` role, with a shared secret. No high availability: a restart of that node empties leases and shared state, which the cluster recovers from by itself. |

A networked backend only has to implement the traits and pass the suite. It may also report its
connection (`Bus::with_connection`: connecting, connected or disconnected, and since when), which
`vizier agent ps` shows; a bus that reports none reads as always connected.

### The vizier bus on the wire

Frames are length-prefixed (4 MiB at most) and encoded with postcard. A client opens with `Hello`
(protocol version, its vizier version, the secret) and the server answers `Welcome` (with an id
that changes on every server start) or `Refused` (bad secret, other version, other protocol),
then closes. Messages are sent at most once, as the contract says: a message published while a
client is away is lost and counted as lag on its subscriptions. A client reconnects with backoff
(100 ms doubling to 5 s), registers its subscriptions and watches again, and catches its watches
up: a state watch reads every key under its prefix and reports what disappeared as deleted and
what is new or changed as put, and a lease watch reports a lease that has no holder any more as
expired. Lease fencing tokens follow the server's clock, so they keep rising across a restart.
The full protocol is in `specs/083-vizier-bus-master/contracts/vizier-bus-protocol.md`.

## Messaging

1. **Delivery is at-most-once.** A published message reaches each current subscriber zero or one
   times. There is no retry, no redelivery and no persistence in the contract.
2. **Ordering.** Messages published by one publisher to one subject are delivered to a given
   subscriber in publish order. There is no ordering across subjects or across publishers.
3. **Publish never blocks on subscribers.** A slow subscriber may lose messages (and is told it
   lagged); it never stalls a publisher. A subject with no subscribers is not an error for
   `publish`.
4. **Request and reply.** `request` publishes with a reply address and waits for the first reply.
   It returns an error in exactly two cases and never hangs: `Timeout` (a responder existed but did
   not answer in time) and `NoResponders` (nothing was subscribed when sent).
5. **Payload limit.** An envelope whose payload exceeds 1 MiB is refused with `PayloadTooLarge`; it
   is never truncated or partly sent. Anything bigger travels by reference: the engine stages file
   bytes in the blob store and sends the key.
6. **Subject patterns.** `exact`, `*` (exactly one token) and `>` (one or more trailing tokens,
   last position only). Anything else is an `InvalidPattern`.
7. **Identifiers are one token.** An id containing `.` or any non-token character is
   percent-encoded into a single token, so an id can never add levels or widen a subscription.

## Leases

8. **Exclusive.** At most one holder per lease name at a time; `acquire` on a held lease returns
   `LeaseHeld`.
9. **Expiry and takeover.** A lease not renewed within its TTL expires and can be acquired by
   another holder.
10. **Fencing.** Every acquisition of a name yields a strictly greater fencing token than any earlier
    one for that name, including across expiry takeovers. A storage write can reject a stale
    leader by its token.
11. **Lost lease means stop.** If `renew` returns an error, the holder has lost the lease and must
    stop the work it protected immediately.
12. **Watch.** `watch` yields acquire, expire and release events for a name.

## Shared state

13. **Compare-and-swap.** `cas(key, expected_revision, value)` succeeds only if the key's current
    revision equals `expected_revision` (`None` meaning the key must not exist), else `Conflict`;
    revisions increase on every write.
14. **Watch.** `watch(prefix)` yields put and delete events for keys under the prefix.
15. **Expiry.** `put_ttl(key, value, ttl)` writes like `put`; a key not written again within `ttl`
    is removed and `watch` yields a delete for it. Another `put_ttl` restarts the expiry; a plain
    `put` (or a `cas`) clears it. Records that must vanish with their writer, such as node
    heartbeats, use it.

## Capabilities

16. A backend reports which of messaging, leases and shared state it implements. Startup refuses a
    role that needs one the backend lacks, naming it (`vizier run` does this for every selected
    role before serving).

## Out of contract

Persistence, replay, exactly-once delivery, ordering across subjects, authentication and encryption
are not part of this contract. A backend that adds them must not change the rules above.

## Subjects

A subject is dot-separated tokens of `[A-Za-z0-9_%~-]`, at most 255 bytes, no empty token. An
identifier is written as one token by percent-encoding every byte outside `[A-Za-z0-9_-]`, so
`my.agent` becomes `my%2Eagent`.

| Subject | Carries | Direction |
|---|---|---|
| `agent.{id}.req` | a turn's request | into an agent's inbox |
| `agent.{id}.cmd` | one agent's lifecycle command | request and reply, to the agent's owner only |
| `reply.{uuid}` | the frames of one request, then an end frame | back to the requester, who subscribes first |
| `agent.{id}.memop` | a memory operation | request and reply |
| `agents.cmd` | the fleet-wide agent commands, the create among them | request and reply |
| `files.cmd` | a file upload or read | request and reply (bytes are staged in the blob store) |
| `dream.cmd` | a dream trigger | fire and forget |
| `cleanup.cmd` | a cleanup run or preview | request and reply, to the scheduler |
| `process.{node}.cmd` | a command from that node's command socket | request and reply, to that node only |
| `session.{id}.events` | a session event | fan-out; subscribers use `session.>` |
| `integration.changed` | an integration write | fan-out |
| `skill.changed` | an installed skill written or removed in the blob store | fan-out |
| `gateway.{node}.client` | a client tool call for a socket held by that gateway node | request and reply |
| `app.{id}.events` | an agent app's data, version, driver, badge or lock changed (desktop only) | fan-out; subscribers use `app.>` |
| `inbox.events` | a notification created, read state changed, or live setup changed | fan-out; each gateway decides per connection who may see it |
| `lease.{name}` | the lease name space | the `Leases` trait |

The `gateway.{node}.client` subject is reserved for the HTTP gateway work (#169) and is not created
yet. The process exit signal and a client tool's live socket stay local to the process: they are
that process's own lifecycle, not traffic between roles.

## The agent seam (#163)

The gateway side reaches an agent through one trait, `AgentsClient`
(`vizier_core::agents_client`). The operations address the agent and nothing else: no operation
takes a host, a node or a lease, and none of them reveals which node owns the agent.

| Operation | Subject |
|---|---|
| `request`, `abort` | `agent.{id}.req` |
| `update`, `delete`, `restart`, `health`, `integration_status`, `refresh_integrations` | `agent.{id}.cmd` |
| `create` | `agents.cmd` |

Only the agent's owner subscribes to `agent.{id}.cmd`, so a command reaches exactly one handler:
delivery is at-most-once, so a command a non-owner consumed would be lost.

**Two availability reasons, one kind.** An agent that cannot be reached fails with
`ErrorKind::AgentUnavailable` - the kind the WebUI and the channels read today - and the reason
travels in the message:

| Reason | What happened | How it is told apart |
|---|---|---|
| *no owner* | nobody is subscribed to the agent's subject | the bus answers `NoResponders`, so it fails at once |
| *owner lost* | a responder existed and the reply never came | the bus answers `Timeout`, so the request ends within its deadline |

## The published views (#163)

The owner writes what a gateway cannot ask for, because a gateway never learns who owns an agent.

| Key | Written by | Read by |
|---|---|---|
| `agent.{id}.health` | the host that holds the agent | `core::service` (the agent list, the health endpoint, the overview counts) |
| `agent.{id}.setup` | the setup board | `core::service` (the setup-state endpoint the WebUI polls) |

The value is `{"expires_at_ms": <ms>, "data": <payload>}`. The deadline is **in the value**,
because `SharedState` has no TTL of its own. A missing or expired entry reads as *unknown*, never
as a stale value.

## Messages

Every message is an `Envelope`: a version (`v`, currently 1; a higher one is a decode error), a
`kind`, an optional `reply_to`, headers (`traceparent` and `tracestate` for W3C trace context, plus
`x-vizier-turn-id` and `x-vizier-resumed` on a request), the unix-millisecond time it was first
queued, and a JSON payload. Unknown JSON fields are ignored, so adding an optional field is not a
version bump.

A reply stream ends with an explicit end frame when the sender goes away, which is how a requester
learns its agent stopped.

## Per-role contract

Each role has a `RoleContract` constant listing the patterns it subscribes to, the subjects it
publishes and the leases it takes, with a `validate()` that checks any entry added. On top of its
own row, **every node** subscribes to `session.>`, `inbox.events`, `app.>`, `integration.changed`,
`skill.changed`, `files.cmd` and its own `process.{node}.cmd` (each engine's event pump, file
commands and command socket), and may publish the event families and `process.*.cmd`
(`EVERY_NODE_SUBSCRIBES`, `EVERY_NODE_PUBLISHES`). `crates/vizier-fleet/tests/contracts.rs` runs
each role on a recording bus and fails on any subject outside its contract, and
`vizier fleet nats-permissions` turns the contracts into NATS permissions.

| Role | Needs from the bus | Subscribes | Publishes | Leases |
|---|---|---|---|---|
| `gateway-http` | messaging, leases, shared state | `session.>`, `inbox.events`, `gateway.*.client` | `agent.*.req`, `agent.*.cmd`, `agents.cmd`, `integration.changed`, `skill.changed`, `files.cmd`, `dream.cmd`, `cleanup.cmd` | none |
| `gateway-grpc` | messaging, leases, shared state | as `gateway-http` | as `gateway-http` | none |
| `worker` | messaging, leases, shared state | `agent.*.req`, `agent.*.cmd`, `dream.cmd`, `integration.changed`, `skill.changed`, `files.cmd` | `session.*.events`, `inbox.events`, `gateway.*.client` | `lease.agent.*` |
| `channels` | messaging, leases, shared state | `session.>`, `integration.changed` | `agent.*.req`, `agent.*.cmd` | `lease.reader.*` |
| `control` | messaging, leases, shared state | `agents.cmd`, `dream.cmd`, `cleanup.cmd` | `agent.*.req`, `agent.*.cmd`, `dream.cmd`, `cleanup.cmd`, `inbox.events` | `lease.leader` |

## Cluster keys in shared state

| Key | Written by | Read by |
|---|---|---|
| `cluster.version` | the first node, then the node that moves the schema forward | every node at start (protocol, schema and engine capabilities must match) |
| `cluster.leader` | the control node that wins `lease.leader` | `agent ps`, `/health/cluster` |
| `node.{id}` | every node's heartbeat, with an expiry | control placement, `agent ps`, `/health/cluster` |
| `placement.agent.{id}` | the control leader: the agent's worker and epoch, or why it has none | workers (to take or let go), `agent ps`, `/health/cluster` |
| `reader.{integration}` | the channels node reading the bot, every 10 s with a 30 s expiry | every other node's channel board (agent health, integration status) |
| `drain.agent.{id}` | the worker draining the agent: from, to, start and deadline, with the agent lease's expiry | `agent ps`, `/health/cluster` |

## Testing a role alone

`vizier-fleet::testing::Harness` builds a role on an in-process bus with embedded storage, and a
`ScriptedPeer` plays its neighbours. See the module documentation of `vizier-fleet`'s `testing`
module and `crates/vizier-fleet/tests/roles.rs`.

## Writing a backend

Implement `Messaging`, `Leases` and `SharedState` (or only the ones you support, and advertise
exactly those in `Capabilities`), then run the suite from your crate's own test:

```rust
#[tokio::test(start_paused = true)]
async fn my_backend_passes_conformance() {
    let report = vizier_schema::conformance::run(|| my_backend_bus()).await;
    assert!(report.is_ok(), "\n{report}");
}
```

The suite waits out lease TTLs with `tokio::time::sleep`, so run it on a paused clock. A group for a
capability the backend does not advertise is reported as skipped. The suite is tested against
deliberately faulty backends (a timeout in place of `NoResponders`, reordered messages, an ignored
payload limit, a reused fencing token, an ignored TTL) to prove it fails when it should.

## Rules and checks

| Rule | Conformance check |
|---|---|
| 1 | not testable on one process; covered by rule 3's check |
| 2 | `per_subject_ordering` |
| 3 | `publish_without_subscribers` |
| 4 | `request_reply`, `no_responder_error`, `request_timeout` |
| 5 | `payload_limit_refusal` |
| 6 | `wildcard_matching` |
| 7 | `id_encoding_is_one_token` |
| 8 | `lease_exclusive` |
| 9 | `lease_expiry_and_takeover` |
| 10 | `fencing_token_monotonic` |
| 11 | `lease_renew_after_loss_fails` |
| 12 | `lease_watch` |
| 13 | `state_cas` |
| 14 | `state_watch` |
| 15 | `state_ttl_expiry`, `state_ttl_rewrite_extends`, `state_put_clears_ttl` |
| 16 | `Bus::require` unit test (`require_names_the_missing_capability`) and the harness test in `vizier-fleet/tests/roles.rs` |

## Gateway reads of agent state

What the HTTP gateway reads about agents, and where each comes from on a node that runs none.

| Read | Source on a gateway node |
|---|---|
| Agent list, config, shares | storage |
| Agent health, setup progress, build errors | `agents::views` shared-state reads (`agent.{id}` keys) |
| An agent still being created | this node's setup board, then shared state once stored |
| Turns, commands, cancels | the agent seam over the bus (`agent.{id}.req`, `agents.cmd`) |
| Session frames | `session.{id}.events`, batched deltas from other nodes |
| Client tool calls | `gateway.{node}.client`, answered by the socket's own gateway |
| Chat platform reader health | the channels role's board; on a gateway it moves to shared state with the channels role |
