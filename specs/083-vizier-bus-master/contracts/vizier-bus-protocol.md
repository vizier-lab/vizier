# Contract: the vizier bus protocol

The wire between a vizier bus client (any node with `fleet.bus.kind: vizier`) and the `bus` role. Both ends are built from the same crate (`vizier-bus-vizier`) and a cluster runs one build, so the protocol is versioned but not negotiated: a mismatch is refused.

## Transport

- TCP, one connection per client node, optionally inside TLS 1.3 (rustls).
- Frames: a 4-byte big-endian length, then that many bytes of one postcard-encoded `Frame`. Largest frame 4 MiB; a longer one closes the connection. (Envelope payloads stay at `MAX_PAYLOAD` = 1 MiB, checked by the client before sending and again by the server.)
- The server reads one connection's frames in order and applies messaging operations in that order (keeps rule 2). Calls that wait (`request`, lease and state calls) run concurrently and answer by `call` id in any order.

## Handshake

The first client frame MUST be `Hello`; anything else closes the connection.

```text
Hello    { proto: u16 = 1, wire: u8 = WIRE_VERSION, fleet: u32 = FLEET_PROTOCOL,
           token: String, client: String }               client → server
Welcome  { instance: u128, fleet: u32 }                  server → client
Refused  { reason: RefuseReason }                         server → client, then close

RefuseReason = BadToken | ProtoMismatch { have: u16 } | FleetMismatch { have: u32 }
             | WireMismatch { have: u8 }
```

`token` is compared in constant time. A refusal is logged on the server as `bus: refused <peer>: <reason class>`, never with the token. A client that is refused at startup exits with the matching validation message (see fleet-config.md); after startup, it keeps retrying with backoff and logs once per reason.

`instance` is random per server start. A client that sees a different `instance` after reconnecting knows the bus restarted (logged at `warn`).

## Operations (client → server)

Every operation that expects an answer carries `call: u64`, unique per connection.

```text
Publish     { subject, envelope }                            no answer
Request     { call, subject, envelope, timeout_ms }          → Reply { call, Result<Envelope> }
Subscribe   { call, sub: u64, pattern }                       → Done { call, Result<()> }
Unsubscribe { sub }                                           no answer

Acquire     { call, name, ttl_ms }                            → LeaseReply { call, Result<LeaseWire> }
Renew       { call, lease: LeaseWire }                        → LeaseReply
Release     { call, lease: LeaseWire }                        → Done { call, Result<()> }
WatchLease  { call, watch: u64, name }                        → Done
LeaseHolder { call, name }                                    → Holder { call, Option<(holder, token)> }

Get         { call, key }                                     → Value { call, Result<Option<Versioned>> }
Put         { call, key, value }                              → Rev { call, Result<Revision> }
PutTtl      { call, key, value, ttl_ms }                      → Rev
Cas         { call, key, expected: Option<Revision>, value }  → Rev
Delete      { call, key }                                     → Done
WatchState  { call, watch: u64, prefix }                      → Done
Snapshot    { call, prefix }                                  → Entries { call, Result<Vec<(String, Versioned)>> }
Unwatch     { watch }                                         no answer

Ping        { call }                                          → Pong { call }
```

`LeaseWire { name, holder, token, ttl_ms, revision }` is `Lease` without `expires_at`, which is a local monotonic `Instant`. The client sets `expires_at` to the time it **sent** the call plus the TTL, never the time the answer arrived, so its view of a lease's expiry is never later than the server's.

`Result<T>` carries `BusError` as-is (all variants are plain data). A subscription or watch is acknowledged with `Done`, so a publish made after `subscribe` returns is never missed; the client keeps the handle when no answer comes, since the next reconnection registers it again. `LeaseHolder` is the internal call a reconnecting client makes per lease watch.

## Pushes (server → client)

```text
Deliver      { sub, subject, envelope }
Lagged       { sub, count }                   messages the server-side queue dropped
LeaseEvent   { watch, event: LeaseEvent }
StateEvent   { watch, event: StateEvent }
```

The server forwards each subscription through the connection's outgoing queue. If the client is slow, the server-side `InProcess` subscription fills and drops (rule 3: no publisher ever waits on a slow node), and the count reaches the client as `Lagged`.

## Liveness

The client sends `Ping` every 5 s when idle; no frame from the server for 15 s closes the connection. The server closes a connection that sent nothing for 30 s. A closed connection drops its subscriptions and watches on the server. It does **not** release its leases; they expire by TTL (rule 9), so ownership never moves sooner than a lease allows.

## Reconnection (client)

On loss, the client:

1. fails every in-flight call: `Request` → `Timeout`, lease and state calls → `Closed`;
2. drops publishes until connected, adding each to every subscription's lag (at-most-once);
3. reconnects with backoff, sends `Hello`, then re-sends `Subscribe`, `WatchLease` and `WatchState` for every live handle, with the same local ids;
4. for each state watch, sends `Snapshot(prefix)` and emits `Delete` for keys it had reported present that are absent and `Put` for keys that are new or whose revision differs; for each lease watch, emits `Expired` when a fresh `LeaseHolder` call shows no holder.

Handles the application holds (`Subscription`, `StateWatch`, `LeaseWatch`) stay open across reconnects; they close only when the application drops them or the bus is shut down.

## Server internals that are part of the contract

- Lease tokens: `max(previous + 1, unix_micros_now)` (data-model.md).
- No durable state; restart = empty bus.
- Conformance: the server + client pair passes `vizier_schema::conformance::run` with every capability advertised.
