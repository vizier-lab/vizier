# Tasks: Export and import, item by item

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

Paths are from the repository root. `core/` = `crates/vizier-core/src/`, `http/` = `crates/vizier-http/src/`, `app/` = `app/src-tauri/src/`, `ds/` = `design/src/components/`, `ui/` = `webui/app/`.

Rules for every task: `CLAUDE.md` applies (never `cargo fmt` the workspace, clippy at zero in both workspaces, no spec or task ids in comments, only `ui/api/transport/` talks to the network, "Connections" and never "integration" in words people see). Every new `ds/` component has a story in both themes and is exported from `design/src/index.ts`.

**[M]** marks a task that waits for the maintainer. No page is built before its mockup is approved; core, HTTP and transport work doesn't wait.

Tests are included because the plan asks for them: what leaves in a file, and an import that leaves nothing behind, must be proven.

## Phase 1: Setup and mockups

**Purpose**: Settle the look, and keep files from before this feature to test against.

- [X] T001 [M] Get the export mockup approved (`specs/093-export-import-polish/mockup/export.html`); note the answer and any change in `specs/093-export-import-polish/plan.md`
- [X] T002 [P] Redraw import in the export page's look, dark and light, in `specs/093-export-import-polish/mockup/import.html`, replacing `import-draft.html`: Upload (sending, checking, failed, no file, size only on the desktop), Choose, Set up (key only; all fields; MCP), Review, creating; update the links in `spec.md` and `plan.md`
- [X] T003 [M] Get T002 approved; note it in `specs/093-export-import-polish/plan.md`
- [X] T004 [P] Before any core change, export a Vizierfile and a small `.vz` with this version from an agent with Brave Search, a local MCP server, an HTTP MCP server and a channel, using made-up keys and settings, into `crates/vizier-core/tests/fixtures/agent_file/`

---

## Phase 2: Foundational

**Purpose**: The choice type and the transport that the stories stand on.

- [X] T005 In `core/agent_file/mod.rs` add `Pick` (everything, nothing, these ids; reads and writes as a boolean or a list; repeated ids count once) and change `ExportChoice` to `parts`, `settings: Option<bool>`, `integrations`, `schedules`, `triggers`, with the defaults of `data-model.md`; unit tests for booleans, lists and an old command's JSON
- [X] T006 In `core/agent_file/mod.rs` decide the file type in one function (chosen parts, settings, number of connections in the file) and use it in `file_name`; unit test over the table in `data-model.md`
- [X] T007 Update the callers so behavior stays the same: `core/service/agent_file.rs` (`export_choice`, `export`, `export_unpacked`), `core/agent_file/export.rs`, `crates/vizier/src/cli/agent_file.rs`, and the tests that build an `ExportChoice`
- [X] T008 [P] Give `saveFile` an optional JSON body (a body makes it a `POST`) in `ui/api/transport/common.ts` and `ui/api/transport/http.ts`; test the request, and that a refusal is thrown and not saved, in `ui/api/transport/transport.test.ts`
- [X] T009 [P] Do the same on the desktop: a way to read bytes from a `POST` in `app/backend/{mod,embedded,remote}.rs`, a body for `save_file` in `app/desktop.rs` and `app/shell.rs`, and `ui/api/transport/tauri.ts`; tests for the engine and a server account in `app/src-tauri/tests/smoke.rs` and `app/backend/remote.rs`

**Checkpoint**: everything behaves as before, and `cargo test --workspace` passes.

---

## Phase 3: User Story 1 - Pick exactly what to export (P1)

**Goal**: A page with four steps where each connection, schedule and trigger is picked.

**Independent test**: Quickstart 1 (steps 2, 4, 5) and 3: the file holds the picked items and nothing of the others.

### Tests

- [X] T010 [P] [US1] In `crates/vizier-core/tests/agent_file_export.rs` (new): picks of each group land in the file and the rest don't; on or off is kept; two connections with one name are told apart; a missing id is refused with every missing item named; a caller without the right gets no items in the summary
- [X] T011 [P] [US1] In `crates/vizier-http/tests/agent_file.rs` and `crates/vizier-http/tests/conformance/groups/agent_file.rs`: `POST` export with picks, `{}`, 400, 403, 404 and 409 `export_items_gone`, the same over HTTP and gRPC

### Core and HTTP

- [X] T012 [US1] Apply the picks in `core/agent_file/export.rs`, checking for missing ids in the same read that builds the file, and return the missing items as a typed error
- [X] T013 [US1] Add `ExportItem`, the three item lists and `definition_bytes` to `ExportSummary` in `core/agent_file/mod.rs`, filled in `core/service/agent_file.rs` (order and `detail` as in `data-model.md`; no settings)
- [X] T014 [US1] Answer a missing item as 409 `export_items_gone` with `data.items` in `core/service/agent_file.rs`
- [X] T015 [US1] Add `POST /agents/{agent_id}/export` (`agent_export_selected`) in `http/api/v1/agents/agent_file.rs`, its route in `http/api/v1/agents/mod.rs` and the OpenAPI list, sharing the streaming answer with the `GET`
- [X] T016 [US1] Raise `API_VERSION` one minor in `http/lib.rs`, run `just api-lock`, regenerate the proto (`UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`), serve the operation in `crates/vizier-grpc/src/services/agents.rs`, and regenerate `ui/api/schema.d.ts`

### Page (after T001)

- [X] T017 [P] [US1] Build `ds/PickSection/`: a settings section of rows, each with a switch, a detail and a disabled reason
- [X] T018 [P] [US1] Build `ds/StepBar/` on `ActionBar`: a line at the start (text, progress or an error), Cancel or Back, and Continue or the last action
- [X] T019 [P] [US1] Write `ui/lib/exportChoice.ts` with tests: starting choice, toggles, drop items that are gone, never include items that appeared later, and the request body
- [X] T020 [US1] Update `ui/api/endpoints/agentFile.ts`: the new summary fields, and an export that posts the choice through `saveFile`
- [X] T021 [US1] Build `ui/routes/agent-export.tsx`, its route in `ui/routes.ts`, and the steps in `ui/screens/agents/export/{MemoryStep,ConnectionsStep,AutomationStep,ReviewStep}.tsx`: steps as `FilterTabs` with `?step=`, choices kept between them, empty groups hidden, a one-line message for an empty step, the chat history reason and the note on other people's words, Review rows that open their step
- [X] T022 [US1] In `ui/routes/agent-export.tsx`: working state while packing, Export not pressable twice, choices kept on failure, gone items named and removed, leaving the page doesn't stop the export, and the refusal for someone who may not export
- [X] T023 [US1] Make Config's button open the page in `ui/routes/agent-config.tsx`, point the `export-agent` action there in `ui/layouts/useAppActions.ts`, and remove `ds/ExportDialog/` and its export

**Checkpoint**: a person can export exactly what they pick.

---

## Phase 4: User Story 2 - See how far an import has got (P1)

**Goal**: The import page opens at once and shows sending, then checking.

**Independent test**: Quickstart 4 with a 90 MB file on a slowed network. Needs nothing from story 1.

### Tests

- [X] T024 [P] [US2] In `ui/api/transport/transport.test.ts`: progress events, cancel as an `AbortError`, a refusal's envelope, a lost connection, a 401; ban `XMLHttpRequest` outside the transport in `ui/api/transport/boundary.test.ts`
- [X] T025 [P] [US2] In `ui/lib/importDraft.test.ts`: each move in the state diagram of `data-model.md`, try again with the same file, and a second file replacing the first while its answer is still on the way

### Implementation

- [X] T026 [US2] Add `{ onProgress, signal }` to `upload` in `ui/api/transport/common.ts`, with `XMLHttpRequest` in `ui/api/transport/http.ts`; in `ui/api/transport/tauri.ts` accept both, report no progress, and stop waiting on cancel
- [X] T027 [US2] Pass them through `ui/api/client.ts` and `inspectImport` and `importAgent` in `ui/api/endpoints/agentFile.ts`
- [X] T028 [US2] Turn the held import in `ui/lib/importDraft.ts` into a store with the file, its stage, bytes sent, the plan and a number that changes with each file
- [X] T029 [P] [US2] After T003, build `ds/FileProgress/` on `ProgressBar`: sending with percentage and amounts, sending with size only, checking, failed with Try again and Choose another; one announcement per stage
- [X] T030 [US2] Build `ui/routes/agent-import.tsx` with its route `/agents/import` in `ui/routes.ts` and `ui/screens/agents/import/UploadStep.tsx`: cancel, retry, another file, and a button to pick one when the page has none. Until T054, a ready file goes on to `/agents/new?import=1`
- [X] T031 [US2] Make `ui/screens/agents/openImport.ts` hold the file and open the page at once, for the rail, search and files opened with the desktop app (`ui/screens/shell/ShellRail.tsx`, `ui/screens/search/Omnisearch.tsx`, `ui/root.tsx`); update `openImport.test.ts`
- [X] T032 [US2] Show sending and then "Creating…" while the agent is created, through `ui/lib/createAgent.ts`

**Checkpoint**: no import looks frozen, on the web or in the desktop app.

---

## Phase 5: User Story 3 - Keep connection settings out of the Vizierfile (P1)

**Goal**: A Vizierfile names connections only; a `.vz` carries ordinary settings when asked to.

**Independent test**: Quickstart 2, step 2, and the marker tests.

**Release rule**: ship this phase together with story 6. Until then the import page can't ask properly for a connection's ordinary fields.

### Tests

- [X] T033 [P] [US3] In `crates/vizier-core/tests/agent_file_secrets.rs`: for every kind, a marker in each ordinary and each secret field and in map names; none in a Vizierfile or in a `.vz` without settings, no secret in any file
- [X] T034 [P] [US3] In `crates/vizier-core/tests/agent_file_import.rs`: ordinary settings satisfy a requirement; an HTTP MCP server is set up from a bare requirement; a missing field and a refused value are 422 on their field and stage nothing; the files of T004 still import

### Implementation

- [X] T035 [US3] In `core/agent_file/export.rs` write a connection without settings as `settings: {}` with the kind's required, not generated, field names in `needs`; follow `settings`, or the file type when it isn't said
- [X] T036 [US3] In `core/agent_file/inspect.rs` work out what a connection still misses from the settings it would be created with (research R8), and use it for the plan
- [X] T037 [US3] In `decide()` in `core/service/agent_file.rs` check the final settings the same way, then with the kind's `validate`, before anything is staged
- [X] T038 [US3] Let `--integration NAME.PATH=VALUE` set any field of the kind, converted to its type and refused by name when it doesn't fit: conversion in `core/service/agent_file.rs`, help text for it and for `--no-parts` in `crates/vizier/src/cli/agent_file.rs`, with tests
- [X] T039 [US3] After T021, add "Include their settings" to `ui/screens/agents/export/ConnectionsStep.tsx`: keys stay here, the note to check arguments and addresses when an MCP server is included, and off and fixed when no connection is

**Checkpoint**: 0 markers in any Vizierfile.

---

## Phase 6: User Story 4 - Know which file will be saved (P2)

**Goal**: Every step names the file and its approximate size; nobody is asked for a type.

**Independent test**: Quickstart 2: change one choice at a time and compare the bar with the saved file.

- [X] T040 [P] [US4] Keep the file type table once as data in `crates/vizier-core/tests/fixtures/agent_file/file-type.json`, and test core (T006) and `ui/lib/exportChoice.test.ts` against it
- [X] T041 [US4] Add the file name and size estimate (chosen parts plus `definition_bytes`) to `ui/lib/exportChoice.ts`, replacing `exportFileName` in `ui/api/endpoints/agentFile.ts`
- [X] T042 [US4] Show them in the bar on every step in `ui/routes/agent-export.tsx`, announced politely when the type changes

**Checkpoint**: the name on the page is the name that is saved.

---

## Phase 7: User Story 5 - Work with an agent that has a lot (P2)

**Goal**: A long group is one row that opens a searchable list.

**Independent test**: Quickstart 1, step 3, with 64 schedules.

- [X] T043 [US5] Add the one-row form to `ds/PickSection/`: count, a few names, how many are included, opens the list
- [X] T044 [P] [US5] In `ui/lib/exportChoice.ts` add include or leave out all matching a search, with tests that others don't change
- [X] T045 [US5] Build `ui/screens/agents/export/GroupList.tsx` with `useListView`, `FindBar`, `Pagination` and "Include all" in the page's box; written over plain items so import can use it; Back returns to the step
- [X] T046 [US5] Use both in `ConnectionsStep.tsx` and `AutomationStep.tsx` in `ui/screens/agents/export/` for groups over 12, and check the length of each step with 100 of each on a 1280 × 800 window

**Checkpoint**: no step is longer than two screens.

---

## Phase 8: User Story 6 - Get only the questions that matter on import (P2)

**Goal**: Choose, Set up and Review after Upload.

**Independent test**: Quickstart 5 with a `.vz` and a Vizierfile of one agent.

### Tests

- [X] T047 [P] [US6] In `ui/lib/importDraft.test.ts`: what Set up lists for a `.vz`, a Vizierfile, items left out and nothing missing; settings and keys sent in the right place; which step may open; a server refusal mapped to its step and row

### Implementation

- [X] T048 [P] [US6] Let an option of `ds/FilterTabs/` (and `ds/Segment/`) be disabled, with a story
- [X] T049 [US6] In `ui/lib/importDraft.ts` add what is kept, the Set up list, step gating and the mapping to `ImportChoices`
- [X] T050 [US6] Build `ui/screens/agents/import/ChooseStep.tsx` with `PickSection` and `GroupList`: the file's facts, the newer-version note, what can't come and why, and every part and item
- [X] T051 [US6] Take the fields out of `ui/screens/integrations/AddonForm.tsx` so T052 can use them without its save button, with no change to the Addons page
- [X] T052 [US6] Build `ui/screens/agents/import/SetupStep.tsx`: the model, connections and secrets that miss something, fields open in place (`ServerForm` for MCP, the addon form's fields for the rest), ready ones folded into one row; skipped when empty
- [X] T053 [US6] Build `ui/screens/agents/import/ReviewStep.tsx` from `AgentSettings`, with Create agent, a refusal that opens the right step and row, and everything kept as entered
- [X] T054 [US6] Join the steps in `ui/routes/agent-import.tsx` (tabs, `StepBar`, the question before leaving, asked only when the path changes) and end the hand-over to `/agents/new?import=1`
- [X] T055 [US6] Remove import mode from `ui/routes/agent-new.tsx` and `ui/screens/agents/settings/AgentSettings.tsx`, and remove `ui/screens/agents/ImportSections.tsx`, its test and `ds/ImportFileSection/`; Custom's own tests still pass

**Checkpoint**: a Vizierfile and a `.vz` of one agent both import, each asking only for what it lacks.

---

## Phase 9: User Story 7 - Reach Export from the agent's menu (P3)

**Goal**: Export directly above Config.

**Independent test**: Quickstart 1, steps 1 and 6.

- [X] T056 [US7] Add `export` between Secrets and Config in `MENU_GROUPS` and `MenuPage` in `ds/Shell/ContextSidebar.tsx`, and update the stories of `AgentMenu` and `RailAgentMenu`
- [X] T057 [US7] Open the page from both menus and hide Export from people who may not export, in `ui/screens/shell/AgentSidebar.tsx`, `ui/screens/shell/ShellRail.tsx` and `ui/routes/agent-details.tsx`

---

## Phase 10: Polish and final checks

- [X] T058 [P] In `crates/vizier-core/tests/dummyplug_e2e.rs`: an agent exported by picks answers on another install, with those items and no others
- [X] T059 [P] Update `docs/architecture/agents.md` (picks, bare requirements, what a connection misses) and `docs/feature-map.md` (the two pages, the menu)
- [X] T060 [P] Rewrite `docs/src/getting-started/moving-an-agent.md` for the new pages and the command line, saying "connections"
- [X] T061 [P] Record steps as tabs and collapsed groups in `DESIGN.md`
- [X] T062 [P] Add a line to `specs/087-agent-export-import/spec.md` pointing to what this spec replaces
- [ ] T063 Go through both pages with the keyboard and a screen reader, in both themes, at phone width and at 1280 × 800; fix what is wrong in `ui/screens/agents/{export,import}/` (partly: see what was checked in quickstart.md)
- [X] T064 Run `cargo test --workspace`, clippy in both workspaces, `cargo test -p vizier-core --no-default-features --features addon-searxng`, the tests in `app/`, `just web-check` and `just test-scripts`
- [ ] T065 Run all of `specs/093-export-import-polish/quickstart.md` in a browser and in the desktop app on macOS, and record what was and wasn't checked in it (partly: see what was checked in quickstart.md)
- [X] T066 [M] Say in the pull request, and in `docs/src/getting-started/moving-an-agent.md`, that an updated desktop app needs servers with the new API version, and that a Vizierfile no longer carries connection settings

---

## Dependencies

```text
Setup ──▶ Foundational ──┬─▶ US1 ──┬─▶ US4
                         │         ├─▶ US5 ──┐
                         │         └─▶ US7   │
                         ├─▶ US2 ────────────┼─▶ US6
                         └─▶ US3 (core) ─────┘
```

- **T004 comes before any core change.** After T035, this version's files can't be made again.
- **US1** is needed by US4, US5 and US7, and by T039.
- **US2** needs only T003 for its page. Its transport and store can start at once.
- **US3**'s core tasks need only Phase 2. T035, T036 and T037 land together.
- **US6** needs US2, US3, and `PickSection`, `StepBar` and `GroupList` from US1 and US5.

## Parallel examples

- **At the start**: T002 and T004, while T001 waits for an answer.
- **Foundational**: T008 and T009 beside T005 to T007.
- **US1**: T017, T018 and T019 beside T012 to T016.
- **US2**: T024, T025 and T029.
- **US3**: T033 and T034. All of its core work can run beside US2.
- **US4, US5, US7**: beside each other once US1 is done; US4 and US5 both edit `exportChoice.ts`.
- **Polish**: the four documents and T058.

## Implementation strategy

1. **First delivery**: Phases 1 to 3. Picking items is the main request, and it works with today's files and import.
2. **Then US2**, which can also go first if the import mockup is approved sooner.
3. **Then US3 and US6 together**, by the release rule in Phase 5. US5 comes before US6.
4. **US4 and US7** are small and fit anywhere after US1.
5. Stop at each checkpoint and run that story's quickstart steps before going on.
