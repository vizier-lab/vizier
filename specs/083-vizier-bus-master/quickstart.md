# Quickstart: verifying the vizier bus, master role and draining

Every check uses agents on the offline `dummyplug` provider (protocol: `specs/008-dummyplug-provider/contracts/dummyplug-protocol.md`). No provider keys. The delayed-turn message used below is the one spec 082's quickstart uses:

```text
{"tool":"think","arguments":{"thought":"step one"},"say":"working","delay_ms":10000}
```

## 0. Nothing changes for a single node

```sh
just run                      # --role all, no fleet section
```

1. Create dummyplug agent `alpha`, send `hello`. **Expect** the echo reply, saved once.
2. `vizier run --role all,bus`. **Expect** refusal with `bus_role_with_all`.

## 1. Bring up master and two workers, no NATS

```sh
docker compose -f examples/fleet/single-master/docker-compose.yml -f examples/fleet/single-master/compose.dummyplug.yml up -d
# master-1, worker-1, worker-2, postgres, s3 — no nats containers
```

**Expect** all healthy within 60 s. `vizier agent ps` on master-1 shows `roles: master`, bus `vizier (local)`, and three nodes; each worker shows bus `vizier`, `connected`.

## 2. Chat across nodes (US1)

1. Create agents `alpha` … `zeta` (six). **Expect** `agent ps` places three on each worker.
2. In the WebUI on master-1, send `{"tool":"think","arguments":{"thought":"cross node"}}` to `alpha`. **Expect** the tool call and echoed result stream in; history holds the turn once.
3. Create a one-shot task for `beta` due in 30 s (message `context`). **Expect** it runs once.

## 3. Wrong secret, wrong address (US1)

1. Start a third worker with a different `VIZIER_BUS_TOKEN`. **Expect** it exits with `bus_refused` (wrong token); `docker compose logs` of both containers contain no token value (`grep` for it: zero matches).
2. Start it with `fleet.bus.url` pointing at a closed port. **Expect** `bus_unreachable` within 10 s.

## 4. Scale out with draining (US2, US3)

1. Send the delayed message to `alpha` (on worker-1, say).
2. Within the 10 s, start `worker-3` with only bus address, token, storage settings and encryption key.
3. **Expect**: `worker-3` joins; the rebalance moves agents to it one at a time, idle ones first. If `alpha` is chosen, `agent ps` shows it `draining → worker-3`. The reply completes on worker-1 and is **not** marked resumed, and `alpha` lands on worker-3 within 10 s after the reply.
4. Send `hello` to `alpha` during step 3's drain. **Expect** it runs after the delayed turn, on the new owner, in order.

## 5. Drain deadline (US3)

1. Set `fleet.drain_deadline: 5s` on workers, restart them.
2. Send the delayed message to `alpha`, then stop its worker gracefully (`docker compose stop`, grace 30 s).
3. **Expect**: the worker logs a drain with outcome `deadline` after 5 s; another worker resumes the turn (marked resumed); the stopped container exits within 10 s of the stop command.

## 6. Graceful scale-in without deadline pressure (US2, US3)

1. With the default 60 s deadline, send the delayed message to `alpha`, then `docker compose stop` its worker (grace 70 s).
2. **Expect**: the node shows `draining` in `agent ps` at once; its other, idle agents move within a few seconds; `alpha`'s reply completes unmarked; the container exits right after, well before the grace period.

## 7. A worker crashes (unchanged from 082, now on this bus)

1. Send the delayed message to `alpha`; `docker compose kill` its worker.
2. **Expect** within 25 s: `alpha` on another worker, the turn resumed from the last saved step, no saved step repeated.

## 8. The master restarts (US4)

1. Send the delayed message to `alpha`; `docker compose restart master-1`.
2. **Expect**: workers log `bus disconnected`, stop `alpha` within the lease TTL, reconnect with backoff, log `bus restarted` (new instance); `alpha` runs again within TTL + 10 s of master-1 being healthy; the turn resumed; `agent ps` shows the same node list (no stale node left over).
3. Send `hello` to every agent. **Expect** every one answers (none stuck behind a refused fence or ignored placement).

## 9. Switch the cluster to NATS (US5)

```sh
docker compose -f examples/fleet/single-master/docker-compose.yml down   # data volumes kept
cp examples/fleet/single-master/.env examples/fleet/high-availability/.env   # same passwords and keys
docker compose -f examples/fleet/high-availability/docker-compose.yml -f examples/fleet/high-availability/compose.dummyplug.yml up -d
```

**Expect** the same agents, histories and tasks; `hello` to `alpha` answers.

## 10. Automated

```sh
cargo test -p vizier-bus-vizier                         # conformance over duplex, protocol, reconnect
VIZIER_BUS_SLOW_TESTS=1 cargo test -p vizier-bus-vizier # conformance over TCP + TLS, real clock
cargo test -p vizier-fleet                              # drain, idle-first, epoch floor, two_nodes on vizier bus
cargo test -p vizier --no-default-features --features role-bus
cargo test -p vizier --no-default-features --features bus-vizier,role-worker
```
