---
description: "Task list for the metavizier addon"
---

# Tasks: Metavizier Addon

**Input**: Design documents from `specs/079-metavizier-addon/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/agent-tools.md](contracts/agent-tools.md), [contracts/http-api.md](contracts/http-api.md), [quickstart.md](quickstart.md), [mockups/metavizier.html](mockups/metavizier.html)

**Tests**: included. The constitution requires a dummyplug end-to-end check for an agent-observable change, and the spec's refusals are only provable by tests.

**Organization**: by user story. Who is asking, the rule against spreading and the change record are shared by every story, so they are Foundational: the addon must never exist in a build without them.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1 to US6, as in the spec
- Paths are from the repository root; `core/` is short for `crates/vizier-core/src/`. Never run `cargo fmt` on the workspace. Code comments cite no spec, research or task ids.

---

## Phase 1: Setup

- [X] T001 Check `git -C landing status` and `git -C dummyplug status` for the local changes they carry, then make the matching branches with `just checkout 079-metavizier-addon` from the root `justfile`. Change nothing in either submodule; stop and ask if the checkout would touch those local changes.
- [X] T002 Add the empty feature `addon-metavizier = []` to `crates/vizier-core/Cargo.toml` and to `full` there, and to the `changes` job, the env list and the single-flag list in `.github/workflows/ci.yml`, each next to `addon-searxng`.

---

## Phase 2: Foundational (blocks every story)

**Purpose**: a turn knows who is asking, the capability cannot spread, and changes can be recorded. Nothing a person sees changes yet, except that the server now checks `agents:shell`.

### Who is asking

- [X] T003 Add `RequestSender { user_id: String, limited: bool }` and `VizierRequest.sender: Option<RequestSender>` to `core/schema/request.rs` (serde default, skipped when absent, doc comment: set only by the code that authenticated the person). Test there: an old stored request without it reads as `None`, and `to_prompt` never contains the id.
- [X] T004 Stamp it at the web entries: clear it in `stamp_on_receipt` and set it from the socket's `Principal` (`limited` = scoped key) in `crates/vizier-http/src/topic.rs`, again after `answer_turn`; in `core/service/agents.rs::chat` from `who`. Put the `Principal` → `RequestSender` conversion in one function in `core/auth/mod.rs`. Tests next to the existing `stamp_on_receipt` ones: a client's own `sender` is discarded; a question answer carries the answerer's.
- [X] T005 [P] Stamp it in live voice: keep the owner's user id and whether the opening key is scoped on `LiveVoiceSession` in `core/live_voice/session.rs`, set where `crates/vizier-http/src/topic.rs` starts a call, and put them on the spoken request. Test: a call opened with a scoped key sends `limited: true`. Depends on T003, T004.
- [X] T006 [P] Stamp it for platforms in `core/platform_links/sender.rs::stamp`: the linked user's id, or `None` when unlinked. Extend `core/platform_links/sender_tests.rs` with both cases. Depends on T003.
- [X] T007 Create `core/agents/asker.rs`: `Asker`, a cloneable shared handle whose default is "nobody"; `from_request` (only `Chat`, `AudioChat`, `QuestionAnswer`, matched exhaustively; needs a `sender`, not `limited`, no `app_origin`), `read_mid_turn`, `answered(set_id)`, and `person() -> Result<UserId, NoAsker>` with the typed reasons of data-model.md, including "not linked". A refused turn stays refused. Unit tests: one per state and per request kind. Depends on T003.
- [X] T008 Carry it: add `asker` to both `ToolContext` types (`core/agents/agent/mod.rs`, `core/agents/tools/mod.rs`), fill it from the opening request, add each message in `read_steered`, record answered question sets, and reset it to the default for a detached script in `core/agents/detached/mod.rs`. Every other construction site uses the default. Depends on T007.

### The capability cannot spread

- [X] T009 Add `METAVIZIER` to `core/access.rs::perm` and `metavizier` to `AVAILABLE_PERMISSIONS` in `core/storage/user.rs`. Test: an existing role does not gain it; a system role passes it.
- [X] T010 Add `AuthMethod::OnBehalf { agent_id }` to `core/auth/mod.rs` and settle every exhaustive match on it (`core/schema/revision.rs` is one). `Services::principal_for` refuses it like `Desktop`, so only the engine can make one.
- [X] T011 In `core/integrations/kind.rs` add to `IntegrationKind` the default methods `required_permission() -> Option<&'static str>` (`None`), `agents_may_install() -> bool` (`true`) and `warning() -> Option<&'static str>` (`None`); return `agents:shell` from `core/integrations/kinds/shell.rs`; expose `required_permission` and `warning` on `KindListing`.
- [X] T012 In `core/integrations/service.rs` add `Actor::OnBehalf { caller, agent_id, session }` and enforce the three rules of research R4 for create and for any update that does more than turn the integration off: the permission for `Person` and `OnBehalf`; `agents_may_install` for `Agent` and `OnBehalf`; and, for `OnBehalf`, no delete, no turning off and no `set_grants` on such a kind. `core/service/integrations.rs` builds the actor from the `Principal`. An agent may still remove or turn off its own. Depends on T010, T011.
- [X] T013 Tests for T012 in the integration service's test module, using a test-only kind with `agents_may_install() == false`: one per rule and actor, plus Shell without `agents:shell` refused on create and enable, allowed on turn-off. Branch on no kind id.

### The record

- [X] T014 [P] Create `core/schema/agent_change.rs` (`AgentChange`, `AgentChangeAction`) and `core/storage/agent_change.rs` (`AgentChangeStorage`: `record_agent_change`, `list_agent_changes(viewer, all, agent, before, limit)`), and wire both through `core/storage/mod.rs`.
- [ ] T015 Create `core/storage/sqlite/agent_change.rs` with `init_agent_change_schema` and the implementation, registered in `core/storage/sqlite/mod.rs`, and `core/storage/sql/postgres/migrations/0023_agent_change.sql`. Times go through `time::stored`. `delete_agent` leaves the rows. Tests on both backends: visible to the owner on the row, to the person who asked and to `all`, and to nobody else; newest first; the cursor; rows survive the agent's deletion. Depends on T014. **Left**: the storage tests on PostgreSQL; no database was reachable on the development machine, CI runs them.

**Checkpoint**: `cargo test -p vizier-core asker integrations agent_change` and `cargo test -p vizier-http` pass.

---

## Phase 3: User Story 1 - I ask an agent to create another agent (P1) 🎯 MVP

**Goal**: a permitted person installs the addon and asks for a new agent, which is theirs.

**Independent Test**: quickstart section 1.

- [X] T016 [US1] Give `AgentToolContext` in `core/integrations/kind.rs` a `deps: VizierDependencies` and pass it where the tools are composed, so a kind's tools can reach `Services`.
- [X] T017 [US1] Create `core/metavizier/mod.rs` with `acting(ctx) -> Result<Principal>`: the five checks of research R3 in order, each refusal worded as in contracts/agent-tools.md, and `target(who, agent_id)`, which refuses the calling agent and gives the same text for an unknown and an unseen agent. Gate the module on `addon-metavizier`. Depends on T008, T009, T010, T016.
- [X] T018 [US1] Create `core/metavizier/record.rs`: run a change and its `agent_change` row in one spawned task that the caller awaits. A row that cannot be written is logged and adds a warning to the result; the change stands. Test: dropping the awaiting call still leaves the change and its row. Depends on T015.
- [X] T019 [US1] Create the kind in `core/integrations/kinds/metavizier.rs` (family `addon`, no settings, `required_permission` `metavizier`, `agents_may_install` false, the warning from the mockup) and register it in `core/integrations/kinds/mod.rs` behind the flag. Its tools take the addon's id as their category, as other addons' do, so `ToolCategory` does not change. Keep them out of `DREAM_TOOL_NAMES`. Depends on T012, T017.
- [X] T020 [US1] Create `core/agents/tools/metavizier/agents.rs` with `metavizier_list_options` (providers, models, integration kinds with `can_add`, Metavizier left out) and `metavizier_create_agent`: check the provider and model pair against `service::catalogue`, call `service::agents::create` as the person, record `created`. `///` docs on `Input`/`Output` are what the model reads. Depends on T018, T019.
- [X] T021 [US1] End-to-end tests for quickstart section 1 in `crates/vizier-core/tests/dummyplug_e2e.rs` (names starting `metavizier_`), with a small helper that installs the addon and sends as a given person. Depends on T020.

**Checkpoint**: usable over the API by a permitted person. The server refuses everyone else.

---

## Phase 4: User Story 2 - I ask an agent to look at, change and delete my agents (P1)

**Goal**: list, read, change one setting, and delete after a confirmation Vizier asks.

**Independent Test**: quickstart sections 2 and 4.

- [X] T022 [US2] Add `AgentPatch` and `patch(s, who, agent_id, patch)` to `core/service/agents.rs`, sharing the checks and the save with `update()` through one helper. Absent leaves a field alone; `null` clears where allowed; a patch with no difference saves nothing and does not restart. Returns the names changed. Tests: each field alone leaves the rest of the stored config byte for byte the same, including memory limits, retry, chunking, sharing and the face.
- [X] T023 [US2] Add `metavizier_list_agents` and `metavizier_get_agent` to `core/agents/tools/metavizier/agents.rs` (`can_*` from `access::allows`; no secret values and no legacy shell block). Depends on T017.
- [X] T024 [US2] Add `metavizier_update_agent` to the same file over `patch`, recording `edited` with field names only. Depends on T018, T022, T023.
- [X] T025 [US2] Factor the posting of a question set out of `AskQuestion::call` in `core/questions/tool_question.rs` into `questions::present`, with no change for `ask_question`; its existing tests must pass unmodified.
- [X] T026 [US2] Create `core/metavizier/deletion.rs`: the request stored in `StateStorage` under `metavizier_deletion__{set_id}`, the card's text, and the check that it was this person, this agent, this conversation, this turn and a yes. Unit tests for each of those failing. Depends on T008, T025.
- [X] T027 [US2] Create `core/agents/tools/metavizier/deletion.rs` with `metavizier_request_deletion` (1 to 10 agents, refused as a whole, ends the turn) and `metavizier_confirm_deletion` (access checked again for each agent, one failure does not stop the rest, records `deleted`). Depends on T018, T026.
- [X] T028 [US2] End-to-end tests for quickstart sections 2 and 4 in `crates/vizier-core/tests/dummyplug_e2e.rs`. Depends on T024, T027.

---

## Phase 5: User Story 3 - The capability never spreads (P1)

**Goal**: prove it on every path. The rules themselves are Foundational.

**Independent Test**: quickstart section 3.

- [X] T029 [US3] In `core/agents/tools/self_integrations.rs` leave kinds with `agents_may_install() == false` out of `list_integration_kinds`, and give `create_integration` and `update_integration` the contract's refusal text. Test that an agent can still remove its own.
- [X] T030 [US3] End-to-end refusals in `crates/vizier-core/tests/dummyplug_e2e.rs`: a person without the permission; a scheduled run, a trigger, a subagent, a consultation, a detached script and its delivery turn, an app page's message; a second person's message mid-turn; self-management adding or turning on metavizier. A dream is not offered the tools. Depends on T020, T029.
- [X] T031 [P] [US3] Create `crates/vizier-http/tests/metavizier.rs` over the real router: a frame with a forged `user` and `sender` acts as the signed-in person; a scoped key is refused; an unlinked and then linked platform sender. Depends on T020.
- [X] T032 [US3] Agreement test in `core/metavizier/mod.rs` tests: for every combination of owner, share preset, stranger and administrator with each role limit, `acting` plus the service gives the same answer as the direct `Principal`, or a stricter one (SC-003). Depends on T024, T027.

**Checkpoint**: the P1 stories are complete. This is the first version worth merging.

---

## Phase 6: User Story 4 - I ask an agent to connect another agent (P2)

**Goal**: addons, MCP servers and channels on an agent the person manages.

**Independent Test**: quickstart section 5.

- [X] T033 [US4] Create `core/agents/tools/metavizier/integrations.rs` with the list, add, update and remove tools over `service::integrations` as the person. Secrets stay masked and a masked value sent back is kept; pairing codes are never shown; a legacy row linked to several agents is refused; records `integration_*` with the integration's name. Depends on T012, T018.
- [X] T034 [US4] End-to-end tests for quickstart section 5 in `crates/vizier-core/tests/dummyplug_e2e.rs`, and the `403` for Shell over HTTP in `crates/vizier-http/tests/metavizier.rs`. Include a channel token already used by another agent. Depends on T033.

---

## Phase 7: User Story 5 - I decide who may use it, and can take it back (P2)

**Goal**: the permission in roles, the warning before adding, and an immediate end.

**Independent Test**: quickstart section 6.

**⚠ The UI tasks here and in Phase 8 wait for the user's approval of [mockups/metavizier.html](mockups/metavizier.html).**

- [X] T035 [US5] End-to-end test in `crates/vizier-core/tests/dummyplug_e2e.rs`: the permission removed, then the addon turned off, between two calls of one turn; the next call is refused each time. Depends on T021.
- [X] T036 [P] [US5] Add the Metavizier mark to `design/src/components/IntegrationLogo/` with its story, in both themes.
- [X] T037 [P] [US5] Add the permission's label, group and description to `webui/app/lib/permissions.ts` and its test.
- [X] T038 [US5] In `webui/app/routes/integrations-addons.tsx` replace `kind === 'shell'` with the kind's `required_permission`, hide an addon the person may not add unless it is installed (then only off and remove), and show `warning` in the existing confirm dialog before adding. Regenerate `webui/app/api/schema.d.ts` first. Cover the rule with a pure function and test in `webui/app/lib/access.ts`. Depends on T011, T019, T036.

---

## Phase 8: User Story 6 - I can see what was done in my name (P2)

**Goal**: one page with the record, and a notification to the owner.

**Independent Test**: quickstart section 7.

- [X] T039 [US6] Add the notification category `agent_changed` in `core/schema/notification.rs`, `core/notifications/mod.rs` and `core/notifications/text.rs`: to the owner only, only when someone else asked, names only. Like `app_driver_lost`, exempt it from the orphan purge (`core/storage/sqlite/notification.rs`) and the visible-agents filter (`core/service/inbox.rs`). Send no `integration_event` notification for `Actor::OnBehalf`. Raise it from `core/metavizier/record.rs`. Tests for each. Depends on T018.
- [X] T040 [US6] Create `core/service/agent_changes.rs::list` (owner, asker, or `agents:manage_all`) and `GET /agent-changes` in `crates/vizier-http/src/api/v1/agent_changes.rs`, mounted in `api/v1/mod.rs` and listed in the OpenAPI document in `crates/vizier-http/src/lib.rs`. It exists without the flag. Tests for quickstart section 7 in `crates/vizier-http/tests/metavizier.rs`. Depends on T015.
- [X] T041 [US6] Re-record the conformance baselines in `crates/vizier-http/tests/conformance/` and regenerate `webui/app/api/schema.d.ts`; check that the diff holds only this feature's changes. Depends on T011, T040.
- [X] T042 [US6] Add `webui/app/api/endpoints/agentChanges.ts` and `webui/app/lib/agentChanges.ts` (the sentence for each action, with tests). Depends on T041.
- [X] T043 [US6] Build `webui/app/routes/settings-agent-changes.tsx` from existing design components as in the mockup: filter from `?agent=`, deleted agents marked, empty state, load more. Register it in `webui/app/routes.ts` and the settings navigation, and link the notification to it. Depends on T042.

---

## Phase 9: Polish

- [X] T044 [P] Write `docs/src/configuration/metavizier-addon.md` and list it in `docs/src/SUMMARY.md`; update `docs/src/configuration/agents.md`, `docs/src/api-integration/rest-api.md` and `build-flavours.md`, including that the server now checks `agents:shell`.
- [X] T045 [P] Update `docs/architecture/agents.md` (the sender and the asker), `integrations.md` (the two kind methods and the third actor), `tools.md` and `notifications.md`.
- [ ] T046 Run the checks of quickstart section 8: the flag alone, storage tests on PostgreSQL, clippy in both Cargo workspaces, `just web-check`, `just app-test`. Watch free space on C: and limit build jobs if the page file runs short. **Left**: PostgreSQL (as T015), and the desktop smoke test (`app/src-tauri/tests/smoke.rs`), which could not be built while the desktop app was running. The rest passed.
- [X] T047 Walk the (UI) steps of [quickstart.md](quickstart.md) in the running app at 1280 px and 375 px, light and dark, and do the real-model check of SC-001. Note anything not checked there.

---

## Dependencies

```text
Setup ─> Foundational ─┬─> US1 ─┬─> US2 ─> US3 ─> first version worth merging
                       │        ├─> US4
                       │        └─> US5
                       └─> US6 (record and route need only Foundational; its notification needs T018)
                                             all ─> Polish
```

- In Foundational, "who is asking" (T003–T008), "cannot spread" (T009–T013) and "the record" (T014–T015) are independent of each other.
- US3's agreement test (T032) needs US2's tools.
- `dummyplug_e2e.rs` is shared by T021, T028, T030, T034 and T035, so those go one at a time.

## Parallel examples

- **Foundational**: T006 and T014 once T003 is done, next to T009–T011.
- **US3**: T031 next to T030.
- **US5**: T036 and T037 together.
- **Polish**: T044 and T045 together.

## Implementation strategy

1. **MVP**: Phases 1 to 3. A person can create agents through the API, and the rule against spreading is already in place.
2. **First mergeable version**: add Phases 4 and 5, so all three P1 stories are done and proven.
3. **Then** US4, US5 and US6, in any order. UI work starts once the mockup is approved.
