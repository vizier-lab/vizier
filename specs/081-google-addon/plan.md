# Implementation Plan: Google Workspace Add-on for Gmail

**Branch**: `081-google-addon` | **Date**: 2026-12-03 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `/specs/081-google-addon/spec.md`
**Research**: [research.md](./research.md) (findings F1–F10, decisions D1–D15)

## Summary

Ship a Google Workspace **HTTP add-on** whose cards Vizier renders, so a person can summarise, question
and draft replies to the mail in front of them, and — when the deployment opts in — have new mail reach
Vizier through Gmail `users.watch` + Cloud Pub/Sub push, with `history.list` as the only way mail is read.

Three surfaces, adopted in that order:

1. **Panel** (`POST /api/v1/google/addon`) — card JSON for the contextual, homepage and compose triggers,
   authenticated by Google's `systemIdToken` and identified by the `userOAuthToken`, which also does the
   Gmail reads the card needs. Works with no ingestion at all.
2. **Ingestion** (`POST /api/v1/google/push`) — a public endpoint that verifies the Pub/Sub OIDC JWT,
   dedupes the delivery, and appends to a per-mailbox queue; a pump turns the queue into events, turns and
   drafts. A watchdog renews `watch` daily and reconciles history every 15 minutes.
3. **Management** — a WebUI connection card, `GET /api/v1/google/connections`, `GET /utils/capabilities`,
   the OAuth consent/callback routes, a setup page, and an add-on manifest template for operators.

The grant lives in `integration.settings` (encrypted by the existing spec-031 boundary); everything else in
one new table set. A Gmail thread is a conversation (`VizierChannelId::Gmail(connection, thread)`), and a
turn's answer becomes a draft — never a send.

## Technical Context

**Language/Version**: Rust (workspace edition 2024), TypeScript/React 19 for the small WebUI surface.

**Primary Dependencies**: `reqwest` (Gmail + token + JWKS HTTP), `jsonwebtoken` 11 with `aws_lc_rs`
(already a workspace dependency, used by `vizier-http`), `ring` via the existing `encryption` module,
`base64`/`serde_json` for the push envelope, `axum` for the routes. **No new crate.**

**Storage**: SQLite by default, PostgreSQL opt-in — one `GoogleStorage` trait on `VizierStorageProvider`,
implemented once in `storage/sqlite/google.rs` against the shared dialect, plus PostgreSQL migration
`0021_google_gmail.sql`.

**Testing**: `cargo test` per crate; `GoogleApi` trait with a test double and injected JWKS keys
(research D15); `crates/vizier-core/tests/gmail_ingest.rs` for the pipeline; `crates/vizier-http/tests/google.rs`
for the routes; `cargo test -p vizier-core --no-default-features --features addon-gmail` for the flag alone.
**End-to-end**: dummyplug steps in [quickstart.md](./quickstart.md) (constitution e2e gate), plus
`just web-check` for the WebUI.

**Target Platform**: the server (Linux/macOS/Docker) and the desktop app's embedded runtime; the panel is
rendered by Google, so no platform-specific code.

**Project Type**: web service + embedded WebUI + external UI contract (card JSON).

**Performance Goals**: push handler acknowledges in < 150 ms without calling Gmail; ingestion lag p95
< 60 s; a card render < 2 s with no model call; 1,000 mailboxes per deployment without per-mailbox tasks
that busy-loop.

**Constraints**: add-on execution budget 30 s (start-then-refresh); Pub/Sub ack deadline 10 s; Gmail
6,000 units/min/user and 1.2 M/min/project; message body cap for storage; no mail content in logs.

**Scale/Scope**: tens of mailboxes per deployment (self-hosted), 1 conversation per thread, ~2,500 LOC Rust
+ ~400 LOC TSX + docs and manifest.

## Constitution Check

*GATE: evaluated before Phase 0 and re-checked after Phase 1 design.*

| Principle / gate | Verdict | Notes |
|---|---|---|
| **I. Lean by default** | PASS | No new crate (`jsonwebtoken`, `reqwest`, `ring`, `axum` all present). One trait with two real implementations (`GoogleApi`: HTTP + test double) and one storage trait, which is the house pattern, not a speculative abstraction. Config is a single `vizier.google` section. |
| **II. DRY via traits** | PASS | The connection is an `IntegrationKind`, so settings, encryption, redaction, events, health and per-agent ownership are inherited rather than copied. The conversation is a `VizierChannelId` variant, so history/memory/usage work unchanged. **No branch on "gmail" in `agents/process.rs`** — the pump holds the reply channel (research D10). |
| **III. Self-contained default** | PASS | Feature off in the default build; with it off nothing compiles in and no route exists. With it on but unconfigured, the capability report says "off" and every route is absent. Nothing on the `vizier run` default path contacts Google. The Google dependency is inherently an opt-in network feature, documented as such. |
| **IV. Portability** | PASS | No new OS, path or arch assumptions; HTTPS only through `reqwest`; `Cross.toml` targets unaffected; tests run offline against the double. |
| **V. Unified errors & observability** | PASS | `crate::Result` + `throw_vizier_error`; `tracing` only; `vizier.gmail.*` span attributes carry ids and counts, never content (FR-040). |
| **Flag rules** | PASS | `addon-gmail` in `crates/vizier-core/Cargo.toml`, added to `full`, CI `changes` entry; adds a capability, changes no API shape (D14). |
| **Design before UI code** | PASS | [mockups/](./mockups/) holds the reviewed ASCII mockups for the Gmail cards and the WebUI connection card before any TSX. |
| **Dummyplug e2e** | PASS | [quickstart.md](./quickstart.md) scripts the panel ask, ingestion, draft creation, replay and reconciliation as dummyplug steps against the test double. |
| **Matching branches / conventional commits** | PASS | `081-google-addon` already exists in workspace, `dummyplug` and `landing`; commits are conventional, local only. |

**Post-design re-check**: unchanged. No violation needs the Complexity Tracking table.

## Project Structure

### Documentation (this feature)

```text
specs/081-google-addon/
├── spec.md              # what and why
├── research.md          # findings + decisions D1–D15
├── plan.md              # this file
├── data-model.md        # tables, state machines, invariants
├── quickstart.md        # operator setup + dummyplug e2e steps
├── contracts/           # push, cards, HTTP, tools, manifest/config
├── mockups/             # ASCII mockups (design gate)
├── checklists/          # requirements, verification
├── tasks.md             # phase 2
└── analysis.md          # cross-artifact analysis
```

### Source code (repository root)

```text
crates/vizier-core/src/gmail/            # new module, behind `addon-gmail`
├── mod.rs            # GmailMailboxes: the pump, its timer, reconcile(), status()
├── config.rs         # GoogleConfig from `vizier.google`, `enabled()`, shape (off/panel/ingest)
├── client.rs         # GoogleApi trait + HttpGoogleApi (profile, watch, stop, history, get, draft)
├── oauth.rs          # consent URL, code exchange, refresh, revoke, incremental auth
├── jwt.rs            # push token verification, JWKS cache keyed by kid
├── push.rs           # envelope decode, delivery dedupe, enqueue, ack policy
├── history.rs        # incremental sync, 404 → bounded full sync, batching
├── watch.rs          # renewal, ownership (one active watch per mailbox), stop
├── mailbox.rs        # per-mailbox job loop: events → turns, backoff, status writes
├── turn.rs           # request build, reply receiver, draft write, idempotency
├── cards.rs          # card model → JSON (contextual, homepage, compose, link, working, result)
├── mime.rs           # RFC 5322 draft: headers, quoting, encoded words, text+html
└── store.rs          # GoogleStorage trait use-sites (thin: the trait lives in storage/)

crates/vizier-core/src/integrations/kinds/google_gmail.rs   # IntegrationKind (family Channel)
crates/vizier-core/src/storage/google.rs                    # GoogleStorage trait
crates/vizier-core/src/storage/sqlite/google.rs             # impl (SQLite + PostgreSQL dialect)
crates/vizier-core/src/storage/sql/postgres/migrations/0021_google_gmail.sql
crates/vizier-core/src/service/gmail.rs                     # connect/disconnect/status/ask authorization
crates/vizier-core/src/schema/session.rs                    # + VizierChannelId::Gmail
crates/vizier-core/src/schema/usage.rs                      # + UsageActivity::Gmail
crates/vizier-core/src/runtime.rs                           # spawn the pump; RuntimeOptions unchanged
crates/vizier-core/src/dependencies.rs                      # `deps.gmail` handle (Option)
crates/vizier-core/src/config.rs / config/google.rs         # `vizier.google`

crates/vizier-http/src/api/v1/google.rs                     # push, addon cards, oauth, connections
crates/vizier-http/src/api/v1/mod.rs                        # mount, public vs require_auth
crates/vizier-http/src/api/v1/utils.rs                      # capabilities.google_addon
crates/vizier-http/assets/integrations/gmail.svg

webui/app/screens/settings/GoogleConnectionCard.tsx
webui/app/lib/google.ts                 # pure: status → label, expiry formatting
webui/app/stores/google.ts              # connection state
webui/app/routes/settings-google.tsx    # the connection page (if a page, not a card, is needed)

deploy/google/addon-manifest.template.json
deploy/google/README.md
docs/src/configuration/google-addon.md
docs/src/SUMMARY.md                     # one entry

crates/vizier-core/tests/gmail_ingest.rs
crates/vizier-http/tests/google.rs
crates/vizier-core/src/gmail/tests.rs   # jwt, mime, cards, history, dedupe units
```

**Structure Decision**: engine code in `vizier-core` (the pump, the pipeline, the protocol), routes in
`vizier-http`, metadata in `specs/081-google-addon/`. The add-on manifest is a deployment artifact, not
compiled in, because it must name the operator's own URLs.

## Phases

### Phase 0 — Research (done)

`research.md`: F1–F10 with sources, D1–D15 with alternatives, and six explicitly unverified items.

### Phase 1 — Design (done)

`data-model.md` (four tables, one state machine, invariants), `contracts/` (push, cards, HTTP, tools,
manifest/config), `quickstart.md`, `mockups/`, `checklists/`.

### Phase 2 — Tasks

`tasks.md`, organised by user story: US1 panel (P1), US2 ingestion (P1), US3 automatic drafts (P2),
US4 health (P2), US5 installation (P3), US6 management (P3), with a foundational phase for the feature
flag, config, channel id, storage and the `GoogleApi` seam.

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Restricted-scope review blocks a public listing | Feature unusable publicly | Own-client shape is the default (D1); panel-only mode needs no restricted scope |
| Gmail's per-user unit budget | Ingestion stalls under bursts | Store the cursor, `history.list` (2 units) for reconciliation, lazy body fetch, exponential backoff on 429 |
| Watch silently lapses | Mail believed watched but isn't | Daily renewal at 50% of remaining life, expiry authoritative, status + one notification per episode |
| Duplicate drafts from redelivery | Person sees two drafts | Two idempotency keys + draft id stored on the turn (D8, FR-034) |
| Card JSON limits / 30 s budget | Panel feels broken | `cards.rs` caps widgets and text; every action is start-then-refresh |
| Mail content leaks into logs | Security incident | FR-040 + a test that asserts no body/subject in captured tracing output |
| Multiple connections to one mailbox | Diverging cursors | One active watch, passive connections (D9) |
| Operator cannot create Cloud resources | No ingestion | Setup page lists them; capability reports "panel" until ingestion is configured |

## Complexity Tracking

No violations. The single new abstraction is `GoogleApi`, justified by two implementations (HTTP and test
double); the storage trait follows the existing `VizierStorageProvider` composition rather than adding a
parallel one.
