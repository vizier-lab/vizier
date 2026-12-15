# Quickstart: verifying Fleet cluster roles

Every check uses an agent on the offline `dummyplug` provider (protocol: `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). No provider keys.

## 0. Single node is unchanged

```sh
just run                       # --role all, in-process bus, no fleet section
```

1. Create a dummyplug agent `alpha` in the WebUI and send `hello`. **Expect** the dummyplug echo reply, saved once in history.
2. `GET /api/v1/utils/capabilities` without logging in. **Expect** `200`, `features` listing the full build, `flavour: "full"`.
3. `vizier agent ps`. **Expect** the same output as before plus `roles: all`; no `NODES` table on a single node.

## 1. Bring up the cluster

```sh
docker compose -f examples/fleet/high-availability/docker-compose.yml -f examples/fleet/high-availability/compose.dummyplug.yml up -d
# gateway-1, gateway-2, worker-1, worker-2, channels-1, control-1, control-2,
# grpc-1, nats-1..3, postgres, s3
```

**Expect** every container healthy within 60 s; `vizier agent ps` (run against gateway-1) lists 8 nodes, one control node as leader.

## 2. A turn crosses nodes (US1)

1. Through gateway-1, create dummyplug agent `alpha`. **Expect** `agent ps` shows `alpha` on worker-1 or worker-2.
2. Open the conversation in tab A on gateway-1 (`:9999`) and tab B on gateway-2 (`:9998`).
3. In tab A send `{"tool":"think","arguments":{"thought":"cross node"}}` (a dummyplug tool turn). **Expect** both tabs show the tool call and the echoed result; history has the turn once.
4. Through gateway-2 send `context`. **Expect** the context block echo in both tabs.

## 3. A worker dies mid-turn (US2)

1. Send `{"tool":"think","arguments":{"thought":"step one"},"say":"working","delay_ms":10000}` to `alpha` (dummyplug waits 10 s before the tool call).
2. Within those 10 s, `docker compose kill <alpha's worker>`.
3. **Expect** within 25 s: `agent ps` shows `alpha` on the other worker; the turn completes, its reply marked resumed; history contains no saved step twice.
4. Restart the killed worker. **Expect** it rejoins; `alpha` stays where it is unless the join rebalance moves it (at most one agent per join).

## 4. A paused worker cannot write (US2)

1. Send the same delayed message to `alpha`; during the delay, `docker compose pause <owner>` for 30 s, then `unpause`.
2. **Expect** the other worker resumed the turn; the unpaused worker logs `lease lost` and stops `alpha`; no step from it appears after the takeover.

## 5. Control failover, exactly once (US3)

1. Create a one-shot task for `alpha` due in 40 s (message `context`).
2. At ~30 s, kill the leader control node.
3. **Expect** the standby leads within 20 s (a TTL plus a third); at the due time the task runs once: one `task_run` row, one reply in the task session.
4. Repeat with a cron task every minute across three failovers. **Expect** one run per minute, none missing.

## 6. One reader per bot (US4)

Uses a fake Discord endpoint that this feature adds for the channels role tests, wired in by the compose override `examples/fleet/high-availability/compose.fake-discord.yml` (the override points the Discord reader at it; how it does so is settled in the channels PR).

1. Add a Discord integration for `alpha`, then scale channels to 2. **Expect** the fake endpoint sees exactly one gateway connection; `agent ps` shows its holder.
2. Post `context` from the fake chat. **Expect** the reply in the same fake channel.
3. Kill the holder. **Expect** within 20 s exactly one connection again, from the other channels node.

## 7. Refusals and visibility (US5)

Each must exit with code 2 before writing anything, the message naming the cause and no secret:

```sh
vizier run --role worker                                   # SQLite config → storage_not_shared
vizier run --role worker --config cluster-no-bus.yaml      # bus_missing
VIZIER_ENCRYPTION_KEY= vizier run --role worker --config cluster.yaml   # encryption_key_missing
```

Start a node built with `--no-default-features --features role-worker,bus-nats` against the cluster. **Expect** it joins as a worker: only the engine's capabilities must match, and `vizier` always builds the full engine. An engine built without a capability (a custom binary on `vizier-core`, see `docs/src/configuration/build-flavours.md`) is refused with `capabilities_mismatch` naming the missing names; `cargo test -p vizier-fleet --test cluster` covers that.

`vizier agent ps` on any node **expects** nodes, roles, leader, reader holders and each agent's node.

## 8. Lean build hides features (US6)

Needs a server whose engine lacks `channel-discord`: a binary on `vizier-core` built without it (`vizier` itself always enables the full engine). `just web-check` covers the WebUI side and the service tests cover the refusals.

1. Open Integrations → Add. **Expect** no Discord entry.
2. `POST /api/v1/integrations` with kind `discord`. **Expect** `422`, `code: "capability_unavailable"`, `data.flag: "channel-discord"`.
3. Open the agent form. **Expect** no Docker shell option without `addon-docker`.

## 9. gRPC (US7)

```sh
grpcurl -H "authorization: Bearer $TOKEN" localhost:50051 list            # every service, from reflection
grpcurl -H "authorization: Bearer $TOKEN" localhost:50051 vizier.v1.Agents/ListAgents
```

1. **Expect** `ListAgents` to return the same agents as `GET /api/v1/agents`, as typed fields.
2. Without the header: `UNAUTHENTICATED`. Revoke the key, call again: `UNAUTHENTICATED` on the next call.
3. On a lean build without `channel-discord`, `vizier.v1.Integrations/CreateIntegration` with kind `discord`. **Expect** `FAILED_PRECONDITION` with `vizier-error-bin` carrying `code: "capability_unavailable"`. Covered by the tests in `crates/vizier-grpc/src/status.rs`, as such a build is not one `vizier` produces.
4. Open `vizier.v1.Chat/StreamTopicChat`, send `{"json": {"agent_id": "alpha", "channel_id": "webui", "topic_id": …}}`, then a request frame with `context`. **Expect** the same frames a WebSocket on the same topic receives, each one WebSocket message as JSON in `json`.

## Automated equivalents

- `cargo test -p vizier-schema` (conformance, in-process) and `NATS_URL=… cargo test -p vizier-bus-nats`.
- `cargo test -p vizier-fleet` (each role alone; two-node tests on one in-process bus).
- `cargo test -p vizier-http --test conformance` (single node, bus-backed, every rpc over gRPC).
- `cargo test -p vizier-grpc` (proto in sync with OpenAPI, message round trips, every operation served).
- `cargo test -p vizier --no-default-features --features role-<each>` (each role alone, as CI does).
- `just web-check` (capability store and gated areas).
