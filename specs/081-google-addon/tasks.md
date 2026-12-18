---
description: "Task list for the Google Workspace addon and its Gmail trigger"
---

# Tasks: Google Workspace Addon with a Gmail Inbox Trigger

**Input**: Design documents from `specs/081-google-addon/`
**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/)

**Tests**: every story carries its own tests; the end-to-end file is shared and runs one test at a
time (`--test-threads=1`).

**Organization**: by user story, in the order the spec ranks them. Phase 2 is the only phase that
blocks everything; after it, US1 → US2 → US3 is the MVP chain, and US4–US6 are additive.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no unfinished dependency)
- **[Story]**: US1…US6, only in a story phase
- Every task names the file it lands in; "test in the same file" means the module's `tests` block.

---

## Phase 1: Setup

- [x] T001 Add the empty feature `addon-google-workspace = []` to `crates/vizier-core/Cargo.toml`, add it to `full` there, and add it to `.github/workflows/ci.yml` in the `changes` path filters, the `FLAG_*` env list and the single-flag build loop, each next to `addon-metavizier`. A new flag without all four entries fails the `changes` job.
- [x] T002 Add `jsonwebtoken.workspace = true` to `crates/vizier-core/Cargo.toml` (already a workspace dependency, used by `vizier-http`, `aws_lc_rs` backend) and write `crates/vizier-core/src/storage/sql/postgres/migrations/0024_google_workspace.sql` plus the SQLite half in `crates/vizier-core/src/storage/sqlite/mod.rs`: `ALTER TABLE integration ADD COLUMN attention TEXT`, `CREATE TABLE oauth_pending`, and `trigger_source_state` with a copy from `trigger_monitor`. Register the migration in both backends' `migrations()` lists.
- [x] T003 Create the feature-gated module skeleton: `crates/vizier-core/src/addons/mod.rs` and `addons/google_workspace/mod.rs` behind `#[cfg(feature = "addon-google-workspace")]`, `crates/vizier-core/src/agents/tools/google_workspace/mod.rs` likewise, and the `Arc::new(kinds::google_workspace::GoogleWorkspaceKind)` registration in `integrations/kinds/mod.rs` beside `OfficeKind`. An empty kind with `id = "google_workspace"`, `family = Addon` and no tools must compile and list.
- [x] T004 Add the integration test target `crates/vizier-core/tests/google_workspace_e2e.rs` with the dummyplug helper copied from `tests/triggers_e2e.rs` (`Dummyplug`, `listening_port`, `ready`) and a `#[tokio::test]` that only asserts the harness starts. It is the file every later e2e task extends, so it must exist before them.

---

## Phase 2: Foundational (blocks every story)

**Purpose**: the durable attention mark, the token cache, the fence helper and the schema all stories
read.

- [x] T005 Add `IntegrationStatus::NeedsAttention { reason: String }` to `crates/vizier-core/src/schema/integration.rs`, exhaustive-match it in `webui/app/screens/integrations/*` only in Phase 9 (the WebUI's `status` renderer must tolerate an unknown state until then — check it does), and add `attention: Option<String>` to the API item in `crates/vizier-core/src/service/integrations.rs`. Test: an integration with attention set reports both fields and the reason is one of the four fixed codes.
- [x] T006 Implement `crates/vizier-core/src/integrations/attention.rs`: `set(deps, integration_id, reason)` writes the column through `crates/vizier-core/src/storage/sqlite/integration.rs::set_integration_attention` and records one notification when the reason differs from the stored one; `clear(deps, integration_id)` writes NULL. Tests: same reason twice → one notification; a different reason → a second; clearing → none; the write survives a reload.
- [x] T007 Add `TokenCache` to `crates/vizier-core/src/dependencies.rs` (`Arc<Mutex<HashMap<String, CachedToken>>>`, `get`, `put`, `drop`), with a `Debug` that prints `«redacted»` and no serialisation. Test: put/get/has, expiry arithmetic, and that the `Debug` string contains neither the token nor its prefix.
- [x] T008 Create `crates/vizier-core/src/agents/tools/untrusted.rs`: `fence(text) -> String` and `const FENCE_SENTENCE`, using a fresh 12-hex suffix and replacing an embedded fence with `~~~~`. Tests: two fences differ; text containing a `~~~~untrusted-` line cannot close the block; the sentence is exactly the one the trigger framing uses. Reuse it in `crates/vizier-core/src/triggers/mod.rs` so there is one fence implementation.

**Checkpoint**: `cargo test -p vizier-core integration attention untrusted` passes and the binary builds with and without the flag.

---

## Phase 3: User Story 1 — I connect my Google account (P1) 🎯 MVP start

**Goal**: the generic OAuth client, the callback, the addon's fields, health, and the scope set.

**Independent test**: with the stub from quickstart §3, connect from a browser session and from
loopback, restart, and compare the scope list per switch.

- [x] T009 [US1] Add `OAuthSpec`, `scopes()` and `connected()` to `crates/vizier-core/src/integrations/kind.rs` with the defaults of contract §1, and `oauth: bool` to `KindListing` (serialised only when true). Test: a test-only kind with no spec serialises no `oauth`; one with a spec does.
- [x] T010 [US1] Write `crates/vizier-core/src/integrations/oauth.rs`: state generation and hashing, PKCE verifier/challenge (`ring::digest::SHA256`, base64url no padding), `authorize_url(spec, settings, redirect, state, challenge)`, `exchange(...)`, `refresh(...)`, and `OAuthError { InvalidGrant, Rejected(String), Transient, Unusable }`. Depends on T009.
- [x] T011 [P] [US1] Add `OAuthStorage` in `crates/vizier-core/src/storage/oauth.rs` and `storage/sqlite/oauth.rs`: `insert`, `take` (one `UPDATE … WHERE used_at IS NULL AND expires_at > ?` returning the row), `purge_before`. Tests on both backends: a second take finds nothing; an expired row is not taken; a purge removes only old rows. Depends on T002.
- [x] T012 [US1] Add the pending-row sealing: the `code_verifier` column is sealed with the engine cipher used for settings (`crates/vizier-core/src/encryption/`), through a small `seal`/`open` pair in `encryption/fields.rs` so nothing hand-rolls crypto. Test: the stored value does not contain the verifier; opening returns it. Depends on T011.
- [x] T013 [US1] Implement the flow service in `crates/vizier-core/src/service/oauth.rs`: `start` (permission check via `access::edit`, `base_url` rules, scope set, pending row, URL) and `complete` (take, load, exchange, `merge_oauth_grant`, clear attention, notification, page result). No provider name in the file; everything comes from `OAuthSpec`.
- [x] T014 [US1] Add `merge_oauth_grant(settings, grant)` to the kind (not the engine) in `integrations/kinds/google_workspace.rs`: writes `refresh_token`, `account`, `granted_scopes`; returns the settings. Test: a grant without a refresh token is `Unusable`; a grant with one is stored and `connected()` becomes true. Depends on T010.
- [x] T015 [US1] Build the addon kind's fields in `integrations/kinds/google_workspace.rs`: `client_id`, `client_secret` (Secret, required), `account` (generated), `gmail` (bool, default true), `calendar`, `drive`, `pubsub_pull` (advanced), `allow_send` (advanced, default false, label says it does nothing yet), `granted_scopes` (generated list). `validate`: non-empty client fields, at least one switch on. `scopes(settings)` per research R9. Tests: the exact scope list for all 16 switch combinations; `validate` refusals.
- [x] T016 [US1] Implement `contribute()` in the kind: for now an empty tool set with `addon: Some("google_workspace")` and a listing description; the tools come in US2. Test: an enabled, connected addon contributes one addon category and no tools.
- [x] T017 [US1] Add `POST /api/v1/agents/{agent_id}/integrations/{integration_id}/oauth/start` in `crates/vizier-http/src/api/v1/integrations_oauth.rs` and mount it under the authenticated router in `api/v1/mod.rs`; add `GET /api/v1/integrations/oauth/callback` to the public router beside `hooks`. Status codes and bodies exactly as `contracts/http-api.md` §1–§2. Depends on T013.
- [x] T018 [US1] Render the callback's two HTML pages in `crates/vizier-core/src/ui_pages/` (`oauth_done`, `oauth_retry`) with no dynamic error text, and a `Cache-Control: no-store` header. Test: neither page contains the query string.
- [x] T019 [P] [US1] Add the OAuth request/response types to `crates/vizier-http` under `utoipa`, regenerate `openapi.json`, and run the WebUI's type step so `webui/app/api/schema.d.ts` gains `oauth`, `attention` and `needs_attention`. The diff must contain only those additions.
- [x] T020 [US1] Tests for the flow, in `crates/vizier-http/tests/integrations_oauth.rs`: unknown/used/expired state → the same 400 page; a second `start` invalidates the first; `error=access_denied` consumes the row and sets no attention; a caller without edit permission → 403; `loopback` from a public `base_url` → 400. Depends on T017.
- [x] T021 [US1] Tests for scopes and consent in `crates/vizier-core/src/integrations/kinds/google_workspace.rs`: only Gmail on → the two Gmail scopes; Calendar switched on later → `consent_required` attention, no calendar tools, Gmail tools still offered; a reconnect with the wider set clears it and adds only the calendar scope. Depends on T015.
- [x] T022 [US1] Restart test in `tests/google_workspace_e2e.rs`: connect against the stub, drop the runtime, start a second one on the same directory, and assert the addon is `running` with the same `account` and a tool call after US2 lands. Until then assert the status and that the stored secret is not plaintext in the database file.

**Checkpoint**: a person can connect the addon from the UI/API against the stub, and the stored data shows no plaintext refresh token.

---

## Phase 4: User Story 2 — the agent reads and drafts my mail (P1)

**Goal**: `GoogleClient`, body conversion, the five Gmail tools, fencing, caps.

**Independent test**: quickstart §4 step 4 against the stub, plus the tool tests.

- [x] T023 [US2] Write `crates/vizier-core/src/addons/google_workspace/client.rs`: `GoogleClient::new(deps, integration)`; `access_token()` via `TokenCache` and `OAuthClient::refresh`; `get_json`/`post_json` through `deps.http`; a 401 triggers one refresh and one retry; error mapping to `GoogleError { NotFound, NoPermission, RateLimited, NeedsAttention, Transient, Unsupported }`. Test with a local axum stub: 401 → refresh → success; `invalid_grant` → `NeedsAttention` and attention set; 403 quota → `RateLimited` and **no** attention.
- [x] T024 [US2] Write `crates/vizier-core/src/addons/google_workspace/convert.rs`: header extraction (`From`, `To`, `Cc`, `Subject`, `Date`), `internalDate` → RFC 3339, a depth-first body walk preferring `text/plain`, and an HTML→markdown conversion (headings, lists, links, emphasis, `<br>`, entity decode; drop `script`/`style`; images to alt text). Tests: multipart/alternative yields one body; nested multipart yields the text part; a 2 MB HTML body is capped and marked; a message with no body yields an empty body, not an error.
- [x] T025 [US2] Write `crates/vizier-core/src/addons/google_workspace/gmail.rs`: `search`, `message`, `thread`, `create_draft`, `reply_draft`, `download_attachment`, each returning typed structs and applying the caps of `contracts/tools.md`. Test against the stub: pagination bounded, `format=full` requested once, a draft posts the right thread id.
- [x] T026 [P] [US2] Implement `google_workspace_gmail_search` and the two read tools in `crates/vizier-core/src/agents/tools/google_workspace/gmail.rs` as `VizierTool` impls: `name()` = `google_workspace_gmail_search` / `google_workspace_gmail_read_message` / `google_workspace_gmail_read_thread`, `category()` = `None`, descriptions ending in `FENCE_SENTENCE`, every sender-written string fenced. Depends on T023–T025.
- [x] T027 [P] [US2] Implement `google_workspace_gmail_create_draft` and `google_workspace_gmail_reply_draft` in the same file, on by default, with no send parameter and no send path. Test: the request body has no `send` field anywhere and a reply draft carries `threadId`.
- [x] T028 [US2] Assemble the tool set per service in `crates/vizier-core/src/agents/tools/google_workspace/mod.rs` (`for_service(integration, ctx) -> VizierToolSet`) and wire `contribute()` in the kind. Tests: Gmail on → exactly the five `google_workspace_gmail_*` tools, the category is `google_workspace`, and `crates/vizier-core/src/integrations/mod.rs`'s `every_addon_tool_is_namespaced_by_its_addon` passes unchanged (it requires the `<addon id>_` prefix, which is why the tool names carry it). Depends on T026, T027.
- [x] T029 [US2] Tests for the tools in `crates/vizier-core/src/agents/tools/google_workspace/gmail.rs`: each result contains the fence and the sentence; an attachment over 10 MiB is listed with `too_large` and not saved; search caps at 25; a 404 becomes `not_found`; a rate limit becomes `rate_limited` with `retry_after_secs`.
- [x] T030 [US2] Add the no-answer case to the tool tests: with `gmail = false` the kind contributes zero tools and `scopes()` names no Gmail scope; with the addon needing attention, zero tools even when the switch is on. This is the SC-003/FR-011 proof and depends on T028.
- [x] T031 [US2] Extend `tests/google_workspace_e2e.rs` with an agent turn that calls `google_workspace_gmail_search` then `google_workspace_gmail_read_message` through dummyplug, asserting the tool result in the transcript is fenced and contains no attachment bytes.

**Checkpoint**: MVP minus the trigger — an agent reads and drafts mail, and nothing else.

---

## Phase 5: User Story 3 — a new email starts a run (P1) 🎯 MVP

**Goal**: the source hook, the monitor on it, the shared state table, and the polling Gmail trigger.

**Independent test**: quickstart §4 steps 5–7.

- [x] T032 [US3] Add `TriggerSource` (`#[async_trait]`, `id`, `run`) in `crates/vizier-core/src/triggers/source.rs` and `source() -> Option<Arc<dyn TriggerSource>>` to `TriggerKind` in `triggers/kind.rs` with a `None` default. Test: a kind without a source is unchanged (`TriggerKinds::builtin()` lists two).
- [x] T033 [US3] Replace the hard-coded spawn in `crates/vizier-core/src/scheduler/mod.rs` with a loop over `deps.triggers.kinds.all()` that spawns each `source()` once, inside the existing supervised task boundary. Test: a test-only kind with a source is spawned once and runs while the gate is open, not while it is shut, and not at all when the scheduler is started for a non-control role.
- [x] T034 [US3] Move `MonitorKind` onto the hook: `MonitorSource` in `crates/vizier-core/src/triggers/monitor.rs` implementing `TriggerSource`, the loop filtered by `self.id()` instead of `"monitor"`, `MonitorKind::source()` returning it. The existing monitor tests must pass with only mechanical renames.
- [x] T035 [US3] Move the record: `SourceRecord { state, next_run_at, last_run_at, failures, failed_at, last_error }` in `crates/vizier-core/src/schema/trigger.rs`, `source_state`/`save_source_state` in `storage/trigger.rs` and `storage/sqlite/trigger.rs` (both backends), and every `monitor_record` caller updated (`triggers/monitor.rs`, `service/triggers.rs`). Tests: an old `trigger_monitor` row is readable after the migration; the API's `monitor` object still carries last/next check for a monitor. Depends on T002.
- [x] T036 [US3] Remove the kind-id branches in `crates/vizier-core/src/service/triggers.rs`: `respond_full` and `summary` ask for source state instead of `trigger.kind == "monitor"`; a stopped source still counts as `needs_person`. Test: a non-monitor kind with state gets the same treatment; grep-style test asserts no `"monitor"` literal remains there.
- [x] T037 [US3] Create the trigger kind in `crates/vizier-core/src/addons/google_workspace/trigger/mod.rs`: id `google_workspace_gmail`, listing with the fields of data-model §5 (labels, query, `include_body`, `mark_read` refused, `delivery`, topic, subscription, audience, service account, interval), `validate` per §5, `when_full() = RefuseNew`, `is_public() = true`, `source()` returning the Gmail source. `trigger_kinds()` on the addon returns it. Tests: `mark_read` refused with its sentence; `delivery = pull` without `pubsub_pull` refused; a valid poll config accepted.
- [x] T038 [US3] Write `crates/vizier-core/src/addons/google_workspace/trigger/source.rs`: the 15 s loop, per-trigger `next_run_at`, the in-flight set, backoff, and the poll pass — `history.list` from `state.history_id`, `messageAdded` only, the label/query filter, up to 10 messages, `messages.get` per message, admissions with `delivery_id = "gmail:<id>"`, then the cursor write. Depends on T035, T037.
- [x] T039 [US3] Add the initial cursor: a trigger with no `history_id` reads the profile's current `historyId` and stores it without firing (the backlog is not replayed). Test: first pass fires nothing; a message after it fires once.
- [x] T040 [US3] Add the resync path: a 404 from `history.list` replaces the cursor with the profile's, sets `state.resync = "history_expired"`, and the next payload carries it and clears it. Test with the stub's `stale` cursor: no run for the gap, one run for the next message, payload carries the marker exactly once.
- [x] T041 [US3] Build the payload in `addons/google_workspace/gmail.rs`: the shape of data-model §8, body only with `include_body` (8 KiB cap, `body_truncated`), attachments as name+size, the four headers, `internalDate` as the date. Test: the JSON has no `raw`, no `payload`, no attachment bytes; a payload over the hook limit drops the body and marks it.
- [x] T042 [US3] Ignore-on-filter: an excluded message advances the cursor and is admitted as ignored with its delivery id (so it is never reconsidered), and starts no run. Test: the event is recorded as ignored, `runs` is empty.
- [x] T043 [US3] Deactivation and removal: an inactive trigger makes no pass and the cursor stays; `triggers::addon_removed` stops the source's work for that trigger. Test: off → mail arrives → cursor unchanged; on → one pass fires for the mail that arrived meanwhile, bounded by the cap.
- [x] T044 [US3] End-to-end in `tests/google_workspace_e2e.rs`: a message appears → exactly one run with a fenced payload (assert the fence and the header fields); a second message → a second run; a restart between passes → no message handled twice. This is the first half of the issue's check.
- [x] T045 [US3] Bounds and health tests: 12 new messages → one pass fires 10 and stops, the cursor sits on the tenth, the next pass fires the rest; the trigger's `monitor` object shows last/next pass and the failure count after a forced 500.

**Checkpoint**: MVP — connect, read/draft, and "a new email starts a run" with polling only.

---

## Phase 6: User Story 4 — push and pull (P2)

**Goal**: `users.watch`, Pub/Sub push verification, pull, renewal, cross-mode dedup.

**Independent test**: quickstart §4 step 8.

- [x] T046 [US4] Write `crates/vizier-core/src/addons/google_workspace/trigger/jwks.rs`: a cached key set (6 h, refresh on unknown `kid` with a 30 s floor), fetch through `deps.http`, `verify(token) -> Result<Claims, Code>`, using `jsonwebtoken` with `Validation` for RS256 and the claim checks of `contracts/pubsub-push.md` §2. Tests: valid token; wrong key; wrong `kid`; both issuer spellings; audience mismatch; `email_verified` false; expired; 59-minute and 61-minute `iat`.
- [x] T047 [US4] Write `crates/vizier-core/src/addons/google_workspace/trigger/push.rs`: decode the wrapped body (standard and URL-safe base64), check `emailAddress` against the connected account, return `Intake::Ignore { reason: "pubsub notification", delivery_id: Some(message_id) }` and `wake.notify_one()`. `authenticates_without_body` runs the header-only checks. Tests: a malformed body; a body with the wrong mailbox; a valid one; the wake is signalled once.
- [x] T048 [US4] Implement `receive` in the trigger kind: verification first, size cap after (inherits the route's), `Intake::Reject` on every failure. Test in `crates/vizier-http/tests/triggers.rs`: wrong audience, wrong issuer, wrong signature and wrong service account each answer the identical `404` body and headers an unknown hook gets, and `trigger_delivery` gains no row.
- [x] T049 [US4] Implement `users.watch` and `users.stop` in `addons/google_workspace/gmail.rs` (`watch(topic, labels)`, `stop()`), storing `watch_expires_at` (epoch ms string → stored ms) and `watch_topic`. Test: renewal is called when under 24 h remain and not otherwise; a stop is called on deactivate.
- [x] T050 [US4] Add the watch pass to the source: on activation or on start with push mode, register the watch; a daily tick renews at most once; a failed renewal sets a trigger-level error with backoff and never `needs_attention` on the integration. Test: two passes in a day → one watch call.
- [x] T051 [US4] Add the pull pass to `trigger/source.rs`: `subscriptions.pull` (max 10), decode, history read, `acknowledge` only after the admissions returned; a failed read acks nothing. Test: the stub records no ack on a forced history 500, and one ack per message otherwise.
- [x] T052 [US4] Delivery resolution: `auto` per data-model §6, `push`/`pull` validated at save, the resolved mode logged (trigger slug + mode only). Test: four configurations → four modes; a mode change does not change the payload shape.
- [x] T053 [US4] Cross-mode dedup in `tests/google_workspace_e2e.rs`: a signed push arrives and its run appears within one second of the `202` (the push only verifies, records and wakes); the same notification is replayed → `202 duplicate`, no second run; then a poll pass discovers the same message → duplicate delivery id, no run. This is the issue's "duplicate push → no double" check, the push-races-poll case, and SC-002's push latency.
- [x] T054 [US4] Expired-token and freshness tests at the HTTP layer: a token signed with an expired `exp` and one 61 minutes old → `404`; a token 59 minutes old → `202`. Plus: with no JWKS cached at boot, a valid push → `404`, and the next one after the refresh → `202`.

**Checkpoint**: push works on a public address, pull works without one, and a message fires once across all three modes.

---

## Phase 7: User Story 5 — the connection heals itself (P2)

**Goal**: revocation, transient-vs-fatal, one notification per reason, reconnect, and the run safety
that goes with an unattended trigger.

- [x] T055 [US5] Wire `GoogleError::NeedsAttention` in `addons/google_workspace/client.rs` to `attention::set` with the mapped reason, drop the cached token, and record one notification. Test: a revoked grant during a tool call and during a trigger pass both mark and notify once.
- [x] T056 [US5] Make the trigger stop on attention: a pass whose token is refused sets attention, records the trigger error, and schedules no next pass until the integration is connected again. Test: after reconnect the trigger resumes from the same cursor.
- [x] T057 [US5] Classify the failures: `invalid_grant` and a 401 after refresh → attention; 403 quota, 429, 5xx, timeouts → transient with backoff. Test table over each status and each error body the stub can produce.
- [x] T058 [US5] Extend the tool-scope test: an unattended run from the trigger can call the Gmail read tools and **cannot** reach any send/modify/create event tool, for every payload variant (body, snippet, attachments, several messages). This is SC-008; it needs no new tool, only the assertion that none exists and the scope holds.
- [x] T059 [US5] Add `account_mismatch` and `client_rejected` detection: a token whose profile address differs from the stored one, and an exchange refused for a bad client, each map to their reason without echoing Google's text. Test: the message is the fixed sentence, not the provider string.
- [x] T060 [US5] Output scan: the three notifications (needs attention, connected, trigger needs a person) contain the agent, the integration name and the fixed sentence, never a token, a URL with a query or a message subject — and one scan test collects the stdout log, the notification rows and the API responses of a failing tool call, a refused push and a failed pass, asserting none contains the access token, the refresh token, the code, the verifier, the client secret or the message body.

**Checkpoint**: a person can tell "Google wants me" from "the network blipped" and fixes it with one press.

---

## Phase 8: User Story 6 — Calendar, Drive, Docs and Sheets (P2)

**Goal**: read-only context, with consent only for what is switched on.

**Independent test**: quickstart §4 step 9.

- [x] T061 [P] [US6] Write `crates/vizier-core/src/addons/google_workspace/calendar.rs`: `list_events` (range ≤ 31 days, `singleEvents=true`, ≤50) and `free_busy` (≤5 calendars, ≤31 days). Test against the stub: an all-day event's dates; an attendee list; free/busy returns no event details.
- [x] T062 [P] [US6] Write `crates/vizier-core/src/addons/google_workspace/drive.rs`: `search` (name/full-text, ≤25), `read` (Doc→markdown export, Sheet→CSV for a range capped 200×26, Slides→text, other→session file ≤20 MiB), `no_permission` on a 403. Test: each MIME path; a truncated read says so.
- [x] T063 [US6] Implement the four tools in `crates/vizier-core/src/agents/tools/google_workspace/{calendar,drive}.rs`, fenced and capped per `contracts/tools.md`. Test: names, category `None`, the fence, the caps.
- [x] T064 [US6] Scope escalation end to end: Gmail-only connect → switch Calendar on → `consent_required`, no calendar tool, Gmail tools intact → reconnect asks for `calendar.readonly` and nothing else new → calendar tools appear and their call works. This is the required escalation check.
- [x] T065 [US6] Service-off check for the two new groups: with `drive = false`, zero Drive tools and none of the three read scopes in the authorize URL; with `calendar = false`, likewise. Assert on the URL the engine builds, not on a stub.
- [x] T066 [US6] Fencing test for Drive: a Doc whose text contains an `~~~~untrusted-` line still arrives inside one fence, and the tool description carries the sentence.

**Checkpoint**: all three services read, and each switch controls both its tools and its scopes.

---

## Phase 9: Polish

- [x] T067 [P] WebUI mockup first (constitution gate): the addon card (client id, secret, three service switches, the pull switch, Connect, account, attention banner), the `needs_attention` integration status, and the trigger form. Review it before any `design/` or `webui/` edit. — `specs/081-google-addon/mockups/google-workspace-addon.html`, committed before the `design/` and `webui/` edits; human review remains advisable.
- [x] T068 WebUI: `webui/app/screens/integrations/AddonForm.tsx` and the kind card show the Connect action when `oauth` is true, open the returned `authorize_url`, and poll the integration's status until it is `running` or `needs_attention`; the status renderer handles `needs_attention`; the trigger form renders the new fields. Tests in `webui/app/**/*.test.ts(x)`.
- [x] T069 `just web-check` and `cargo clippy` in both workspaces at zero warnings (the CI bar), then `cargo fmt`.
  - 2026-12-18: ran after `npm ci` in `design/` then `webui/`. Fixed `design/src/components/IntegrationCard/IntegrationCard.tsx` so its `state` prop accepts `needs_attention`; `just web-check` then passed: both typechecks, WebUI 177 files / 2005 tests passed (1 skipped), 14 script tests passed. Token lints remain report-only with their existing findings (20 design, 30 webui). `cargo clippy -j1 -p vizier-core -p vizier-http --features addon-google-workspace --tests` went from 69 warning emissions (61 unique; 8 duplicated between lib and lib test) to zero; fixes were confined to 081 code plus the shared test `env_lock` helper (`tokio::sync::Mutex`, four synchronous call sites updated). `cargo fmt --all -- --check` still reports the repository's 5467 pre-existing diffs across untouched files, so per CLAUDE.md the workspace was not reformatted; the changed hunks are formatted. `design/npm test` (not part of `just web-check` or CI) has 30 pre-existing Storybook/axe failures unrelated to 081. `app/` was not run: no app files changed.
- [x] T070 [P] Write `docs/src/configuration/google-workspace-addon.md`: create the Cloud project, enable the four APIs, configure the consent screen, create the OAuth client (Desktop app for the desktop, Web application with the exact redirect for a server), paste the id/secret, connect, the service switches and what each asks for; the optional Pub/Sub section (topic, `gmail-api-push@system.gserviceaccount.com` publish grant, push subscription with the hook URL as audience and a service account, or a pull subscription plus the pull switch); the limits (watch 7 days, renewal daily, history may expire in hours, quotas). Link it from `docs/src/SUMMARY.md` and `docs/src/configuration/index.md`.
- [x] T071 [P] Update `docs/architecture/integrations.md` (OAuth on a kind, attention, the new addon), `docs/architecture/triggers.md` (the source hook replaces the "no generic source yet" note, the push verification, the shared state table) and `docs/architecture/tools.md` (the fence helper).
- [x] T072 Run quickstart §2 in full, both feature states, and record what could not be checked (real Google, PostgreSQL if unreachable) in `tasks.md` under this task, as the other specs do.
  - 2026-12-18: **run in both feature states.** Builds: `cargo build -p vizier-core --features addon-google-workspace`, `cargo build -p vizier-core --no-default-features`, and `cargo build -p vizier` all passed. With `--features addon-google-workspace`: core lib `oauth` 13 passed, `google_workspace` 69 passed, `trigger_source` 1 passed, `monitor` 10 passed; http `--test integrations_oauth` 3 passed; `--test google_workspace_e2e -- --test-threads=1` 7 passed. Without the feature: core lib `oauth` 12 passed, `trigger_source` 1 passed, `monitor` 10 passed, addon filters select 0; http `--test integrations_oauth` 3 passed (the generic OAuth tests). Quickstart corrections found while running: `-p vizier --features addon-google-workspace` is rejected (the binary gets the addon through `full`), the old filters `google_workspace_tools` and `gmail_push` match no tests, and `trigger_source monitor` is two filters without `--`; `quickstart.md` now carries the commands that were run. Not checked here: real Google consent/`users.watch`/Pub/Sub, PostgreSQL storage matrix, and the manual browser/desktop walkthrough of §4 (stub flows are covered by the 7 e2e tests).
- [x] T073 Update `CHANGELOG.md` only if the release process asks; otherwise leave it to the release. — left to the release (`git-cliff` generates it from history).

---

## Dependencies

```text
Setup ─> Foundational ─┬─> US1 ─> US2 ─> US3 (poll) ─> US4 (push/pull)
                       │                     └────────> US5 (health)
                       └─> US6 (needs US1 for scopes, US2's client for calls)
                                                    all ─> Polish
```

- US3 needs US2's `GoogleClient` and `gmail.rs`; the source is not testable without them.
- US4 needs US3's source loop and US1's attention.
- US6 shares `GoogleClient` with US2; its four tools need US1's scope diff.
- The e2e file (T004, T022, T031, T044, T053, T056) is one file: those tasks run one at a time.

## Parallel examples

- Foundational: T005–T008 touch four different files.
- US1: T011 and T019 are independent of the flow service.
- US6: T061 and T062 are two files and two APIs.
- Polish: T070 and T071 are separate documents.

## Implementation strategy

1. **MVP**: Phases 1–5. Connect, read/draft, and a polled trigger — the issue's first two phases,
   working with no Pub/Sub project at all.
2. **First mergeable version**: add Phase 6 (push/pull) and Phase 7 (health), which is the rest of
   the issue's second phase.
3. **Then** Phase 8 (Calendar and Drive read) and Phase 9 (UI and docs). The issue's fourth phase —
   sends, modifies, writes and the other Google triggers — is a separate spec.
