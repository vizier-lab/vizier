# Tasks: Google Workspace Add-on for Gmail (081)

**Input**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md), [data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md), [mockups/](./mockups/)

**Tests**: included — the specification asks for a user-visible test plan (positive, negative, anomaly), so
every story carries its tests before its implementation.

**Organization**: one phase per user story; US1 and US2 are both P1 and independent (the panel works with no
ingestion, ingestion works with no panel).

## Format

`- [ ] T### [P?] [US#] Description with exact file path` — `[P]` only when the task touches files no other
unfinished task touches.

## Path Conventions

Engine in `crates/vizier-core/src/`, routes in `crates/vizier-http/src/api/v1/`, UI in `webui/app/`, specs in
`specs/081-google-addon/`, deployment artifacts in `deploy/google/`.

---

## Phase 1: Setup (shared infrastructure)

- [ ] T001 Add the `addon-gmail` feature to `crates/vizier-core/Cargo.toml` (no new dependency), add it to `full`, and add its paths plus the flag to the CI `changes` job in `.github/workflows/ci.yml`
- [ ] T002 [P] Create the module skeleton with `#![cfg(feature = "addon-gmail")]`-style gating in `crates/vizier-core/src/gmail/mod.rs` and declare it in `crates/vizier-core/src/lib.rs`
- [ ] T003 [P] Add `GoogleConfig` (enabled, distribution, mode, public_url, client_id, client_secret, pubsub, limits, endpoints) with validation and redaction in `crates/vizier-core/src/config/google.rs`, and wire the `google` key into `crates/vizier-core/src/config.rs`
- [ ] T004 [P] Create `google_mailbox`, `google_mail_event`, `google_draft`, `google_push_delivery` (columns, unique indexes and the partial watch index per `data-model.md`) in `crates/vizier-core/src/storage/sqlite/mod.rs::init_google_schema`, called from the schema init chain
- [ ] T005 [P] Write `crates/vizier-core/src/storage/sql/postgres/migrations/0021_google_gmail.sql` with the same tables in PostgreSQL types and the same indexes
- [ ] T006 [P] Define `GoogleStorage` (mailbox CRUD, event insert-or-ignore, status transitions, delivery insert-or-ignore, draft upsert, purge) in `crates/vizier-core/src/storage/google.rs` and add it to `VizierStorageProvider` in `crates/vizier-core/src/storage/mod.rs`
- [ ] T007 Implement `GoogleStorage` for `SqlStorage` in `crates/vizier-core/src/storage/sqlite/google.rs`, with `Dialect`-safe SQL only (no parallel PostgreSQL trait impl)
- [ ] T008 [P] Add the integration icon `crates/vizier-http/assets/integrations/gmail.svg` and register it with the other kind icons in `crates/vizier-http/src/api/v1/integrations.rs`
- [ ] T009 [P] Add `crates/vizier-core/examples/google_stub.rs`: a local HTTP stub serving `/jwks`, `/token`, `/authorize`, `/revoke`, `/gmail/v1/users/me/profile|history|messages|drafts`, signing RS256 tokens with a fixture key, logging every call — the offline harness for `quickstart.md` B

**Checkpoint**: the crate builds with and without the flag; `cargo test -p vizier-core --no-default-features --features addon-gmail` runs (no tests yet).

---

## Phase 2: Foundational (blocking every story)

**⚠️ No user story can start until this phase ends.**

- [ ] T010 Define the `GoogleApi` trait (profile, watch, stop, history, get_message, create_draft, update_draft, list_labels, search) in `crates/vizier-core/src/gmail/client.rs` and implement `HttpGoogleApi` with per-call timeouts, `Retry-After` handling and JSON error mapping
- [ ] T011 [P] Implement the OAuth client — consent URL (with `access_type=offline`, `include_granted_scopes=true`, conditional `prompt=consent`), code exchange, refresh, revoke, `invalid_grant` classification — in `crates/vizier-core/src/gmail/oauth.rs`
- [ ] T012 [P] Implement push-token verification (RS256, `kid` lookup, JWKS cache with one forced refresh on unknown `kid`, `iss`/`aud`/`email`/`email_verified`/`exp` checks, 60 s leeway and **no** `iat` freshness rule) in `crates/vizier-core/src/gmail/jwt.rs`
- [ ] T013 [P] Implement the push envelope decoder (base64/base64url tolerant, exact two-field payload, 64 KiB cap) in `crates/vizier-core/src/gmail/push.rs`
- [ ] T014 [P] Implement the incremental history sync and the bounded full resync (404 → full, `max_messages_per_sync`, monotonic cursor, `history_kind` and `recovered_count`) in `crates/vizier-core/src/gmail/history.rs`
- [ ] T015 [P] Implement watch registration, renewal decision (renew at 50% of remaining life and always inside 24 h), stop, and the one-active-watch ownership rule in `crates/vizier-core/src/gmail/watch.rs`
- [ ] T016 Implement the `GmailMailboxes` pump — a single process-wide task with a 60 s tick, per-mailbox jobs, exponential backoff, a `Gate` check before work, and a `run` that never returns while healthy — in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T017 Spawn the pump in `crates/vizier-core/src/runtime.rs` (only with the feature and a configured `vizier.google`) and hold its handle in `crates/vizier-core/src/dependencies.rs` as `deps.gmail: Option<GmailMailboxes>`
- [ ] T018 [P] Build the card model and JSON encoder (cap 6 widgets, 2,000 chars per paragraph, `RenderActions` envelope, no HTML) in `crates/vizier-core/src/gmail/cards.rs`
- [ ] T019 [P] Build the RFC 5322 draft writer (threading headers, `Re:` once, text+HTML alternative, quoted original, RFC 2047 encoded words, UTF-8/quoted-printable, 256 KiB cap) in `crates/vizier-core/src/gmail/mime.rs`
- [ ] T020 Add `VizierChannelId::Gmail(String, String)` with `to_slug` → `gmail__<connection>__<thread>`, `usage_activity` → `UsageActivity::Gmail` (new variant, appended), and no `platform()` answer in `crates/vizier-core/src/schema/session.rs` and `crates/vizier-core/src/schema/usage.rs`
- [ ] T021 Implement the `google_gmail` `IntegrationKind` (family Channel, fields `mode`/`policy`/`refresh_token` (`Secret`)/`scopes`/`email`, `validate`, `missing`, `contribute` of the four tools, no `reader`) in `crates/vizier-core/src/integrations/kinds/google_gmail.rs` and register it in `IntegrationKinds::builtin()`
- [ ] T022 [P] Implement `service::gmail` (connect, update, disconnect, resync, status, list, and the permission checks `view_google`/`manage_google`) in `crates/vizier-core/src/service/gmail.rs`
- [ ] T023 [P] Unit tests for T010–T014: token verification (valid, wrong `aud`, wrong `email`, expired, unknown `kid`, bad signature), envelope decoding (padding, URL-safe, oversize, malformed), history (incremental page loop, 404 → full, cursor never decreases) in `crates/vizier-core/src/gmail/tests.rs`

**Checkpoint**: the pump runs and does nothing without a connection; all foundational tests pass with the flag alone.

---

## Phase 3: User Story 1 — Ask Vizier about the open email (P1) 🎯 MVP

**Goal**: the Gmail panel works with no ingestion: summarise, ask, draft, compose.

**Independent Test**: quickstart B5 — open message → C2 → Summarise → C3 → Refresh → C4; Draft a reply → C5 and one draft in the stub, none sent.

### Tests

- [ ] T024 [P] [US1] Positive: card request for a linked mailbox returns C2 with the agent's name and the message subject, from `crates/vizier-http/tests/google.rs`
- [ ] T025 [P] [US1] Negative: an unlinked Google address returns C1 and the Gmail API is never called (assert on the stub), from `crates/vizier-http/tests/google.rs`
- [ ] T026 [P] [US1] Anomaly: a card request with a forged or expired `systemIdToken`, or one signed for another audience, is refused 401 and starts no turn, from `crates/vizier-http/tests/google.rs`
- [ ] T027 [P] [US1] Anomaly: a summarise whose turn outlives the add-on budget returns C3 (working) with a turn id, and Refresh returns C4 **without** a second turn (conversation turn count is 1), from `crates/vizier-http/tests/google.rs`
- [ ] T028 [P] [US1] Anomaly: a thread whose subject is Arabic with an encoded-word header and whose body is Japanese renders in the card byte-identical (round-tripped through the JSON), from `crates/vizier-core/src/gmail/tests.rs`
- [ ] T029 [P] [US1] Anomaly: two Draft-a-reply presses with the same request id leave one draft and log one `PUT`, from `crates/vizier-core/src/gmail/tests.rs`

### Implementation

- [ ] T030 [US1] Implement the `/api/v1/google/addon` handler: verify `systemIdToken`, resolve the mailbox from `users.getProfile`, dispatch by trigger (contextual/homepage/compose) and by action parameter, in `crates/vizier-http/src/api/v1/google.rs`
- [ ] T031 [US1] Implement card C2/C6/C7 builders (message snippet, recent threads, compose draft source) in `crates/vizier-core/src/gmail/cards.rs`
- [ ] T032 [US1] Implement start-turn (`action=summarize|ask|draft`): build the `VizierRequest` on `VizierChannelId::Gmail`, send it through `send_request` from a short-lived receiver, persist `turn id → request id`, return C3 in `crates/vizier-core/src/gmail/turn.rs`
- [ ] T033 [US1] Implement refresh/read (`action=refresh`): read the reply channel or the conversation's last answer by turn key, render C4 or C3, never re-send in `crates/vizier-core/src/gmail/turn.rs`
- [ ] T034 [US1] Implement the draft path: on a finished `draft` turn, build the MIME message, create the draft in the thread, persist `google_draft`, render C5 in `crates/vizier-core/src/gmail/turn.rs`
- [ ] T035 [US1] Implement C1 (unlinked) with a one-time code, a 10-minute expiry and a single use, redeemed at `POST /api/v1/google/connections/code` in `crates/vizier-core/src/service/gmail.rs` and `crates/vizier-http/src/api/v1/google.rs`
- [ ] T036 [US1] Implement the compose action (`UpdateDraftActionResponse` when a draft is open, `ComposeActionResponse` otherwise, never send) in `crates/vizier-core/src/gmail/cards.rs`
- [ ] T037 [US1] Enforce the panel's own budget: if the turn has not finished within 20 s, return C3 rather than waiting, in `crates/vizier-http/src/api/v1/google.rs`
- [ ] T038 [US1] Map every panel failure to one sentence and a `Try again` action, and record it on the connection, in `crates/vizier-core/src/gmail/turn.rs`

**Checkpoint**: the panel is usable on a deployment with `mode: panel` and no Pub/Sub at all.

---

## Phase 4: User Story 2 — A mailbox reaches Vizier (P1)

**Goal**: connect, watch, receive push, ingest incrementally, notify.

**Independent Test**: quickstart B2–B3 and B6/H5–H6 — connect, post a signed push, see one event and one notification; replay it and see no second one.

### Tests

- [ ] T039 [P] [US2] Positive: `POST /push` with a valid token and an unknown-to-history `historyId` creates one delivery, one event and one notification, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T040 [P] [US2] Negative: a push with no token, a wrong `aud`, or a wrong service-account `email` is 401 and writes no delivery row beyond `refused`, from `crates/vizier-http/tests/google.rs`
- [ ] T041 [P] [US2] Anomaly: the same `messageId` delivered five times yields one delivery row, one event, one notification, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T042 [P] [US2] Anomaly: two different notifications covering one Gmail message yield one event, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T043 [P] [US2] Anomaly: a notification with a `historyId` lower than the stored one is acked `stale` and leaves the cursor unchanged, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T044 [P] [US2] Anomaly: a push for a mailbox with no connection is acked 200 `unknown_mailbox` and does not retry, from `crates/vizier-http/tests/google.rs`
- [ ] T045 [P] [US2] Anomaly: a 25 MB message with a ZIP attachment ingests attachment metadata only, and no body fetch happens until a turn asks, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T046 [P] [US2] Anomaly: Gmail answering 429 makes the pump back off and retry without losing the event, and the connection shows a delay not an error, from `crates/vizier-core/tests/gmail_ingest.rs`

### Implementation

- [ ] T047 [US2] Mount `POST /api/v1/google/push` outside `require_auth` with a 64 KiB body limit and the shared per-address miss bucket in `crates/vizier-http/src/api/v1/mod.rs`, and implement the handler (verify → decode → insert-or-ignore delivery → enqueue → 200, with no Gmail call inline) in `crates/vizier-http/src/api/v1/google.rs`
- [ ] T048 [US2] Implement `oauth/start` and `oauth/callback` with single-use `state` bound to person and mode, profile lookup, and create-or-update in `crates/vizier-http/src/api/v1/google.rs`
- [ ] T049 [US2] Implement connect: exchange the code, store the grant in `integration.settings`, register the watch, write `google_mailbox`, in `crates/vizier-core/src/service/gmail.rs`
- [ ] T050 [US2] Implement the ingest job: `history.list` from the stored cursor, per-message insert, self-sent/label/draft filtering, and status writes, in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T051 [US2] Emit one inbox notification per accepted inbound message (sender + subject, capped) through the existing `Notifications` service in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T052 [US2] Implement the reconciliation timer (15 min per watching connection, plus startup) and the 404 full-resync path in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T053 [US2] Implement `DELETE /connections/{id}` (best-effort `stop`, delete secret, keep conversations) and `POST /connections/{id}/resync` in `crates/vizier-core/src/service/gmail.rs`
- [ ] T054 [US2] Add `GET /connections`, `GET /connections/{id}` and `GET /connections/{id}/events` with the `google` permissions and the same-404 rule in `crates/vizier-http/src/api/v1/google.rs`
- [ ] T055 [US2] Report `google_addon`/`google_distribution` in `GET /utils/capabilities` in `crates/vizier-http/src/api/v1/utils.rs`

**Checkpoint**: ingestion works end to end against the stub; US1 still passes with ingestion off.

---

## Phase 5: User Story 3 — The agent answers on its own (P2)

**Goal**: policy `draft` starts one turn per new inbound message in a thread and files one draft.

**Independent Test**: set `policy: draft`, post a push for a new message, see one turn, one draft and one notification, with no action in Gmail.

### Tests

- [ ] T056 [P] [US3] Positive: three `messageAdded` records in one thread produce one turn and one draft, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T057 [P] [US3] Negative: a message whose `From` is the linked address starts no turn and is stored `ignored/self_sent`, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T058 [P] [US3] Anomaly: a foreign draft already in the thread is never overwritten (`foreign_draft` refusal) and the agent's answer stays in the conversation, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T059 [P] [US3] Anomaly: a model failure ends the turn with `failed/draft_failed`, notifies once, and the next message is still ingested, from `crates/vizier-core/tests/gmail_ingest.rs`

### Implementation

- [ ] T060 [US3] Implement the policy branch (`notify` = record only; `draft` = one turn per thread per batch) in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T061 [US3] Implement self-sent detection (From/`SENT` label, plus the person's address list from settings) in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T062 [US3] Implement the automatic turn: request on the thread conversation, reply → draft, draft row, notification "Draft ready", in `crates/vizier-core/src/gmail/turn.rs`
- [ ] T063 [US3] Implement the foreign-draft guard (compare `gmail_draft_id` with `google_draft`) and the "never overwrite" refusal in `crates/vizier-core/src/gmail/turn.rs`
- [ ] T064 [US3] Render one notification per automatic draft, with the thread subject capped and no body, in `crates/vizier-core/src/gmail/mailbox.rs`

**Checkpoint**: a mailbox at `policy: draft` answers mail unattended; `notify` still costs no model call.

---

## Phase 6: User Story 4 — The connection stays healthy (P2)

**Goal**: renewal, revocation, reconnect gap fill, disconnect mid-flight, restart durability.

**Independent Test**: quickstart B6 — stop the stub, revoke, reconnect, restart Vizier mid-push, and watch each state.

### Tests

- [ ] T065 [P] [US4] Positive: a watch inside 24 h of expiry is renewed and the stored expiry moves forward with no notification, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T066 [P] [US4] Negative: `invalid_grant` moves the connection to `needs_authorisation`, raises exactly one notification, and stops all Gmail calls, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T067 [P] [US4] Anomaly: Vizier killed between a delivery insert and the sync leaves the event recoverable on the next start (no lost mail, no duplicate), from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T068 [P] [US4] Anomaly: disconnect while a turn is running completes the turn, files no draft, and reports `draft_failed/unauthorised` rather than retrying forever, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T069 [P] [US4] Anomaly: an expired watch across a two-day stop is renewed first, then reconciled, and every gap message is ingested once, from `crates/vizier-core/tests/gmail_ingest.rs`
- [ ] T070 [P] [US4] Anomaly: a second connection to the same mailbox is `passive`, the first keeps `watching`, and the partial unique index refuses a second `watching` row, from `crates/vizier-core/src/storage/sqlite/google.rs` tests

### Implementation

- [ ] T071 [US4] Implement the renewal loop and its failure states in `crates/vizier-core/src/gmail/watch.rs` and `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T072 [US4] Implement `needs_authorisation` handling: no Gmail calls, one notification per episode, cleared only by reconnect, in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T073 [US4] Implement reconnect (incremental consent, new grant, resume from the stored cursor, reconcile the gap) in `crates/vizier-core/src/service/gmail.rs`
- [ ] T074 [US4] Implement startup ordering (renew → reconcile → accept pushes) and the "run never returns while healthy" invariant in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T075 [US4] Implement watch ownership election inside the connect transaction (oldest connection watches, others passive) in `crates/vizier-core/src/service/gmail.rs`

**Checkpoint**: a 30-day soak has no un-renewed watch and no silent gap (SC-005).

---

## Phase 7: User Story 5 — Install it on a self-hosted deployment (P3)

**Goal**: an operator can go from nothing to a working private add-on using only the repository and the setup page.

### Tests

- [ ] T076 [P] [US5] Positive: `scripts/google-manifest.mjs` substitutes URLs and produces a manifest whose entry points are all absolute HTTPS and whose scopes equal the mode's set, from `scripts/google-manifest.test.mjs`
- [ ] T077 [P] [US5] Negative: `enabled: true` with a missing `client_secret` reports `off`, logs one error, refuses no route, and Vizier still starts, from `crates/vizier-http/tests/google.rs`
- [ ] T078 [P] [US5] Negative: `mode: ingest` without `pubsub.*` reports `panel` and exposes no push route, from `crates/vizier-http/tests/google.rs`

### Implementation

- [ ] T079 [US5] Write `deploy/google/addon-manifest.template.json` per `contracts/manifest-and-config.md` §2
- [ ] T080 [US5] Write `scripts/google-manifest.mjs` (substitution, scope-set validation, `--check` mode) and its test `scripts/google-manifest.test.mjs`
- [ ] T081 [US5] Write `deploy/google/README.md` (the seven setup steps with the values to paste where)
- [ ] T082 [US5] Write `docs/src/configuration/google-addon.md` — modes, scopes, what a restricted scope costs, drafts-only promise, limits, troubleshooting — and add the entry to `docs/src/SUMMARY.md`
- [ ] T083 [US5] Implement the setup/help panel data (the substituted list of resources) returned with the integration kind's listing in `crates/vizier-core/src/integrations/kinds/google_gmail.rs`

**Checkpoint**: quickstart section A can be followed by someone who has never seen the project (SC-008).

---

## Phase 8: User Story 6 — See and manage it in Vizier (P3)

**Goal**: a connection card that tells the truth, in the WebUI and over the API.

### Tests

- [ ] T084 [P] [US6] Positive: the card shows mailbox, agent, policy, watch state/expiry, cursor age, today's count and no secret, from `webui/app/lib/google.test.ts`
- [ ] T085 [P] [US6] Negative: another person's connection answers exactly like an unknown one (404, same body), from `crates/vizier-http/tests/google.rs`
- [ ] T086 [P] [US6] Positive: after recovery the stale error clears and the card reads "watching" with no restart, from `crates/vizier-http/tests/google.rs`

### Implementation

- [ ] T087 [US6] Build `webui/app/lib/google.ts` (status → label/tone, expiry and age formatting, policy labels) as pure functions with tests
- [ ] T088 [US6] Build `webui/app/stores/google.ts` (fetch, optimistic policy change, error state)
- [ ] T089 [US6] Build `webui/app/screens/settings/GoogleConnectionCard.tsx` from the mockups (design `Card`, `StatusDot`, `DefinitionList`, `Button`, `Select`, `ConfirmDialog`; states per `mockups/README.md` §6)
- [ ] T090 [US6] Mount the card on the integrations settings page and add `webui/app/routes/settings-google.tsx` if the connection needs its own route
- [ ] T091 [P] [US6] Run `just web-check` (typecheck, token lint, vitest) and fix what it reports

**Checkpoint**: an operator can diagnose a broken mailbox from the card alone.

---

## Phase 9: Polish & cross-cutting

- [ ] T092 [P] Add `vizier.gmail.*` span attributes (connection id, mailbox hash, outcome, counts) and confirm no content is recorded, in `crates/vizier-core/src/gmail/mailbox.rs`
- [ ] T093 [P] Add the retention purge (deliveries 7 days) to the scheduler's daily tick in `crates/vizier-core/src/scheduler/mod.rs`
- [ ] T094 [P] Add `entries` to #82's checklist for the new migration and any compat shim created, in the issue text and `CLAUDE.md`'s migration list if the plan added one
- [ ] T095 Run `cargo clippy --workspace --all-targets` and fix every warning in the new code
- [ ] T096 Run the flag-alone matrix: `cargo test -p vizier-core --no-default-features --features addon-gmail`, then `cargo test --workspace`
- [ ] T097 Walk `quickstart.md` B end to end and correct any step that does not reproduce
- [ ] T098 Walk `quickstart.md` A on a real Cloud project and record the actual time taken in the spec's Assumptions if it differs from 45 minutes
- [ ] T099 Confirm SC-001…SC-010 against the recorded runs and note any that could not be measured

---

## Dependencies

```
Setup (T001–T009) → Foundational (T010–T023) → US1 (T024–T038) ─┐
                                            ├→ US2 (T039–T055) ─┼→ US3 (T056–T064) → US4 (T065–T075)
                                            └→ US6 (T084–T091)  │
                                                  US5 (T076–T083)┘ (independent of US3/US4)
```

- US1 and US2 are independent: the panel needs no watch, and ingestion needs no card.
- US3 depends on US2 (a turn needs an event) and on US1's `turn.rs` draft path.
- US4 depends on US2 (a watch to renew) and on the reconnect service.
- US5 and US6 depend on the routes existing (US2's T054/T055) but not on US3/US4.

## Parallel examples

- **Setup**: T003 (config), T004 (SQLite), T005 (PostgreSQL), T006 (trait) are four files → run together.
- **Foundational**: T012 (jwt), T013 (push), T014 (history), T019 (mime) are independent modules → four agents.
- **US2 tests**: T039–T046 are all test files/functions → write them together, then implement T047–T055.
- **US6**: T087 and T088 are separate files; T089 follows both.

## User-visible test plan (the matrix the spec asked for)

| Case | Kind | Task |
|---|---|---|
| Summarise the open message, Refresh shows the answer without a second turn | positive | T024, T027 |
| Draft a reply creates one draft and sends nothing | positive | T029, T034 |
| New mail reaches Vizier from a signed push | positive | T039 |
| Watch renewed before expiry, no notification | positive | T065 |
| Reconnect fills the gap | positive | T069, T073 |
| Forged / expired / wrong-audience JWT | anomaly | T026, T040 |
| Replayed `messageId` (×5) | anomaly | T041 |
| Two notifications, one Gmail message | anomaly | T042 |
| Stale `historyId` (404) | anomaly | T043, T052 |
| `historyId` older than stored | anomaly | T043 |
| Watch expired while Vizier was down | anomaly | T069, T074 |
| Revoked grant (`invalid_grant`) | anomaly | T066, T072 |
| 25 MB message with a ZIP attachment | anomaly | T045 |
| Unicode, RTL, encoded-word subject | anomaly | T028 |
| Gmail 429 / rate limit | anomaly | T046 |
| Disconnect mid-turn | anomaly | T068 |
| Google user with no Vizier account | negative | T025 |
| Person's own sent message | negative | T057 |
| Foreign draft in the thread | anomaly | T058 |
| Second connection to one mailbox | anomaly | T070 |
| Push for an unknown mailbox | anomaly | T044 |
| Crash between delivery and sync | anomaly | T067 |

## Implementation strategy

**MVP = Setup + Foundational + US1**: a panel that works with no Pub/Sub, proving the card contract, the
identity mapping, the turn bridge and the draft writer. Ship it behind `mode: panel`.

**Then US2**: ingestion, which turns the panel into a mailbox that knows things. **Then US3** (automatic
drafts) and **US4** (health), which are what make it trustworthy unattended. **US5/US6** can be built in
parallel with US3 by a second developer once US2's routes exist.
