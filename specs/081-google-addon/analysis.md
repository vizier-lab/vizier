# Specification Analysis Report — 081 Google Workspace Addon

**Run**: 2026-12-12, after `tasks.md` was generated.
**Artifacts**: [spec.md](spec.md), [plan.md](plan.md), [tasks.md](tasks.md), [data-model.md](data-model.md),
[contracts/](contracts/), `.specify/memory/constitution.md`.
**Mode**: read-only. Findings were applied only where they were unambiguous wording defects; the rest
are recommendations.

## Specification Analysis Report

| ID | Category | Severity | Location(s) | Summary | Recommendation |
|----|----------|----------|-------------|---------|----------------|
| I1 | Inconsistency | HIGH | spec §FR-007 (before the fix) | "Starting a flow and completing it MUST require the same permission" cannot hold: the callback has no session. A requirement that cannot be satisfied is a defect, not a detail. | **Applied**: FR-007 now separates starting (permission) from the callback (state only). |
| I2 | Ambiguity | MEDIUM | spec §FR-024 (before the fix) | "whether to mark messages read (only where the version supports it)" — the version does not support it, and the conditional left the behaviour open. | **Applied**: FR-024 now requires the setting to be shown and refused, with the reason. |
| C1 | Coverage gap | MEDIUM | spec §FR-008 | "usable by a second kind without changing the flow" has a structural task (T009, the descriptor default) but no second implementation or flow test with different endpoints. | Accept: a second provider is not in this feature. Optionally extend T009's test kind to assert the URL and token exchange are built from the spec alone. |
| C2 | Coverage gap | MEDIUM | spec §Edge Cases "not the control node" | FR-036 says the engine runs sources on the control node, but no task asserted the role, only the gate (T033). | **Applied**: T033 now also asserts no source runs under a non-control role. |
| C3 | Coverage gap | LOW | spec §FR-042, SC-006 | The scan was spread across T029, T048 and T060; only T060 names the full artifact set. | Resolved by widening T060; keep the narrower assertions where they are. |
| D1 | Duplication | LOW | spec §FR-018, §FR-044 | "bounded tools" and "the bounds are these numbers" overlap. | Keep: FR-018 states the principle (every tool), FR-044 fixes the values. Merging would hide which number belongs to which tool. |
| A1 | Ambiguity | LOW | spec §FR-044 "100 API calls per pass" | Token refreshes, JWKS fetches and profile reads are not counted; a reviewer cannot tell whether they are. | Say "Gmail calls" in implementation; the spec's intent is the mailbox API, which T045 asserts. |
| A2 | Ambiguity | LOW | spec §FR-034 "does not notify once per failed pass for the same reason" | "Same reason" is not defined (the trigger has one error text at a time). | The data model's single `last_error` makes it unambiguous in practice; no change. |
| T1 | Terminology | LOW | spec/plan "needs attention" vs API `needs_attention` | Prose and field differ in style only. | Keep: prose is English, fields are snake_case; contracts/http-api.md §3 shows both. |
| P1 | Plan/task drift | MEDIUM | plan §Project Structure (before the fix) | `ui_pages/oauth.rs` existed in T018 but not in the plan's tree. | **Applied**: the file is in the tree. |
| P2 | Plan/task drift | LOW | tasks T002 vs T035 | T002 creates `trigger_source_state` with a copy; T035 moves the code. Order is right but reads as duplicated work. | None: T002 is storage, T035 is the callers. The dependency line says so. |
| P3 | Underspecification | MEDIUM | plan §Constitution "Lean by default" | The claim that the OAuth abstraction "arrives with a second implementation" is not true today (Google is the first). The descriptor is justified by the issue's reuse requirement instead. | Restate as the issue's explicit reuse requirement; noted in plan D5 context. |
| S1 | Scope | LOW | spec §Out of Scope vs issue §Phasing | The issue's phase 4 is deferred, so `gmail_send`, `gmail_modify` and the writes have no task. Intentional and stated. | Keep; the PR description must say so, or a reviewer will read the omission as a gap. |
| S2 | Scope | LOW | spec §Assumptions A1–A4 | Four provisional decisions (D1–D4) carry product risk if the owner disagrees. | Confirm before Phase 3; D2 (whose OAuth client) changes the guide, not the code; D1 and D3 change schema or settings. |

**Metrics**

- Total functional requirements: **44**
- Success criteria: **8**
- Total tasks: **73** (Setup 4, Foundational 4, US1 14, US2 9, US3 14, US4 9, US5 6, US6 6, Polish 7)
- Requirement coverage: **44/44** with at least one task; **41/44** with a task that tests the
  requirement directly (FR-008, FR-036's role case and FR-034's dedup wording rely on adjacent tasks)
- Ambiguities after the fixes: **3** (all LOW)
- Duplication: **1** (intentional)
- Critical issues: **0**
- Constitution violations: **0** (one justified deviation: touching spec 071's monitor, see plan
  §Complexity Tracking)

## Coverage Summary

| Requirement | Has task | Task IDs | Note |
|---|---|---|---|
| FR-001 OAuth declarable | yes | T009, T010 | |
| FR-002 PKCE + single-use state | yes | T010, T011, T012, T020 | |
| FR-003 server + loopback redirect | yes | T013, T017, T020 | |
| FR-004 secrets at rest, tokens in memory | yes | T007, T011, T012, T022 | |
| FR-005 refresh, invalid grant → attention | yes | T023, T055, T056, T057 | |
| FR-006 minimal scopes, escalation | yes | T015, T021, T064, T065 | |
| FR-007 permission + state-only callback | yes | T013, T017, T020 | wording fixed (I1) |
| FR-008 reusable by a second kind | partial | T009, T010 | C1 |
| FR-009 addon settings | yes | T015 | |
| FR-010 status, attention durable | yes | T005, T006, T022 | |
| FR-011 tools only per service | yes | T016, T028, T030, T065 | |
| FR-012 removal deactivates triggers | yes | T043 | |
| FR-013 no send/modify in this version | yes | T027, T058 | |
| FR-014 search | yes | T025, T026 | |
| FR-015 read message/thread | yes | T024, T025, T026 | |
| FR-016 drafts | yes | T025, T027 | |
| FR-017 fencing + fixed sentence | yes | T008, T026, T029 | |
| FR-018 caps per tool | yes | T025, T029 | |
| FR-019 error mapping, no secrets | yes | T023, T029, T060 | |
| FR-020 calendar read | yes | T061, T063 | |
| FR-021 drive read/exports | yes | T062, T063 | |
| FR-022 drive fencing/caps | yes | T063, T066 | |
| FR-023 trigger kind + ownership | yes | T037 | |
| FR-024 trigger settings | yes | T037 | wording fixed (I2) |
| FR-025 delivery auto | yes | T052 | |
| FR-026 poll from cursor | yes | T038, T041, T045 | |
| FR-027 push verification | yes | T046, T047, T048, T054 | |
| FR-028 notification is not an event | yes | T047, T048 | |
| FR-029 watch renewal/stop | yes | T049, T050 | |
| FR-030 dedup per message | yes | T038, T053 | |
| FR-031 payload shape | yes | T041 | |
| FR-032 resync on 404 | yes | T040 | |
| FR-033 filter before event | yes | T042 | |
| FR-034 trigger health + no spam | yes | T036, T045, T060 | |
| FR-035 bounded work, no bodies in logs | yes | T045, T052, T060 | |
| FR-036 source hook, control gate | yes | T032, T033 | C2 |
| FR-037 source reads triggers/state/backoff | yes | T038, T045 | |
| FR-038 source never starts a run | yes | T038 | uses `accept` |
| FR-039 monitor on the hook, no kind-id match | yes | T034, T035, T036 | |
| FR-040 stop for inactive/removed | yes | T043 | |
| FR-041 hostile input everywhere | yes | T008, T026, T063, T066 | |
| FR-042 no secrets in outputs | yes | T007, T012, T060 | C3 |
| FR-043 quota backoff | yes | T038, T057 | |
| FR-044 the numbers | yes | T029, T038, T041, T045 | |

## Constitution Alignment

| Principle | Verdict |
|---|---|
| I. Lean by default | Pass. No new crate (`jsonwebtoken` is already in the workspace and already used by `vizier-http`); one descriptor, one trait, one state table. |
| II. DRY via traits | Pass, and it repairs an existing violation: the source hook removes the hard-coded monitor spawn and the three `kind == "monitor"` branches. |
| III. Single binary, no required service | Pass. Polling needs nothing; Pub/Sub is optional. |
| IV. Cross-platform | Pass. Loopback only. |
| V. Dummyplug e2e | Planned (T004, T044, T053). |
| Workflow: design before UI | T067 is the mockup gate before any `design/`/`webui/` edit. |
| Workflow: feature flag entries | T001 names all four places (`Cargo.toml`, `full`, CI filters, CI build loop). |
| Workflow: lint hygiene | T069. |

## Unmapped Tasks

None. Every task maps to a requirement or a story; T001–T004 are setup, T067–T073 are the gates the
constitution requires. T073 ("update CHANGELOG only if the release process asks") is the one task
with no requirement; it is a process note, not work.

## Next Actions

- No CRITICAL issue: implementation may start once D1–D4 are confirmed (or accepted as provisional).
- Before Phase 3 (the first schema write), confirm **D1** (one account per agent) and **D3** (the
  person sets up Pub/Sub); both are cheap now and expensive after a migration.
- Before Phase 7 (docs), confirm **D2** (whose OAuth client), because the guide's shape depends on it.
- Optional improvements: extend T009's test kind to exercise the flow's URL building (C1); add the
  non-control-role assertion to T033 (C2).
- Rerun `/speckit-analyze` after any of those edits.
