---

description: "Task list for 074 sharee permissions and simpler roles"
---

# Tasks: Sharee Permissions and Simpler Roles

**Input**: Design documents from `specs/074-sharee-permissions/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/http-api.md, quickstart.md

**Tests**: Included. The spec's SC-001 asks for an access matrix with zero mismatches, and research R9 defines the matrix, migration, conformance and dummyplug tests.

**Organization**: Tasks are grouped by user story. Paths are from the repository root. `core/` means `crates/vizier-core/src/` and `http/` means `crates/vizier-http/src/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5 from spec.md

**Today's gap**: each service guards reads and writes with one shared view check. Anyone an agent is shared with can therefore write memory, CORE, skills and tasks, and edit the agent's identity and heartbeat documents. Splitting reads from writes per function is most of the work below.

---

## Phase 1: Setup

**Purpose**: branch everywhere, and get the UI decisions reviewed while the engine work runs.

- [X] T001 Create the `074-sharee-permissions` branch in the `landing` and `dummyplug` submodules with `just checkout 074-sharee-permissions` (constitution: matching submodule branches)
- [X] T002 [P] Mock up the agent's Sharing tab: per-person preset menu (Chat, Collaborator, Full, each with one plain sentence), the current preset on each row, and a "not available for this person" mark for grants their role lacks. Start from `design/src/components/ShareList/ShareList.tsx` and `webui/app/routes/agent-config.tsx` (sharing tab), in both themes. Any medium; keep it out of the repo if it is a local design file.
- [X] T003 [P] Mock up Settings › Roles with the 15 permissions in three groups (Admin, Basics, Feature limits), each with a one-line description. Start from `webui/app/routes/settings-role.tsx` and `design/src/components/PermissionRow/`, in both themes.
- [X] T004 [P] Mock up a sharee's view of a shared agent: level badge with its description, and the agent screens with the controls they lack hidden. Start from `webui/app/screens/shell/AgentSidebar.tsx` and the agent page, in both themes.
- [X] T005 Get the T002–T004 mockups reviewed and approved by the user. No `design/` or `webui/` task below starts before this.

---

## Phase 2: Foundational (blocking)

**Purpose**: the one decision point and the new share shape. Every story builds on these.

- [X] T006 Add `ShareGrant` (10 variants, serialized as in data-model.md), `Preset` (`chat`, `collaborator`, `full`, with `grants()` and `of(&BTreeSet<ShareGrant>) -> Option<Preset>`), `AgentAction` (every row of data-model.md › AgentAction) and its three tables (`grant()`, `feature_limit()`, `is_view_all_read()`) in `core/access.rs`. Also add the role-permission string constants: `agents:view_all`, `agents:manage_all`, `agents:create` and the seven feature limits.
- [X] T007 Implement `may(caller, agent, action) -> Result<(), Denied>` in `core/access.rs`, in the order of research R1: system; feature limit; owner or `agents:manage_all`; `agents:view_all` reads; share grant; otherwise `ShareLacks` or `NotVisible`. Implement `Denied` → `ServiceError::Forbidden` with the messages of contracts/http-api.md, keeping today's wording for `NotVisible`. A share whose user does not exist grants nothing.
- [X] T008 Add the access matrix test to `core/access.rs`: every `AgentAction` × {system, owner, manage_all, view_all, Chat, Collaborator, Full, stranger, view_all+Full} × {feature limit held, missing}, checked against one literal expected table (SC-001)
- [X] T009 Add `Share { user_id, grants: BTreeSet<ShareGrant> }` and change `AgentConfig.shared_to` to `Vec<Share>` in `core/schema/agent.rs`, with a lenient deserializer that reads a bare string as a Chat share and skips unknown grant strings with a `tracing::warn!`. Add tests for the old form, the new form and the round trip. Follow the element type in `core/schema/commands.rs`. `vec![]` constructors elsewhere need no change.
- [X] T010 Re-implement `can_view_agent` as `may(.., Chat)`, `can_edit_agent` as `may(.., EditConfig)` and `can_show_platform_chats` as `may(.., ReadPlatformChats)` in `core/access.rs`, so every call site keeps compiling while the stories move them. Removed in T040.

**Checkpoint**: `cargo test -p vizier-core access` passes; the workspace builds.

---

## Phase 3: User Story 1 - An owner shares an agent with a chosen level (P1) 🎯 MVP

**Goal**: shares carry presets, and every agent surface honours the sharee's grants.

**Independent Test**: quickstart.md §3. Share one agent with three people, one per preset. Every action succeeds exactly as the preset table says, over both REST and the desktop dispatcher.

### Tests for User Story 1

- [X] T011 [P] [US1] Add a Chat sharee and a Full sharee fixture beside the three existing users in `crates/vizier-http/tests/conformance/` (fixture setup in `groups/mod.rs`)
- [X] T012 [P] [US1] Add a `sharing` dummyplug e2e test to `crates/vizier-core/tests/dummyplug_e2e.rs`: a Chat sharee's chat runs `write_memory` through the agent (grants don't restrict the agent's tools), and that sharee's direct memory read is refused

### Implementation for User Story 1

- [X] T013 [P] [US1] Split the single authorize in `core/service/memory.rs`: `list`, `query`, `graph`, `detail`, `related`, `list_bundles`, `export_bundle` and `history` → `ReadMemory`; `create`, `update`, `delete`, `delete_bundle`, `import_bundle` and `rollback` → `WriteMemory`. Make `authorize` take the action.
- [X] T014 [P] [US1] In `core/service/core.rs`: `get` and `history` → `ReadMemory`; `update` and `rollback` → `WriteMemory`
- [X] T015 [P] [US1] In `core/service/skills.rs`: `list_agent`, `get_agent` and `available` → `ReadMemory`; `create_agent`, `update_agent` and `delete_agent` → `WriteMemory`
- [X] T016 [P] [US1] In `core/service/tasks.rs`: `list`, `get`, `list_runs` and `run_history` → `ReadTasks`; `create`, `update` and `delete` → `ManageTasks`
- [X] T017 [P] [US1] Move trigger checks to `ReadTasks` / `ManageTasks` / `OpenPublicWebhook` in `core/service/triggers.rs` and `core/triggers/access.rs`. Delete `VIEW_ALL`, `VIEW_OWNED`, `MANAGE_ALL`, `MANAGE_OWNED`, `PUBLIC_WEBHOOKS_ALL` and `PUBLIC_WEBHOOKS_OWNED`. `CHOOSE_MODEL` becomes `OverrideModel`.
- [X] T018 [P] [US1] Move artifact checks to `ReadArtifacts` / `ManageArtifacts` in `core/service/artifacts.rs` and `core/artifacts/access.rs`, and delete the four `ALL`/`OWNED` constants
- [X] T019 [P] [US1] In `core/service/conversations.rs`: the three platform checks become one `may(.., ReadPlatformChats)`, and consultations stay `EditConfig`. WebUI conversations are unchanged.
- [X] T020 [P] [US1] Move conversation snapshot sharing to `ShareConversation` in `core/service/shares.rs`, delete `PERMISSION_ALL` and `PERMISSION_OWNED`, and update the role fixtures in its tests
- [X] T021 [US1] Move the agent document routes into core. Add `get_doc` / `update_doc` for the agent, identity and heartbeat documents to `core/service/agents.rs`: reads → `ReadMemory`, writes → `EditConfig`. Make `http/api/v1/agents/documents.rs` call them, and drop its `user_can_view_agent` checks. (The decision is made in core through `service::agents::authorize`; the file read and write stay in the handler.)
- [X] T022 [US1] Rewrite sharing in `core/service/agents.rs`:
  - `get_sharing` returns `shared_to` (ids) plus `shares` (`user_id`, `username`, `preset`, `grants`, `unavailable`).
  - `update_sharing` applies `add` (Chat), then `set` (`{user_id, preset}`), then `remove`, all under `ManageSharing`.
  - It refuses the owner, the caller, unknown users and unknown presets with `400`.
  - `UpdateSharingRequest` and `SharingResponse` change per contracts/http-api.md.
- [X] T023 [US1] Make `delete` in `core/service/users.rs` remove the deleted user's share from every agent; a failure is logged and does not block the delete
- [X] T024 [US1] Replace the `require(&principal, "model_override")` in `http/topic.rs` with a core call that decides `OverrideModel` for the conversation's agent, added to `core/service/topics.rs`
- [X] T025 [US1] Update the OpenAPI types of the sharing routes in `http/api/v1/agents/mod.rs`, and the response types in `webui/app/api/endpoints/agents.ts` (`getSharing`, `updateSharing` with `set`)
- [X] T026 [US1] Add a per-person preset menu to `design/src/components/ShareList/ShareList.tsx` as approved in T002, with a story covering each preset and the "not available" mark, in both themes (after T005)
- [X] T027 [US1] Use the new `ShareList` in the sharing tab of `webui/app/routes/agent-config.tsx`: show each person's preset, change it through `set`, and add new people at Chat
- [X] T028 [US1] Re-record the conformance baselines with `CONFORMANCE_RECORD=1 cargo test -p vizier-http --test conformance`, and review every diff in `target/038-baseline/conformance/` as an intended change

**Checkpoint**: quickstart.md §3 passes; a sharee's level is enforced on every surface.

---

## Phase 4: User Story 2 - Owners can do everything on their own agents (P1)

**Goal**: owners need no `owned_agents:*` permission. Feature limits cap everyone.

**Independent Test**: quickstart.md §2. A role with only `agents:create` can run every owner action except the feature-limited ones, which unlock as limits are added.

### Tests for User Story 2

- [X] T029 [P] [US2] Add owner tests to `core/access.rs`: an owner with no role permissions passes every non-limited action; each feature limit refuses the owner until held; removing a limit applies to the next call

### Implementation for User Story 2

- [X] T030 [P] [US2] Move secrets to `Secrets` in `core/secrets/access.rs`, delete `MANAGE_ALL` and `MANAGE_OWNED`, and update its tests
- [X] T031 [P] [US2] Move integrations management to `Integrations` in `core/integrations/access.rs` and `core/service/integrations.rs`. `manages_all()` becomes `may(.., Integrations)` with `agents:manage_all`. Seeing an integration stays at `Chat`.
- [X] T032 [P] [US2] Move custom functions management to `Functions` in `core/custom_tools/access.rs` and `core/service/custom_tools.rs`, and delete the constants
- [X] T033 [US2] In `core/service/agents.rs`, after T022: delete → `Delete` (replacing the inline `all_agents:delete` / `owned_agents:delete`); update and config reads → `EditConfig` / `ViewConfig`, with secrets only under `Secrets`; model choice → `OverrideModel` (replacing `require(&who, "model_override")`)
- [X] T034 [US2] Enforce `Shell` on the server. Today only the WebUI checks `agents:shell_config`. Creating or updating an agent whose shell configuration changes requires `may(.., Shell)`, in `core/service/agents.rs`.
- [X] T035 [P] [US2] Move the remaining view checks to `may(.., Chat)`: `core/apps/access.rs`, `core/consultations/access.rs`, `core/service/apps.rs`, `core/service/detached.rs`, `core/service/dream.rs`, `core/service/inbox.rs`, `core/service/overview.rs`, `core/service/link_targets.rs` and `core/service/topics.rs`
- [X] T036 [P] [US2] Replace the inline `all_agents:view` in `core/service/setup_state.rs` with `agents:view_all`, and update its test
- [X] T037 [US2] Delete `Caller::manages`, `Caller::views` and `can_edit_agent`. Keep `can_view_agent` only if callers outside core need a bool, as a one-line wrapper over `may`. Delete `user_can_edit_agent` and `user_can_show_platform_chats` from `http/api/v1/agents/mod.rs`. Rewrite the old `manages` tests in `core/access.rs` onto `may`.

**Checkpoint**: quickstart.md §2 and §4 pass; `grep -rn "all_agents:\|owned_agents:" crates/*/src` finds only the retired-name table and the migration.

---

## Phase 5: User Story 3 - An admin builds a role from a short list (P2)

**Goal**: the catalogue is 15 permissions, and old names are refused with their replacement.

**Independent Test**: quickstart.md §5, plus the Roles page shows the three groups.

- [X] T038 [US3] Set `AVAILABLE_PERMISSIONS` to the 15 strings in data-model.md order, and add `RETIRED_PERMISSIONS: &[(&str, Retired)]` (`Replaced(new)`, `Owning`, `Sharing`) in `core/storage/user.rs`. Update the tests there (the `workspaces:create` and `projects` assertions stay).
- [X] T039 [US3] Make `check_permissions` in `core/service/roles.rs` normalize: `agents:shell_config` → `agents:shell` (#82 alias); any other retired name → `400` with the contracts/http-api.md message; anything else unknown → `Invalid permission`. `create` and `update` store the normalized list. Rewrite the `model_override` alias and `share_conversations` tests to match.
- [X] T040 [US3] Remove the T010 wrappers that are no longer called in `core/access.rs`, and confirm `cargo clippy --workspace --all-targets` has no dead code
- [X] T041 [P] [US3] Rewrite `PERMISSION_GROUPS` in `webui/app/lib/permissions.ts` as Admin, Basics and Feature limits with the 15 entries and their labels, and update `webui/app/lib/permissions.test.ts`
- [X] T042 [US3] Update Settings › Roles in `webui/app/routes/settings-role.tsx` to the approved T003 mockup, reusing `PermissionRow` (after T005)
- [X] T043 [P] [US3] Change `PERMISSIONS.createAgent` to `agents:create` and `PERMISSIONS.shellConfig` to `agents:shell` in `webui/app/lib/access.ts`. Users: `webui/app/routes/integrations-addons.tsx`, `webui/app/screens/agents/NewAgentDialog.tsx`, and the rail and home screens that gate agent creation.

**Checkpoint**: the role editor lists 15 permissions; old names are refused as specified.

---

## Phase 6: User Story 4 - Existing installs keep working after the upgrade (P2)

**Goal**: roles are rewritten once at startup, and old shares read as Chat.

**Independent Test**: quickstart.md §1.

- [X] T044 [US4] Add `migrate_role_permissions_v1` to `core/dependencies.rs` with the marker `migration.role_permissions_v1`. It rewrites every role, the system role included, by the research R3 table, de-duplicated and in catalogue order. On error it logs with `tracing::error!`, leaves the marker unset, and startup continues. Call it beside `migrate_drop_workspaces`.
- [X] T045 [US4] Add a `role_permissions_tests` module in `core/dependencies.rs`: the quickstart §1 roles map as expected; a second run changes nothing; an injected storage failure leaves the marker unset and the next run succeeds
- [X] T046 [US4] Extend the T009 tests with a stored agent whose `shared_to` is `["u_bob"]`: `get_sharing` reports `preset: "chat"`, and the next save writes the new form

**Checkpoint**: an old workspace upgrades with owners and admins intact and sharees at Chat.

---

## Phase 7: User Story 5 - A sharee knows what they may do (P3)

**Goal**: agent responses carry the caller's level and actions. The UI reads them instead of re-deriving rules.

**Independent Test**: quickstart.md §6. A sharee at each preset sees their level, and no control outside it.

- [X] T047 [US5] Add `access_of(caller, agent) -> AgentAccess { level, actions }` to `core/access.rs`, with the level order of data-model.md, and tests
- [X] T048 [US5] Add `access: AgentAccess` to `AgentSummary` and the agent detail and saved responses in `core/service/agents.rs`, the OpenAPI types in `http/api/v1/agents/mod.rs`, and `webui/app/api/endpoints/agents.ts`
- [X] T049 [US5] Make every helper in `webui/app/lib/access.ts` (`canManageIntegrations`, `canManageSecrets`, `canManageFunctions`, `canViewArtifacts`, `canManageArtifacts`, `canViewTriggers`, `canManageTriggers`, …) read `agent.access.actions`, delete the mirrored role-string rules, and update `webui/app/lib/access.test.ts`
- [X] T050 [US5] Hide memory, CORE, skills, artifacts, tasks, triggers and settings controls by `access` in the agent screens (`webui/app/screens/shell/AgentSidebar.tsx`, `webui/app/routes/agent-config.tsx` and the memory, tasks and artifacts routes), and show the level badge and its description per the approved T004 mockup (after T005; any new component is built in `design/` with a story first)

**Checkpoint**: all five stories work on their own.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T051 [P] Describe the access rule (role, ownership, share; feature limits cap all; one `may`) in one paragraph in `docs/architecture/agents.md`, and point the `access.rs` mention in `docs/architecture/desktop.md` at it
- [X] T052 [P] Update the user docs: the visibility line in `docs/src/api-integration/rest-api.md`, the `shared_to` line in `docs/src/configuration/agents.md`, and the roles and sharing pages under `docs/src/` (the 15 permissions, presets, and what upgrading does to existing shares)
- [X] T053 Add three checklist entries to #82 for the lenient `shared_to` reader, `migrate_role_permissions_v1` and the `agents:shell_config` alias. Draft them and post only after the user says so.
- [X] T054 Lint hygiene (constitution): zero clippy warnings for the root workspace (`cargo clippy --workspace --all-targets`, on Linux/WSL) and for `app/`; no new token-lint findings; no spec or task ids or commented-out code in comments; format only lines written
- [X] T055 [P] Run `cargo test --workspace`, `cargo test -p vizier-core --no-default-features --features utoipa`, `just web-check`, and an `app/` build (it hosts core)
- [X] T056 End-to-end check with a `dummyplug` agent on a running binary (constitution e2e gate): walk quickstart.md §1–§6
- [X] T057 Manual verification (constitution: storage migrations): copy a real workspace with old roles and shares, `just run` against it, and confirm the role rewrite, Chat shares and owner and admin access in the WebUI (Run on a seeded workspace rewritten to the old format: old role names, a bare-id share, the migration marker cleared; checked over the API.)

---

## Dependencies & Execution Order

- **Setup (T001–T005)**: T002–T004 run in parallel with Phase 2. T005 gates every `design/` and `webui/` task (T026, T027, T042, T050).
- **Foundational (T006–T010)**: blocks every story. T006 → T007 → T008; T009 depends on T006; T010 depends on T007.
- **US1 (P1)** and **US2 (P1)**: both need Phase 2. They touch different files except `core/service/agents.rs` (T021, T022 in US1, then T033, T034 in US2) and `core/access.rs` tests (T029 after T008). T037 waits for every call-site task in US1 and US2.
- **US3 (P2)**: T038 → T039 can start after Phase 2. T040 waits for T037.
- **US4 (P2)**: T044 depends on T038 (the catalogue). T046 depends on T009 and T022.
- **US5 (P3)**: T047 depends on T007; T048 on T022; T049 on T048; T050 on T049 and T005.
- **Polish**: after the stories it covers.

### Parallel opportunities

- **Phase 1**: T002, T003 and T004 together, while T006–T010 run.
- **US1**: T013–T020 touch separate files and can all run together once Phase 2 is done. T011 and T012 run alongside them.
- **US2**: T030, T031, T032, T035 and T036 together.
- **US3**: T041 and T043 alongside T038–T039.
- **Across stories**: after Phase 2, US3's core tasks (T038, T039) and US4 (T044, T045) can proceed beside US1 and US2.

### Parallel example: User Story 1

```text
T013 memory.rs   T014 core.rs   T015 skills.rs   T016 tasks.rs
T017 triggers    T018 artifacts T019 conversations T020 shares.rs
(then T021 → T022 in service/agents.rs, sequentially)
```

## Implementation Strategy

### MVP (User Story 1)

Phase 1 mockups and Phase 2, then US1. A sharee's level is enforced everywhere and owners pick presets. Stop and validate with quickstart.md §3.

### Incremental delivery

1. Setup and Foundational → `may` exists, and old helpers delegate to it.
2. US1 → presets and enforcement (MVP).
3. US2 → owners free of `owned_agents:*`; old helpers and constants gone.
4. US3 → 15-permission catalogue and the Roles page.
5. US4 → upgrade migration (must land in the same release as US3, since the catalogue change orphans old role strings).
6. US5 → `access` field; the WebUI stops mirroring rules.
7. Polish → docs, #82 entries, lint, e2e, manual upgrade run.

US3 and US4 ship together: shipping the new catalogue without the migration would leave stored roles holding names that no check reads.
