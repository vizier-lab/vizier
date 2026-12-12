# Implementation Plan: Google Workspace Addon with a Gmail Inbox Trigger

**Branch**: `081-google-addon` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md)

## Summary

Three framework pieces, then one addon and one trigger kind on top of them.

1. **OAuth for integrations**: `IntegrationKind::oauth()` returns a static descriptor (authorize and
   token URLs, scopes as a function of settings, which settings hold the client id, secret, refresh
   token and account). One `OAuthClient` runs PKCE + state, exchanges and refreshes codes, and keeps
   access tokens in memory. A single callback route serves both a served deployment (public
   `base_url`) and the desktop (loopback `127.0.0.1`, same path) — the desktop is a loopback server,
   so no second listener is needed. The refresh token lands in a `Secret` field, so spec 031
   encrypts it per path with no new machinery. A refused grant writes a durable `needs_attention`
   reason on the integration.
2. **A trigger source a kind can declare**: `TriggerKind::source()` returns an
   `Arc<dyn TriggerSource>`; the scheduler spawns one per declared kind under the `control` gate,
   replacing the hard-coded `monitor::run_source` spawn. The monitor moves onto the same trait, and
   the `trigger_monitor` table (behind `monitor_record`) becomes the kind-agnostic `trigger_source_state`, so there is one state table,
   one spawn point and no kind-id matching outside a kind.
3. **Verifying a Google push**: Pub/Sub push carries an OIDC JWT in `Authorization`. The Gmail kind
   verifies it (JWKS signature, both accepted issuers, audience = the trigger's hook URL, verified
   service-account address, live expiry) inside `receive`, and answers every failure with the same
   `404` an unknown hook gets. The notification itself fires nothing: it is recorded as ignored and
   wakes the source, which reads the history and reports the messages through the one accept path.

On top: `google_workspace` (addon, three service switches, Gmail read + draft tools, Calendar and
Drive read) and `google_workspace_gmail` (poll first, then pull and push; watch renewed daily;
dedup per Gmail message id).

## Technical Context

**Language/Version**: Rust, edition 2024 (workspace toolchain); TypeScript/React 19 for the WebUI

**Primary Dependencies**: no new crate. `jsonwebtoken 11` (workspace dependency, already used by
`vizier-http`, `aws_lc_rs` backend) moves into `vizier-core` for RS256 verification and claim
checks; `ring` (already a dependency) hashes the PKCE verifier; `base64` (already a dependency)
decodes Pub/Sub payloads; `reqwest` through `deps.http`; `async-trait` for the source trait.

**Storage**: SQLite and PostgreSQL through the shared storage layer, migration
`0024_google_workspace.sql`: `oauth_pending`, `trigger_source_state` (from `trigger_monitor`), and an
`attention` column on `integration`.

**Testing**: `cargo test --workspace`, plus the CI `web` job for the WebUI. End to end: dummyplug
steps in [quickstart.md](quickstart.md), and the new `crates/vizier-core/tests/google_workspace_e2e.rs`
with a fake Gmail server, a fake Pub/Sub push sender and a fake token endpoint (axum bound on
`127.0.0.1:0`, the SearXNG-mock pattern).

**Target Platform**: Linux server (x86_64, arm64), Docker, macOS desktop app

**Performance Goals**: a push answered in under 1 s (it only verifies, records and wakes); a poll
pass within one interval plus 10 s; at most 100 Gmail calls per pass.

**Constraints**: no new listening port; no secret in a URL path; at most 10 messages, 8 KiB of body
per message and 100 calls per pass; poll floor 60 s; Gmail's 6,000 units/minute/user respected by
bounded pages and backoff; no token, code or body in logs or telemetry.

**Scale/Scope**: tens of agents and hundreds of triggers per installation; one Google account per
agent; a handful of Google API calls per pass.

## Constitution Check

| Gate | Result |
|---|---|
| Lean by default | Pass. No new crate. The source trait has two implementations from the first commit (the monitor and Gmail), which is when an abstraction is allowed; the OAuth descriptor has one today, and its justification is the issue's explicit reuse requirement (Microsoft 365, Slack, GitHub) plus the fact that a kind must already declare its scopes and credential fields. |
| Trait-based extensibility | Pass, and it removes violations: the source hook replaces the one hard-coded spawn, and the three remaining `kind == "monitor"` branches go with it. `receive` stays the only push entry. |
| Single binary, no required service | Pass. Polling is the default; Pub/Sub is optional and set up by the person. |
| Cross-platform | Pass. Loopback redirect only; no OS-specific call. |
| Dummyplug e2e | Planned: one new e2e test file plus quickstart steps. |
| Design before UI code | Phase 7 starts with a mockup of the addon card (connect button, service switches, attention state) before `design/` and `webui/`. |
| Feature flags | `addon-google-workspace = []` in `vizier-core`, added to `full`, the CI `changes` filters, the flag env list and the single-flag build loop. The trigger rides on `trigger_kinds()`, so it needs no flag of its own. |
| Compatibility code on #82 | None. New tables and columns are additive; the `monitor` field in the trigger response keeps its name. |
| Lint hygiene | Both workspaces at zero clippy warnings; comments say why, not what. |

## Project Structure

```text
specs/081-google-addon/
  spec.md  plan.md  research.md  data-model.md  quickstart.md
  contracts/  oauth.md  trigger-source.md  pubsub-push.md  tools.md  http-api.md

crates/vizier-core/src/
  integrations/
    kind.rs                 CHANGED  oauth() -> Option<OAuthSpec>; connected() default
    oauth.rs                NEW  OAuthSpec, OAuthClient, PKCE, state, exchange, refresh, errors
    attention.rs            NEW  the durable reason helpers (set/clear, notify once)
    kinds/google_workspace.rs  NEW  the addon kind: fields, scopes, contribute(), trigger_kinds()
    kinds/mod.rs            CHANGED  register the kind behind the feature flag
    mod.rs                  CHANGED  register kind; token cache handle
    service.rs              CHANGED  oauth start/complete; attention clearing on save
  schema/integration.rs     CHANGED  IntegrationStatus::NeedsAttention { reason }
  schema/oauth.rs           NEW  OAuthPending (row shape), OAuthError taxonomy
  schema/trigger.rs         CHANGED  SourceRecord replaces MonitorRecord; MonitorHealth stays
  storage/integration.rs    CHANGED  set_integration_attention
  storage/oauth.rs          NEW  OAuthStorage: insert, take (single use), purge
  storage/trigger.rs        CHANGED  source_state/save_source_state replace monitor_record/trigger_monitor
  storage/sqlite/integration.rs  CHANGED  attention column, read/write
  storage/sqlite/oauth.rs   NEW  the implementation + expiry purge
  storage/sqlite/trigger.rs CHANGED  trigger_source_state
  storage/sql/postgres/migrations/0024_google_workspace.sql  NEW
  triggers/
    kind.rs                 CHANGED  source() -> Option<Arc<dyn TriggerSource>> (default None)
    source.rs               NEW  TriggerSource trait, the spawn helper, shared tick/backoff
    monitor.rs              CHANGED  MonitorSource implements TriggerSource; record via source_state
    mod.rs                  CHANGED  no kind-id matching; wake plumbing
  addons/google_workspace/
    mod.rs                  NEW  module root, feature gated
    client.rs               NEW  GoogleClient: auth header, refresh on 401, quota/error mapping
    gmail.rs                NEW  search/read/thread/draft, markdown conversion, payload building
    calendar.rs             NEW  list events, free/busy
    drive.rs                NEW  search, export (Doc→md, Sheet→csv, Slides→text), file→session file
    convert.rs              NEW  HTML→markdown, RFC 2822 header parse, body walking, caps
    trigger/mod.rs          NEW  GmailKind (TriggerKind), settings, validate, listing
    trigger/source.rs       NEW  GmailSource: poll, pull, watch renewal, cursor, dedup
    trigger/push.rs         NEW  notification decode, OIDC verification, wake
    trigger/jwks.rs         NEW  cached Google keys, refresh on unknown kid
  agents/tools/google_workspace/
    mod.rs                  NEW  tool set assembly per enabled service
    gmail.rs                NEW  gmail_search, gmail_read_message, gmail_read_thread,
                                 gmail_create_draft, gmail_reply_draft
    calendar.rs             NEW  calendar_list_events, calendar_free_busy
    drive.rs                NEW  drive_search, drive_read
  agents/tools/untrusted.rs NEW  the fence helper for tool results (shared with triggers)
  ui_pages/oauth.rs        NEW  the two callback pages (done, retry), no dynamic text
  scheduler/mod.rs          CHANGED  spawn every declared source instead of the monitor only
  dependencies.rs           CHANGED  token cache, oauth storage, jwks handle
  service/triggers.rs       CHANGED  source health instead of monitor-only branches
  Cargo.toml                CHANGED  addon-google-workspace flag; jsonwebtoken dependency

crates/vizier-http/src/api/v1/
  integrations_oauth.rs     NEW  POST .../oauth/start, GET /integrations/oauth/callback
  integrations.rs           CHANGED  attention in the item; oauth in the kind listing
  mod.rs                    CHANGED  routes (callback outside auth)
crates/vizier-core/tests/google_workspace_e2e.rs  NEW

design/ , webui/            Phase 7 (mockup first)
docs/architecture/{integrations,triggers,tools}.md  Phase 8
docs/src/configuration/google-workspace-addon.md   Phase 8
```

**Structure Decision**: the generic halves live where their neighbours live — OAuth beside
`integration::kind`, the source trait beside `triggers::kind`, the fence beside the tools. Everything
Google-specific is one feature-gated module, `addons/google_workspace/`, so the addon can be read,
tested and deleted as a unit; its kind is registered in `integrations/kinds/`, matching Office. No
`google` word appears outside that module and the docs.

## Phases

These are the delivery order, not the task numbering: in [tasks.md](tasks.md) they become Phase 3–8
(one per user story, in this order) with a Polish phase after.

1. **OAuth framework and the addon skeleton** (US1). Descriptor, `OAuthClient`, pending rows,
   callback route, loopback, attention field, kind with its fields, connect flow, health.
2. **Gmail read and draft** (US2). Client, body walking and markdown, the five tools, fencing,
   caps, the tool-scope and status gates.
3. **Source hook and polling** (US3). `TriggerSource`, the scheduler spawn, the monitor migration,
   `trigger_source_state`, the Gmail kind's settings and validation, poll pass, cursor, dedup,
   payload, ignore-on-filter.
4. **Push and pull** (US4). `users.watch`, topic/subscription settings, JWKS cache, OIDC
   verification, the wake, pull with ack-after-admit, watch renewal, delivery-mode resolution.
5. **Health and recovery** (US5). Revocation → attention from a tool call and from a pass,
   transient-vs-fatal classification, backoff, one notification per reason, reconnect clearing,
   trigger deactivation when the addon is removed.
6. **Calendar and Drive read** (US6). Scope escalation per switch, the four tools, exports, caps.
7. **WebUI**: mockup and review, then `design/` and `webui/` — the kind card (client id, secret,
   service switches, Connect, account, attention), a `needs_attention` integration status, and the
   trigger's settings form from the listing.
8. **Docs and checks**: architecture notes, the user guide (Cloud project, client, consent screen,
   optional Pub/Sub topic and subscription), the quickstart run, clippy in both workspaces.

## Risks

- **An unauthenticated callback.** State is the only authenticator: hashed at rest, single use,
  ten-minute life, bound to person + integration + redirect. A refusal must not distinguish
  "unknown state" from "wrong person".
- **Scope creep.** The scope list is a function of three booleans, tested as an exact set for every
  combination; a service whose scopes are not granted contributes no tools.
- **Sync push verification.** `receive` is synchronous, so the keys are cached and refreshed by the
  source's background task; with no keys cached the push is refused (fail closed) and Pub/Sub's
  retry delivers it later. Say so in the docs.
- **Monitor regression.** The migration touches working trigger code. Move it in one commit with
  the existing monitor tests unchanged, plus a storage test that an old record still reads.
- **Double runs.** Two layers: the delivery table for redelivered notifications, and a per-message
  delivery id plus the history cursor for the source. A push racing a poll is the test that proves
  it.
- **Quota.** `messages.get` costs 60 units with a body; a 10-message pass is ~600, comfortably under
  6,000/minute/user, but a pass must still stop and back off on a 403 rate limit.
- **Unattended send.** There is no send tool in this version; the run's tool scope and the absence
  of the tool are both asserted, so the safety does not rest on a setting.
- **Vendor drift.** Access-token lifetime is read from `expires_in`, never assumed; Gmail's limits
  are documented in research.md with the date they were checked.

## Decisions

Provisional, pending the owner's answer to the issue's four questions (spec `## Clarifications`):
one account per agent (D1), the person's OAuth client (D2), the person sets up Pub/Sub (D3), polling
by default on the desktop (D4). Each is the option that adds no schema, no verification burden and
no new permission.

Technical decisions taken here:

- **D5 — `needs_attention` is durable and its own status.** A new nullable `attention` column on
  `integration` and `IntegrationStatus::NeedsAttention { reason }`, mirroring the trigger field.
  Reusing `Failed` would conflate an auth failure with a channel's fatal error and would not survive
  a restart, which the spec requires (FR-010, FR-005).
- **D6 — Access tokens live in memory only.** A refresh token at rest is unavoidable; an access
  token at rest would add write churn on every refresh and another secret to redact. The cache is
  keyed by integration and dropped when attention is set.
- **D7 — The monitor moves onto the source hook.** One spawn point and one state table beat a second
  hard-wired loop; the `trigger_monitor` table becomes `trigger_source_state` with a data move, and the trigger
  response keeps its `monitor` field name for clients.
- **D8 — Services are three booleans**, not a new multi-select field type: the kind form already
  renders booleans, and each switch must gate both tools and scopes on its own (FR-006, FR-009).
- **D9 — A push notification is `Intake::Ignore` plus a wake.** It carries no content, so making it
  an event would either start a run with nothing in it or duplicate the run the history read
  produces. Recording it as ignored keeps redelivery dedup in the delivery table.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Touching spec 071's monitor | The engine must have one way to start a long-running source (Principle II) | A second hard-wired spawn would make the scheduler branch on kind ids, which is the defect FR-039 removes |
