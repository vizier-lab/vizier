# Tasks: Install-wide Integrations

**Input**: Design documents from `specs/084-install-integrations/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. SC-002, SC-004 and SC-006 are claims about *every* path, which only tests can hold, and the constitution requires the dummyplug steps in quickstart.md. Test names contain `install_integrations`, so the commands in quickstart.md select them.

**Organization**: by user story. Rn refers to a decision in research.md; like FR and task ids, it never goes into code comments.

**Paths**: `core/` stands for `crates/vizier-core/src/`, `http/` for `crates/vizier-http/`, `grpc/` for `crates/vizier-grpc/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5 from spec.md

## Already done on this branch

Two WebUI faults found while planning (R14) are fixed and have tests: a remote server's headers are sent (`a74f959b`), and "My shares" shows on wide screens (`4dff3964`).

---

## Phase 1: Setup

- [ ] T001 Build and test the untouched branch once (`just install`, `cargo test -p vizier-core integrations`, `just web-check`), so a later failure is known to be new. Check free space on C: first when building in WSL
- [X] T002 [P] Record in `docs/architecture/integrations.md` the two rules the rest is built on: `integrations/install.rs` is the only writer of switches and global servers, and whether an agent may *use* something is asked through `integrations/effective.rs`, never `list_agent_integrations`

---

## Phase 2: Foundational (blocking)

**Purpose**: storage, the permission, and the one answer to "what may this agent use". With nothing stored, every agent behaves exactly as before.

**⚠️ No user story starts before this phase is done.**

- [ ] T003 [P] Add `settings:integrations` to `AVAILABLE_PERMISSIONS` (after `settings:providers`) in `core/storage/user.rs` with its count test, and `perm::SETTINGS_INTEGRATIONS` in `core/access.rs`. Test that `migrate_users` in `core/dependencies.rs` gives it to the system role and to no other role (FR-001, FR-002)
- [ ] T004 [P] Add to `core/schema/integration.rs`: `IntegrationStatus::TurnedOff`, `EventAction::{Connected, Disconnected}` (parse, text, tests), and the types `GlobalServer`, `InstallEvent`, `InstallAction`, `InstallSubject` (data-model.md §1–5). Add the two actions' words to `core/notifications/text.rs`, and fix every exhaustive match the compiler reports
- [ ] T005 Create the four tables: in `init_integration_schema` in `core/storage/sqlite/mod.rs`, and as `core/storage/sql/postgres/migrations/0024_install_integrations.sql` registered in `core/storage/sql/postgres/migrate.rs`. Update the tests that name the newest migration
- [ ] T006 [P] Let `protect_integration_settings` and `decrypt_integration_settings` in `core/encryption/fields.rs` take the table name, pass `"integration"` from today's callers so stored values still decrypt (test it), and make `core/encryption/migrate.rs` also convert `global_mcp_server` (R8)
- [ ] T007 Declare `InstallIntegrationStorage` in `core/storage/install_integration.rs` (data-model.md §7), delegate it from `VizierStorage`, and add `IntegrationConflict::{NameInUse, NameInUseOnAgents { count }}` in `core/storage/integration.rs`
- [ ] T008 Implement it once over `Dialect` in `core/storage/sqlite/install_integration.rs`: every write to a switch or server takes `lock_key("install_integrations")` and adds its event in the same transaction; a write that changes nothing adds none. Tests: round trip, `seq` grows, no-op writes, secrets encrypted in the stored row and never in an event, cascade on deleting a server
- [ ] T009 In `core/storage/sqlite/integration.rs`: make `check_mcp_name` also look at the agent's connected global servers, on or off (R6), and delete an agent's connections in `delete_agent_integrations`. Tests for both
- [ ] T010 Write `core/integrations/effective.rs`: `InUse` and `in_use(deps, agent_id)` (data-model.md §6 and the tables in §8), with a connected server turned into an `Integration` of kind `mcp` that keeps the server's id. Unit-test every row of both tables. Point to it from the doc comment of `list_agent_integrations` (R3)
- [ ] T011 In `core/agents/agent/mod.rs`: build the integration layer from `in_use` in `build_integrations` and `refresh_integrations`, keep the revision it was built from, and add `current_tools()`: read the revision, refresh when it is newer, and when it cannot be read return tools without the integration layer while keeping the built one for the next turn (R4)
- [ ] T012 Use `current_tools()` at every start of work: `chat_turn`, `prompt`, `dream_turn` and `run_check` in `core/agents/agent/mod.rs`, `core/agents/agent/side_chat.rs`, and both `tool_snapshot` and `app_call_context` (one snapshot for both) used by `core/apps/functions.rs`. Leave `refresh_integrations`, `publish_tool_names` and `integration_status` on the loaded snapshot

**Checkpoint**: `cargo test -p vizier-core` passes, and no agent-visible behaviour changed.

---

## Phase 3: User Story 1 - I decide what agents on this install can use (P1)

**Goal**: switches for channels, addons and agents' own MCP servers, in Settings.

**Independent test**: two agents have Shell; turn it off; neither has it from its next turn; turn it on; both have it as before.

### Tests

- [ ] T013 [P] [US1] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add the Story 1 steps of quickstart.md §1: off and on again, the agent's own off kept, a turn already running, a lost `IntegrationChanged`, `mcp` off while a global server works (stored directly), and storage failing
- [ ] T014 [P] [US1] In the same style, add one test that turns an addon off and then starts every kind of work: chat, scheduled run, trigger run, monitor check, subagent, side chat, dream, and app function (with `subapp`) (SC-002)

### Engine

- [ ] T015 [US1] Create `core/integrations/install.rs` with `set_kind_on(deps, actor, kind, on)`: only `Actor::Person` holding `settings:integrations`, unknown kind is not found, save, then publish `IntegrationChanged` with the family, an empty `integration_id` and the agents that have the kind. Tests for who is refused (FR-019)
- [ ] T016 [US1] In `core/channels/connections.rs`: leave out kinds that are off in `reconcile`; when the switches cannot be read, keep running readers and start none; read the revision every 5 seconds in `watch` and reconcile when it changed (FR-011). Tests with a fake reader, with and without the event
- [ ] T017 [P] [US1] Use `in_use` in `core/metavizier/mod.rs` (`acting`), `core/apps/requirements.rs` (`facts`, servers included) and `core/usage/mod.rs` (place names), with a test in each
- [ ] T018 [P] [US1] Triggers of an addon that is off: refuse a new one in `core/service/triggers.rs` (`addon_present`), and in `core/triggers/mod.rs` (`accept`) take no event for a kind whose addon is not in use. The trigger stays active and works again when the addon is back (FR-008, FR-010). Tests with the `mail` test kind

### API

- [ ] T019 [US1] Create `core/service/install_integrations.rs` with `list_kinds`, `set_kind` and `list_events`, each refusing with `MissingPermission` first; agents by name with `can_open`, counted by R10 (contracts/http-api.md)
- [ ] T020 [US1] Serve them in `http/src/api/v1/install_integrations.rs` with the tag `install_integrations`, registered in `http/src/api/v1/mod.rs` and the OpenAPI document; regenerate the proto with `UPDATE_PROTO=1`; implement the rpcs in `grpc/src/services/install_integrations.rs` and add the operations to `GUARDED_OPERATIONS` in `grpc/src/auth.rs`
- [ ] T021 [US1] Add `http/tests/install_integrations.rs`: list, turn off and on, events, and refusal for a person without the permission and for their API key; add the group to `http/tests/conformance/`
- [ ] T022 [US1] Regenerate `webui/openapi.json` and `webui/app/api/schema.d.ts` (`just openapi`)

### Design and WebUI

- [X] T023 [P] [US1] In `design/src/components/SettingsNav/`: an Integrations group after Administration with Channels, Addons and MCP servers, behind `showIntegrations`; story and `Shell` story updated
- [X] T024 [P] [US1] Create `design/src/components/InstallSwitchRow/` (logo or letter, name, description, usage slot, switch, busy state), its own grid because the usage moves under the name on a phone, with stories for on, off, long text and phone width, matching the mockup in both themes
- [ ] T025 [US1] Show the group to people with the permission in `webui/app/layouts/AppShell.tsx`, `webui/app/layouts/SettingsLayout.tsx` (the phone list too) and `webui/app/screens/settings/SettingsSidebar.tsx`, with a test; describe the permission in `webui/app/lib/permissions.ts` as FR-005 says
- [ ] T026 [US1] Add `webui/app/api/endpoints/installIntegrations.ts` and `webui/app/lib/installIntegrations.ts` (the "3 agents" wording, and the question before turning off with at most three names), with tests
- [ ] T027 [US1] Build `webui/app/routes/settings-channels.tsx` and `settings-addons.tsx` with their routes: switch, question when in use, the switch going back when saving fails, loading, failed and empty states (FR-006, FR-013, FR-031)
- [ ] T028 [US1] Build `webui/app/routes/settings-mcp.tsx` with the "Agents can have their own servers" switch

**Checkpoint**: everything an install has can be turned off and on from Settings.

---

## Phase 4: User Story 3 - Nobody gets around a switch (P1)

**Goal**: every way to add, turn on or change what is off is refused. Done before Story 2, because a switch is not worth relying on without it.

**Independent test**: with Shell, Telegram and own servers off, try every way in; each is refused with `turned_off` and nothing is stored.

- [ ] T029 [P] [US3] Table-driven test in `core/integrations/service.rs`: each actor (person, on behalf, agent) × add, turn on, rename, change settings, turn off, remove, for an addon, a channel and an own server (SC-004)
- [ ] T030 [US3] Add `ServiceError::TurnedOff { name }` (`turned_off`) and refuse `KindChange::Extend` in `check_kind` in `core/integrations/service.rs` while the kind is off, or when the switches cannot be read. `Reduce` stays allowed
- [ ] T031 [US3] Map it to `409 turned_off` in `core/service/integrations.rs` (`refusal`), and add `turned_off` to `KindView`; regenerate proto and client types
- [ ] T032 [P] [US3] Leave kinds that are off out of `list_integration_kinds` in `core/agents/tools/self_integrations.rs` and `metavizier_list_options` in `core/agents/tools/metavizier/`, and say "is turned off for this install" in the refusals of their add and update tools (contracts/agent-tools.md)
- [ ] T033 [P] [US3] End-to-end refusals through `create_integration`, `update_integration` and the Metavizier tools in `crates/vizier-core/tests/dummyplug_e2e.rs`, and over HTTP and gRPC in `http/tests/install_integrations.rs` and `grpc/tests/` (quickstart.md §3)

**Checkpoint**: Stories 1 and 3 together are the first version worth using.

---

## Phase 5: User Story 2 - I set up an MCP server once for many agents (P1)

**Goal**: global servers an administrator sets up and agents connect to, without anyone else seeing the address or key.

**Independent test**: an administrator adds a server; another person connects their agent; it calls a tool; no page or response shows that person the address or key.

### Tests

- [ ] T034 [P] [US2] Add quickstart.md §2 to `crates/vizier-core/tests/dummyplug_e2e.rs` with the existing local and remote MCP test servers: connect, two agents with separate connections, address changed with the header kept, off and on, delete
- [ ] T035 [P] [US2] Leak test: a remote server that is down and has its key in the URL, and a local one that cannot start. As someone without the permission, read every route, tool reply, failed call and captured log line, and find none of the address, command, arguments, headers or variables (SC-006)

### Engine

- [ ] T036 [P] [US2] In `core/agents/mcp/mod.rs`: a constructor for shared servers that keeps only a fixed reason (contracts/agent-tools.md lists the five) for `status()`, failed calls and the log. Own servers keep their messages (R7). Unit-test each reason
- [ ] T037 [US2] Use it for global servers: carry on the in-memory `Integration`, or in the context given to `McpKind::contribute` in `core/integrations/kinds/mcp.rs`, that the server is shared, and include it in the fingerprint that `IntegrationTools::build` reuses connections by
- [ ] T038 [US2] In `core/integrations/install.rs`: `create_server`, `update_server`, `delete_server` (with `confirm`), validated, masked and merged through `McpKind`; description trimmed and at most 200 characters; names checked against connected agents; publish to every connected agent
- [ ] T039 [US2] In `core/integrations/service.rs`: `set_connection(deps, actor, agent, server, on)`, needing to manage the agent's integrations or the `mcp` grant, refusing a server that is off or a taken name, recording on the agent and notifying as other integration changes do; disconnecting always works. Tests per actor (FR-017, FR-018, FR-033)
- [ ] T040 [US2] Make `integration_status` in `core/agents/agent/mod.rs` and `agent_statuses` in `core/integrations/service.rs` cover connected global servers

### API and agent tools

- [ ] T041 [US2] Add the global server operations to `core/service/install_integrations.rs` and an agent's `list_global_servers` and `set_global_server` to `core/service/integrations.rs`, with a view type that has no field for an address or setting
- [ ] T042 [US2] Serve them in `http/src/api/v1/install_integrations.rs` and `http/src/api/v1/agents/global_servers.rs`; regenerate proto and client types; rpcs in `grpc/src/services/install_integrations.rs` and `agent_integrations.rs`, guarded operations in `grpc/src/auth.rs`
- [ ] T043 [US2] Extend `http/tests/install_integrations.rs` and the conformance group: every code in contracts/http-api.md, masked secrets for administrators, what a viewer of an agent sees
- [ ] T044 [US2] Add `connect_global_server` to `core/agents/tools/self_integrations.rs` and `metavizier_connect_global_server` to `core/agents/tools/metavizier/integrations.rs`, and `global_servers` to both list tools. Register them, extend `every_tool_is_in_its_category` in `core/agents/tools/mod.rs` and the name lists in `core/utils/mod.rs`, and keep them out of `DREAM_TOOL_NAMES`. End-to-end test of both, and of the grant being taken away

### Design and WebUI

- [ ] T045 [P] [US2] In `design/src/components/ServerRow/`: allow a row without an address, with a description and with no transport shown; stories
- [ ] T046 [US2] Move `ServerForm` and `serverSettings`, with their test, from `webui/app/routes/integrations-mcp.tsx` to `webui/app/screens/integrations/ServerForm.tsx`, and add the optional description and notes: shared account, one copy per agent for a local server, and what renaming does when it is in use (FR-025)
- [ ] T047 [US2] Global servers on `webui/app/routes/settings-mcp.tsx`: list, add, edit in the side panel, switch, delete with the question and its count, empty state
- [ ] T048 [US2] A Global servers section on `webui/app/routes/integrations-mcp.tsx`: name, description, state and tools, a switch to connect, and "name already in use" instead of it (FR-029); show the two new actions in `webui/app/screens/integrations/ActivityCard.tsx`

**Checkpoint**: all four original requests work.

---

## Phase 6: User Story 4 - I understand why my agent lost something (P2)

**Goal**: an agent's pages say an administrator turned it off.

**Independent test**: turn off a channel, an addon, a global server and own servers, and read the agent's pages as owner and as administrator.

- [ ] T049 [US4] Return `turned_off` from `agent_status` in `core/integrations/mod.rs`, above the agent's own `disabled`, including while the agent is not running; tests for the four combinations in data-model.md §8
- [ ] T050 [P] [US4] Add the `turned-off` state ("Turned off by an admin") to `design/src/components/Status/`, and use it in `ServerRow` and the addon and channel cards, with remove or disconnect as the only action; stories
- [ ] T051 [US4] Map the state in `webui/app/lib/integrations.ts` with tests, and show it on `webui/app/routes/integrations-{channels,addons,mcp}.tsx`, with a link to the switch for people with the permission. With own servers off, the MCP page says only global servers are allowed
- [ ] T052 [US4] Leave kinds that are off out of what can be added: `offeredAddons` in `webui/app/lib/access.ts`, `webui/app/lib/agentDraft.ts`, `webui/app/lib/guidedAbilities.ts` and `webui/app/screens/agents/NewAgent.tsx`, with tests. An agent created while Shell or HTTP is off is created without it

---

## Phase 7: User Story 5 - I find my way with many addons and many agents (P2)

**Goal**: search, filters and the list behind each count.

**Independent test**: with 27 addons and 40 agents, find one by a word of its description, list its agents, and open one.

- [ ] T053 [P] [US5] Create `design/src/components/UsagePopover/`: the count button and its list, agents without a link where the person cannot open them, a scroll for long lists, closing as the repository's dismissal rule says; stories with 0, 1 and 100 agents and at phone width
- [ ] T054 [US5] Use it on the three Settings pages (FR-027)
- [ ] T055 [US5] Search and the filters All, In use and Off with counts on `webui/app/routes/settings-addons.tsx`, with the logic in `webui/app/lib/installIntegrations.ts`: a changed row stays until the filter or search changes. Tests with 50 addons and 100 agents (FR-028, SC-008)

---

## Phase 8: Polish and checks

- [ ] T056 [P] User docs: new `docs/src/configuration/install-integrations.md` in `docs/src/SUMMARY.md`; `mcp.md`, `channels.md`, `agents.md`, `metavizier-addon.md` and `docs/src/api-integration/rest-api.md`. Include: turn things off only when every node of a cluster is upgraded; the permission shows agents' names and allows commands through local servers; an agent with a shell may see a local server's command
- [ ] T057 [P] Architecture notes: `docs/architecture/{integrations,storage,webui,triggers}.md`, and one line under "Rules that are easy to break" in `CLAUDE.md`
- [ ] T058 Run the `app/` workspace's clippy and tests, and check on the desktop that turning the Web browser addon off takes the browser tools away from the next turn. Leave `browser_agent_ids` in `app/src-tauri/src/engine.rs` as it is: it lists agents that have the addon, on or off, on purpose
- [ ] T059 Run `cargo clippy --workspace --all-targets` and `cargo test --workspace` in Linux or WSL, the PostgreSQL storage tests, `vizier storage migrate` with the new tables filled, and `just web-check` with no new token findings
- [ ] T060 Do quickstart.md by hand (§4, §5 and §6): both themes at 1280, 1000 and 375 px, keyboard only, the upgrade from 0.18.1, SQLite, PostgreSQL and a two-node cluster. Write down what was run and what was not
- [ ] T061 Compare the built pages with `design/mockups/settings-integrations.html`, and fix the differences or change the mockup

---

## Dependencies

```text
Setup → Foundational → US1 → US3 → US2 → US4 → US5 → Polish
```

- **US1** needs only the foundation.
- **US3** needs the switches of US1 (T015).
- **US2** needs the foundation, and T019–T020 for its API files and T028 for its page.
- **US4** needs US1; its global server part needs US2.
- **US5** needs the pages of US1; T054 also touches the page of US2.

Within a story: tests first where they can fail, then engine, API, design, WebUI. Tasks that regenerate the proto and client types (T020, T022, T031, T042) run one at a time.

## Coverage

| Requirement | Tasks |
|---|---|
| FR-001 | T003, T019 |
| FR-002 | T003 |
| FR-003 | T019, T021, T025 |
| FR-004 | T019, T021 |
| FR-005 | T025 |
| FR-006 | T019, T027, T028 |
| FR-007 | T010, T013 |
| FR-008 | T010, T012, T016, T018 |
| FR-009 | T010, T013 |
| FR-010 | T013, T018 |
| FR-011 | T011, T012, T016 |
| FR-012 | T029, T030, T032, T033 |
| FR-013 | T026, T027 |
| FR-014 | T038, T042, T047 |
| FR-015 | T008, T038 |
| FR-016 | T034, T038 |
| FR-017 | T039, T042 |
| FR-018 | T039, T044 |
| FR-019 | T015, T021, T038 |
| FR-020 | T034, T037 |
| FR-021 | T034, T037 |
| FR-022 | T009, T038, T039 |
| FR-023 | T006, T038, T043 |
| FR-024 | T035, T036, T041 |
| FR-025 | T046 |
| FR-026 | T023, T025 |
| FR-027 | T027, T053, T054 |
| FR-028 | T055 |
| FR-029 | T048 |
| FR-030 | T049, T050, T051, T052 |
| FR-031 | T027, T047, T060 |
| FR-032 | T008, T019 |
| FR-033 | T039, T048 |
| SC-001 | T027, T060 |
| SC-002 | T012, T014 |
| SC-003 | T013 |
| SC-004 | T029, T033 |
| SC-005 | T048, T060 |
| SC-006 | T035 |
| SC-007 | T013, T060 |
| SC-008 | T055 |
| SC-009 | T051, T060 |

## Parallel examples

- **Foundational**: T003, T004 and T006 together; then T005, T007 and T008 in order.
- **US1**: T017 and T018 beside T016; the design parts T023 and T024 beside all of the engine work.
- **US3**: T032 and T033 after T030.
- **US2**: T036 and T045 at once; T046 as soon as the branch is free of other changes to `integrations-mcp.tsx`.
- **US4 and US5**: T050 and T053 together.

## Implementation strategy

1. **First version**: phases 1 to 4 (T001–T033). Switches that hold, in Settings. Check it by hand before going on.
2. **Global servers**: phase 5.
3. **Clarity and scale**: phases 6 and 7.
4. **One pull request** for everything, with the two fixes already on the branch. Each phase ends in a state that builds and passes, with a conventional commit per task or small group.
