# Specification Analysis Report — 073-google-addon

**Date**: 2026-12-03 · **Artifacts**: [spec.md](./spec.md) (45 FR, 10 SC), [plan.md](./plan.md),
[tasks.md](./tasks.md) (99 tasks), [data-model.md](./data-model.md), [contracts/](./contracts/),
[research.md](./research.md), [quickstart.md](./quickstart.md), [mockups/](./mockups/)

Non-destructive: no artifact was edited to make this report read better.

## Findings

| ID | Category | Severity | Location(s) | Summary | Recommendation |
|---|---|---|---|---|---|
| A1 | Coverage gap | HIGH | spec.md FR-009; tasks.md T007, T092 | Nothing asserts that the refresh token is encrypted at rest and absent from every response. T007 implements storage; no test reads the row back and fails on plaintext. | Add a task: connect against the stub, then assert the stored `integration.settings.refresh_token` starts with `enc:v1:` and that `GET /connections` contains no token substring. |
| A2 | Coverage gap | HIGH | spec.md FR-033, US2 scenario 6; tasks.md T050, T061 | Label exclusion and draft/chat exclusion are required, but only self-sent is tested (T057). US2's own acceptance scenario 6 has no test. | Add a task for `excluded_label` and `draft` reasons, asserting no event and no turn. |
| A3 | Coverage gap | HIGH | spec.md SC-004; tasks.md T041 | SC-004 promises zero duplicates across **1,000** replayed notifications; T041 replays one message five times. The criterion is stronger than the test. | Either add a looped test at 1,000 deliveries (cheap, it is one insert each) or lower SC-004 to what is measured. Prefer the test. |
| A4 | Underspecification | MEDIUM | spec.md FR-011; tasks.md T048/T049 | "One Google account per deployment per person" is stated but no task validates it, and no schema constraint enforces it. Two links for one person are currently representable. | Add the validation in `service::gmail::connect` plus a test; state in data-model.md that `UNIQUE` is per `(user, email)` if the rule is kept. |
| A5 | Coverage gap | MEDIUM | spec.md FR-010; tasks.md T049 | Scopes are requested correctly but "re-checked when the grant is used" has no task: a grant lacking `gmail.modify` would fail deep inside a Gmail call instead of at the connection's status. | Add a scope check on refresh that moves the connection to `needs_authorisation` with `scope_missing`. |
| A6 | Coverage gap | MEDIUM | spec.md FR-040; tasks.md T092 | "No content in logs" is implemented by discipline (span attributes) but never asserted. This is the feature's highest-consequence privacy rule. | Add a test that captures `tracing` output during an ingest + card render and fails on the subject or body substring. |
| A7 | Coverage gap | MEDIUM | spec.md FR-041; tasks.md T046, T047 | T046 covers Gmail's 429; nothing covers **our** endpoint's 429 on repeated bad tokens, which is a distinct requirement (`rate_limited` in contracts/http.md). | Add a test posting 20 unauthorized pushes and expecting a 429 with `Retry-After`. |
| A8 | Inconsistency | MEDIUM | plan.md §Source code vs tasks.md T006/T007 | `plan.md` lists `crates/vizier-core/src/gmail/store.rs` as a file; no task creates it, and the storage work lives in `storage/google.rs` + `storage/sqlite/google.rs`. | Delete `store.rs` from the plan (the storage trait is the seam) or add a task. Deleting is leaner. |
| A9 | Ambiguity | LOW | spec.md FR-032 vs US1 scenario 4 | "Policy `notify` means no model call" reads absolutely, while the panel can still start a turn in the same connection. | Scope the sentence to ingested messages: "no model call **for mail that arrives**". |
| A10 | Terminology | LOW | spec.md / contracts / data-model | "Google connection", "connection", "mailbox" and `google_mailbox` name the same thing; `google_mail_event` vs "mail event". | Pick "connection" in prose and `google_mailbox` only as the table name; add one sentence to data-model.md. |
| A11 | Task granularity | LOW | tasks.md T047 | T047 mounts a route and implements its handler in two crates — the one task in the file that spans two layers. | Acceptable, but if it is split, do it by adding T100 rather than a suffixed id (the format forbids `T047b`). |
| A12 | Unverifiable claim | LOW | plan.md §Technical Context | "~2,500 LOC Rust + ~400 LOC TSX" is an estimate presented next to measured facts. | Mark it as an estimate or drop it; the spec's Success Criteria do not depend on it. |
| A13 | Consistency | LOW | contract http.md vs tasks.md T035 | The linking code is redeemed at `POST /connections/code`, which is not in the route table of contracts/http.md. | Add the row to the route table (`public`, `state`-less, code-only, rate limited). |

**Critical issues**: 0. No finding violates a constitution MUST.

## Coverage Summary

| Requirement | Has task? | Task IDs | Notes |
|---|---|---|---|
| FR-001 flag / capability | yes | T001, T077 | |
| FR-002 panel without ingestion | yes | T030, T038, T078 | |
| FR-003 capability shape | yes | T055 | |
| FR-004 no GCP provisioning | yes | T083 | docs + setup panel only |
| FR-005 no IMAP/polling | **no** | — | architectural; nothing records the absence |
| FR-006 consent link | yes | T048 | |
| FR-007 one agent per connection | yes | T021, T049 | |
| FR-008 unlinked user sees code | yes | T025, T035 | |
| FR-009 encrypted, never returned | partial | T007 | **A1** |
| FR-010 minimal scopes, re-checked | partial | T049 | **A5** |
| FR-011 one Google account per person | **no** | — | **A4** |
| FR-012 panel context | yes | T031 | |
| FR-013 three actions + compose | yes | T030, T031, T036 | |
| FR-014 start + refresh | yes | T032, T033 | |
| FR-015 answer + one draft | yes | T033, T034 | |
| FR-016 never send | yes | T034 | no negative test (**A1-adjacent**) |
| FR-017 one-sentence failures | yes | T038 | |
| FR-018 homepage | yes | T031 | |
| FR-019 watch on connect | yes | T049 | |
| FR-020 signed push only | yes | T047 | |
| FR-021 idempotent per delivery | yes | T047 | |
| FR-022 idempotent per message | yes | T041, T042 | |
| FR-023 incremental from stored cursor | yes | T050 | |
| FR-024 monotonic | yes | T043 | |
| FR-025 404 → bounded full | yes | T052 | |
| FR-026 scheduled + startup reconcile | yes | T052 | |
| FR-027 renewal + one notification | yes | T071, T072 | |
| FR-028 disconnect/reconnect | yes | T053, T073 | |
| FR-029 one active watch | yes | T070, T075 | |
| FR-030 metadata only, capped bodies | yes | T045, T050 | |
| FR-031 thread conversation | yes | T020, T050 | |
| FR-032 policy | yes | T060 | ambiguity **A9** |
| FR-033 exclusions | partial | T050, T061 | **A2** |
| FR-034 one draft per turn | yes | T034, T062 | |
| FR-035 text+HTML, unicode/RTL | yes | T019, T028 | |
| FR-036 attachments not attached | yes | T019, T045 | |
| FR-037 never overwrite foreign draft | yes | T058, T063 | |
| FR-038 failed draft keeps answer | yes | T059 | assertion is partial |
| FR-039 tools, no send tool | yes | T021 | |
| FR-040 no content in logs | partial | T092 | **A6** |
| FR-041 rate limit + bound body + ack unknown | partial | T047 | **A7** |
| FR-042 permissions, same 404 | yes | T054, T085 | |
| FR-043 restart durability | yes | T067 | |
| FR-044 every failure visible | yes | T038, T072 | |
| FR-045 docs, manifest, offline check | yes | T079–T083, T097 | |

**Coverage**: 43 of 45 FRs are covered — 38 fully and 5 partially (FR-009, FR-010, FR-033, FR-040,
FR-041) — **96%**. FR-005 has no task by design (an absence is not implementable); FR-011 has none (**A4**).

## Constitution Alignment

| Principle | Status | Note |
|---|---|---|
| I. Lean | PASS | No new crate; `GoogleApi` has two implementations; one config section |
| II. DRY via traits | PASS | Kind + channel variant + storage trait; no Gmail branch in the agent loop (research D10) |
| III. Self-contained default | PASS | Flag off by default; unconfigured reports `off`; no route exists (T077/T078 pin it) |
| IV. Portability | PASS | No new platform code; `Cross.toml` untouched |
| V. Errors & observability | PASS | `crate::Result`, `tracing`; content rule needs the test in A6 |
| Flag rule | PASS | T001 adds the flag to `full` and to the CI `changes` job |
| Design before UI | PASS | `mockups/` written before any TSX task |
| Dummyplug e2e | PASS | quickstart §B, walked by T097 |

## Unmapped / weakly mapped tasks

- T009 (`examples/google_stub.rs`), T008 (icon), T093 (retention purge), T094 (#82 entry) map to no FR
  directly; they are infrastructure the FRs assume. Acceptable.
- T098 (walk the real setup) and T099 (measure the SCs) map to SC-008 and SC-001…SC-010 rather than an FR.

## Metrics

- Functional requirements: **45**; success criteria: **10**; user stories: **6**
- Tasks: **99** (Setup 9, Foundational 14, US1 15, US2 17, US3 9, US4 11, US5 8, US6 8, Polish 8)
- Requirements with ≥1 task: **43/45 (96%)**; 38 fully, 5 partially; 2 with none (one deliberate)
- Ambiguities: **1** (A9); duplications: **0**; terminology items: **1** (A10)
- Critical: **0**; HIGH: **3** (A1–A3); MEDIUM: 5; LOW: 5

## Could not be verified

These are honest limits of the research, not gaps in the artifacts:

1. Any CASA/AL assessment **duration** — Google publishes none; the plan treats it as an operational risk,
   not a schedule input.
2. Whether Gmail tolerates more than one `watch` per mailbox — avoided by design (D9), not proven.
3. The real granted lifetime of a `watch` (only `expiration` is authoritative).
4. End-to-end behaviour against real Gmail and a real Pub/Sub subscription: the stub reproduces the
   documented contracts (F3–F5), not Google's implementation. T098 is the task that closes this.
5. Whether the add-on's 30 s budget includes network time to Vizier — the design assumes it does (D11), which
   is the conservative reading.

## Next Actions

1. Add five tasks before implementation starts (as **T100–T104**, not suffixed ids): token-at-rest test (A1),
   label/draft exclusion test (A2), 1,000-delivery replay test (A3), scope re-check (A5), log-content test
   (A6), endpoint rate-limit test (A7).
2. Edit `plan.md` to drop `gmail/store.rs` (A8) and mark the LOC figure as an estimate (A12).
3. Reword FR-032 to "no model call for mail that arrives" (A9), and add the `/connections/code` row to
   `contracts/http.md` (A13).
4. Decide FR-011 (one link per person) and either enforce it in `service::gmail::connect` or remove it from
   the spec.
5. Get Darma's answer on D1 (distribution shape) and D3 (default policy) before `/speckit-implement`; both
   change what "done" means for US3 and US5.
