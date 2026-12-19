---

description: "Tasks for export and import of agents"
---

# Tasks: Export and Import Agents

**Input**: Design documents from `specs/087-agent-export-import/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The plan asks for some tests:

- a test that no secret marker reaches any exported file, for every integration kind;
- purge tests for each way an import can fail;
- dummyplug end-to-end cases, as the constitution requires.

Each appears in the story it proves. No other tests are listed.

**Organization**: Tasks are grouped by user story. The UI pieces are built in `design/` (with a story) before `webui/` uses them, as the constitution requires. Components sit in their own folder per the existing layout (`design/src/components/<Name>/`). The plan's tree said `Agents/`, but this layout matches what `design/` already does.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story from spec.md (US1–US9)

## Paths

- Core: `crates/vizier-core/src/`
- HTTP: `crates/vizier-http/src/api/v1/agents/`
- CLI: `crates/vizier/src/cli/`, and the command server in `crates/vizier/src/command/mod.rs`
- Core tests: `crates/vizier-core/tests/`
- Design: `design/src/components/`
- WebUI: `webui/app/`
- Desktop: `app/src-tauri/`

---

## Phase 1: Setup

**Purpose**: The module skeleton and the branch in every repository.

- [X] T001 Run `just checkout 087-agent-export-import` so the `landing` and `dummyplug` submodules have the branch too
- [X] T002 Create the module `crates/vizier-core/src/agent_file/mod.rs` with empty submodules `vizierfile.rs`, `manifest.rs`, `archive.rs`, `strip.rs`, `export.rs`, `inspect.rs` and `import.rs`, and register it in `crates/vizier-core/src/lib.rs`
- [X] T003 [P] Create `crates/vizier-core/src/service/agent_file.rs` (empty entry points) and register it in `crates/vizier-core/src/service/mod.rs`

---

## Phase 2: Foundational (blocking)

**Purpose**: The file format, read and written as bytes, with no access logic (contracts/file-format.md). Every story depends on it.

- [X] T004 Define `Part` (`memories|journal|artifacts|history`, lowercase serde), `ExportRequest`, `ExportSummary`, `ImportPlan`, `ImportChoices`, `LeftOut` and its reasons, and `RequirementState`, as data-model.md gives them, with accurate `///` docs and `utoipa` derives behind the `utoipa` feature, in `crates/vizier-core/src/agent_file/mod.rs`
- [X] T005 Define `Vizierfile`, `AgentDefinition`, `SkillDefinition`, `FunctionDefinition`, `Requirements`, `IntegrationRequirement`, `SecretRequirement`, `ScheduleDefinition` and `TriggerDefinition`, as data-model.md gives them, in `crates/vizier-core/src/agent_file/vizierfile.rs`:
  - YAML writing with keys in contract order and block scalars for text with line breaks.
  - Lenient reading that collects the dotted path of every unknown key.
  - Refuse a missing or higher `format` (`FORMAT = 1`), a missing `agent.id` or `agent.name`, and duplicate requirement names.
- [X] T006 [P] Define `Manifest` (format, `vizier_version`, `written_at` through `time::stored`, `agent_name`, parts with `{count, bytes}`, and a SHA-256 hex per file) in `crates/vizier-core/src/agent_file/manifest.rs`
- [X] T007 Implement the archive reader and writer in `crates/vizier-core/src/agent_file/archive.rs`:
  - The writer streams zip entries (deflate) with `/` names and builds the manifest's checksums while writing. The manifest is written last.
  - An unpacked-folder writer writes the same tree.
  - One reader handles a zip file, a folder, or a lone Vizierfile:
    - It refuses absolute, `..`, `\`, drive-letter and symlink entries.
    - It enforces the limits: 100,000 entries, 2 GiB per entry, 8 GiB in total, and a 200× ratio per entry.
    - It checks every checksum and part count as a stream, without unpacking to disk.
    - A folder with no `manifest.json` skips the checksums.
    - Errors are typed as `not_vizier`, `damaged` (naming the entry), `newer_format` and `unsafe_path`.
- [X] T008 [P] Implement `strip_secrets(kind, settings) -> (settings, needs)` from the kind's `FieldType::Secret` paths, which are the same listing encryption uses in `integrations/mod.rs`, in `crates/vizier-core/src/agent_file/strip.rs`. Add the same for trigger settings, and drop a webhook's address and secret.
- [X] T009 Unit tests on bytes in `crates/vizier-core/src/agent_file/` (a `tests` module per file):
  - A Vizierfile round-trips through YAML.
  - Unknown keys are collected.
  - `format: 99` is refused.
  - Each archive guard refuses its case: a flipped byte, a missing file, an extra file, `../x`, an absolute path, a count mismatch, and a ratio bomb.
  - A folder without a manifest is read.
- [X] T010 Add `CommandRequest::AgentExport` and `CommandRequest::AgentImport`, each with its answer type, in `crates/vizier-core/src/schema/commands.rs`. The bodies stay empty until US1 and US8 fill them in.

**Checkpoint**: The format can be written and checked as bytes. Story work can start.

---

## Phase 3: User Story 1 - Export an agent to a file (Priority: P1) 🎯 MVP

**Goal**: The owner (or someone with `agents:manage_all`) exports an agent from Config to a `.vz` or a Vizierfile. No key, token or secret value is in the file.

**Independent test**: quickstart §1–3. Export an agent with memories, a journal entry, an artifact, an addon with a key and a secret. Unzip it, and check the layout and that no marker appears.

### Core

- [X] T011 [US1] Build the Vizierfile from the agent in `crates/vizier-core/src/agent_file/export.rs`:
  - The `AgentDefinition` comes from `AgentConfig`, leaving out `owner_id`, `shared_to`, install-bound `avatar_url` and the legacy `core`. An uploaded avatar is inlined as a data URL.
  - Skills come from the agent's skill scope.
  - Functions are each custom tool's current source.
  - Requirements:
    - the model;
    - each integration from `integrations/effective.rs`'s per-agent list, through `strip_secrets`, with `family`, `needs` and `used_by`;
    - each secret by `SecretRecord` name and description only.
  - Schedules and triggers only when asked, with their `active` state.
- [X] T012 [US1] Write the parts in `crates/vizier-core/src/agent_file/export.rs`, as a consistent snapshot taken when the export starts:
  - memories: every bundle through `serialize_markdown(MemoryFrontMatter, content)` under `memory/<bundle>/<path>.md`, `core/soul` included;
  - journal: `journal/entries.jsonl`;
  - artifacts: the latest version of each, as `artifacts/<name>/{artifact.json,content}`;
  - history: `history/<n>.jsonl` (a header line, then `{at, role, author, content}` with authors as display names).

  It reads no secret value and never pauses the agent.
- [X] T013 [US1] Compute the export summary in `crates/vizier-core/src/agent_file/export.rs`: counts and bytes per part, schedule and trigger counts, and `other_authors`, the number of distinct people other than the caller in the agent's chats.
- [X] T014 [US1] Add `summary(s, who, agent_id)` and `export(s, who, agent_id, request, sink)` to `crates/vizier-core/src/service/agent_file.rs`:
  - `may(who, agent, AgentAction::EditConfig)` is required, so no share grant ever passes.
  - The `history` part also needs `perm::SHARE_CONVERSATIONS` (`history_not_allowed`).
  - No other permission is checked.
  - The Vizierfile form is allowed only when no parts are chosen.
- [X] T015 [US1] Test in `crates/vizier-core/tests/agent_file_secrets.rs`: for every registered integration kind, create an integration whose secret fields hold a unique marker. Also set an agent secret marker, a provider key marker and a webhook trigger. Export with every part, schedules and triggers, and assert no exported byte contains a marker, the webhook path, the owner's id or a share.
- [X] T016 [P] [US1] Test access in `crates/vizier-core/src/service/agent_file.rs` (tests module):
  - The owner and `agents:manage_all` may export.
  - A sharee at Full and an `agents:view_all` person get forbidden.
  - An owner without `agents:share_conversations` is refused `history` but gets every other part.
  - An owner lacking `agents:secrets`, `agents:integrations`, `agents:functions` and `agents:shell` still exports.

### HTTP

- [X] T017 [US1] Add `GET /agents/{id}/export/summary` and `GET /agents/{id}/export?parts=…&schedules=1&triggers=1` in `crates/vizier-http/src/api/v1/agents/agent_file.rs`:
  - The export streams the body, with `Content-Disposition` naming `<id>.vz` (`application/zip`) or `<Name>.Vizierfile` (`application/yaml`).
  - Register both in `crates/vizier-http/src/api/v1/agents/mod.rs` and in OpenAPI.

### UI (design, then webui)

- [X] T018 [P] [US1] Build `ExportDialog` on `Dialog` in `design/src/components/ExportDialog/ExportDialog.tsx`, with `index.ts` and `ExportDialog.stories.tsx`:
  - a line on what always goes;
  - a switch row with its count for each of Memories, Learning journal, Artifacts, Chat history, Schedules and Triggers (the first three on);
  - Chat history disabled with its reason;
  - a line warning how many other people's words go with the chat history;
  - a file line naming the `.vz` and its size, or "a Vizierfile of a few kilobytes";
  - a packing state.

  It closes on Escape, an outside press and its close button. Stories cover every mockup state, in both themes.
- [X] T019 [US1] Add `exportSummary(id)` and `saveExport(id, choice)` to `webui/app/api/transport/`: a browser download, or the desktop `save_file` command with the GET path, which opens the system save dialog. Update `boundary.test.ts` if it lists the calls.
- [X] T020 [US1] Add the Export section above Delete in `webui/app/routes/agent-config.tsx`:
  - "Export…" opens `ExportDialog` with the summary.
  - Export runs on in the background if the dialog is closed, and a toast says when the file is saved.
  - The section is shown only to people who may edit the config, so a view-only person sees none.

### CLI

- [X] T021 [US1] Serve `CommandRequest::AgentExport` in `crates/vizier/src/command/mod.rs`, calling `service::agent_file::export` as the administrator (or `--as`).
- [X] T022 [US1] Add `vizier agent export` per contracts/cli.md in `crates/vizier/src/cli/agent.rs`: `--parts` or `--no-parts`, `--schedules`, `--triggers`, `-o` or `--unpacked`, `--as` and `-c`, with the exit codes and one-line output it gives. `--unpacked` refuses a folder that exists and isn't empty.

### End to end

- [X] T023 [US1] Add an `agent_file_export` case in `crates/vizier-core/tests/dummyplug_e2e.rs`: a dummyplug agent writes a memory with `memory_write` and an artifact is promoted. Export, then assert the layout, the link text `[[artifact:…]]` in the memory file, and that the agent answered a message sent during the export.
  - Done as `agent_file_an_exported_agent_answers_on_another_install`. The memory is written through storage, not `memory_write`: the harness has no embedding index, which the memory tools need.

**Checkpoint**: Agents can be saved to files from the WebUI and the CLI.

---

## Phase 4: User Story 2 - Import an agent from the rail's + (Priority: P1)

**Goal**: + → Import agent → pick a file → the Custom page opens prefilled → Create agent creates it the way any agent is created.

**Independent test**: quickstart §4 and the main path of §5, with a file whose agent needs nothing beyond its model.

### Core

- [X] T024 [US2] Implement `inspect(file) -> ImportPlan` in `crates/vizier-core/src/agent_file/inspect.rs`:
  - check the file through the archive reader;
  - prefill a `CreateAgentRequest` from `AgentDefinition`;
  - suggest a free ID (`pele`, `pele-2`, …);
  - list the parts with their counts and bytes;
  - give each requirement its state (`met`, `needs_key`, `needs_value`, `provider_not_connected`);
  - list schedules and triggers with their `active`;
  - add the `newer_vizier` note with the unknown keys.

  Nothing is written.
- [X] T025 [US2] Add `BundleMemoryStore::import_agent_documents(agent_id, documents, origin)` in `crates/vizier-core/src/storage/memory_bundle.rs`, and expose it through `MemoryStorage` in `storage/memory.rs`, `storage/sqlite/memory.rs` and the `VizierStorage` wrapper:
  - It writes every bundle, `core` included, for an agent that doesn't exist yet.
  - Each document is written in one transaction with its revision (`RevisionTrigger::Import`) and its edges.
  - It writes no passages, which the start-time reconcile indexes.
- [X] T026 [US2] Add `VizierChannelId::Imported { n }` in `crates/vizier-core/src/schema/session.rs`: `retention()` is `Whole`, `to_slug()` is defined, and there is no reader or sender. Add it to every match that must list channel kinds, `every_place_that_keeps_an_upload_is_checked` included if it applies.
  - Done differently: imported conversations become chats of the importer's own (`HTTP(importer, "vizier-webui")`, topic `imported-…`), which the WebUI already lists and opens. Learning starts after the agent is created, so reflection never reads them. A separate channel kind would have needed its own conversation kind in the listing and the chat page.
- [X] T027 [US2] Implement staging in `crates/vizier-core/src/agent_file/import.rs`, writing every row under the new ID before the agent exists. Each part has its own writer, held in a table indexed by `Part`, with no type-tag branching elsewhere:
  - memories through T025;
  - journal entries through the learning storage, keeping `reviewed`, with new ids;
  - artifacts through the blob store, then their rows;
  - conversations as `Imported` sessions owned by the importer, with each `learning_progress` row written as read to the end;
  - skills into the agent's skill scope;
  - functions through the custom tool storage.
- [X] T028 [US2] Implement the create sequence in `crates/vizier-core/src/agent_file/import.rs`, in this order:
  1. check again;
  2. reserve the ID;
  3. stage;
  4. call `AgentsClient::create` with the edited config (owner = importer, no `shared_to`);
  5. activate (T043 fills this in);
  6. release the ID.

  On a failure before or during create, purge with `storage.delete_agent`, then `artifacts.delete_agent_files`, `ui_pages.delete_agent_blobs` and removal of the skill scope. On a failure after create, use `AgentsClient::delete`. The answer is `AgentSaved`, or `import_failed` with the reason.
- [X] T029 [US2] Add `inspect(s, who, file)` and `import(s, who, file, choices)` to `crates/vizier-core/src/service/agent_file.rs`:
  - `perm::CREATE` is required.
  - The agent request goes through the same checks as `service::agents::create` (embedding, profile, capabilities, shell); reuse them rather than copying.
  - The in-process reservation set lives on `Services`, and `service::agents::create` refuses a reserved ID (`id_taken`).
- [X] T030 [US2] Purge tests in `crates/vizier-core/src/agent_file/import.rs` (tests module): inject a failure in staging (the artifact blob write), at create (the build refused) and at activation. After each, assert no row of the ID remains in any table `delete_agent_data` covers, that no blob prefix remains, and that no agent is listed.

### HTTP

- [X] T031 [US2] Add `POST /agents/import/inspect` and `POST /agents/import` (multipart `file` + `choices`) in `crates/vizier-http/src/api/v1/agents/agent_file.rs`:
  - Each upload is spooled to a `tempfile`, with the route's body limit set to `MAX_IMPORT_BYTES`.
  - Errors map to `file_unreadable` with `reason`, `id_taken`, `requirement_unmet`, `not_allowed`, `invalid` and `import_failed`, carrying `field` per contracts/http.md.
  - Register both routes and their multipart bodies in OpenAPI.

### UI (design, then webui)

- [X] T032 [P] [US2] Add an optional `onImport` to `RailCreateDialog` in `design/src/components/Shell/RailCreateDialog.tsx`, rendering the "Import agent" row ("From a file exported from Vizier") between New agent and New app. Add stories with and without it to `design/src/components/Shell/Shell.stories.tsx`.
- [X] T033 [P] [US2] Build `ImportFileSection` ("From the file": the facts row, the newer-version note, a switch row per part, or the "starts fresh" line for a Vizierfile) in `design/src/components/ImportFileSection/`, with `index.ts` and stories in both themes.
- [X] T034 [US2] Add `inspectImport(file)` and `importAgent(file, choices)`, both multipart, to `webui/app/api/transport/`. Add `webui/app/lib/importDraft.ts`, which holds the picked `File` and its `ImportPlan` for one page visit and is cleared on leaving, with `importDraft.test.ts`.
- [X] T035 [US2] Wire the import flow:
  - In `webui/app/screens/shell/ShellRail.tsx`, pass `onImport` only to people who may create agents. It opens a hidden file input (`.vz,.Vizierfile,Vizierfile`) and calls `inspectImport`. On success it stores the draft and navigates to `/agents/new?import=1`. On failure it shows an error toast: "That file can't be imported", the reason, and "Nothing was changed."
  - In `webui/app/routes/agent-new.tsx` and `webui/app/screens/agents/NewAgent.tsx`, add import mode:
    - the title "Import ‹name›";
    - the form prefilled from `plan.agent`;
    - `ImportFileSection` first;
    - "Use Guided instead" hidden;
    - the blocker text "Discard this import?".
  - In `webui/app/lib/createAgent.ts`, add an import variant of `useCreate` that calls `importAgent` and shares the pending tile, the "‹name› is ready" toast, the chat opening and the refusal Notice ("‹name› wasn't imported", with every choice kept). Extend `createAgent.test.ts`.

### End to end

- [X] T036 [US2] Add an `agent_file_import` case in `crates/vizier-core/tests/dummyplug_e2e.rs`: export from one workspace and import into a second, then assert:
  - `memory_read` of `notes/places/lisbon` returns the document;
  - `core/soul` holds the exported identity, not a freshly seeded one;
  - the memory's history shows one version, from an import;
  - the artifact's bytes are equal.
  - Covered by the same e2e case and by `an_agent_moves_between_installs_whole` (identity, one import revision, artifact bytes); a damaged file is refused in the e2e case.

  Add a second case with a flipped byte, which is refused and writes nothing.

**Checkpoint**: An agent with no integrations moves between installs through the WebUI. Stories 1 and 2 together are the MVP.

---

## Phase 5: User Story 3 - Provide what the agent needs (Priority: P1)

**Goal**: Integrations, secrets and an unconnected model show where they belong, with what's missing, and are filled in through the forms people already know. Create refuses until every needed requirement is met.

**Independent test**: quickstart §5. Pressing Create before filling anything in is refused, pointing at each requirement. Fill each in, create, and check the integrations exist with their settings and keys, and that the secret is set.

- [X] T037 [US3] Stage integrations in `crates/vizier-core/src/agent_file/import.rs`: create each kept one through `integrations/service.rs` on the new ID, with the file's settings, the person's overrides and the given `needs` values. Stage each kept secret through `SecretStorage`. A requirement marked removed is skipped.
- [X] T038 [US3] Validate requirements in `crates/vizier-core/src/service/agent_file.rs`: each needed requirement that isn't left out has every `needs` path filled, every needed secret has a value, and the model's provider is connected. Otherwise answer `requirement_unmet`, with `field` set to `requirements.<name>[.<path>]` for the first problem.
- [X] T039 [P] [US3] Build `RequirementRow` (icon, name, purpose, a state of "Needs its API key", "Needs its token", "Needs a value" or "Ready", a Set up or Change button, and the danger state used on refusal) in `design/src/components/RequirementRow/`, with `index.ts` and stories in both themes.
- [X] T040 [US3] Add draft mode to the existing add-integration form and set-secret form in webui. The form is filled in from the requirement, the `needs` fields are left empty, it saves to the import draft instead of the server, and "Remove from this import" is offered. Find the forms with `grep -rl "Add addon" webui/app` and change them there.
- [X] T041 [US3] In `webui/app/screens/agents/NewAgent.tsx` import mode:
  - Render the file's addons in the existing Addons section.
  - Add Channels, MCP servers and Secrets sections after Addons using `RequirementRow`.
  - Mark the model "not connected" until another is picked.
  - Merge the unmet requirements into Custom's problem list, so Create scrolls to the first problem and marks each one, on the same code path as a missing name.
  - Map a server `requirement_unmet` `field` back to its row.
- [X] T042 [US3] Extend `agent_file_import` in `crates/vizier-core/tests/dummyplug_e2e.rs` with an agent needing a Brave key and a secret:
  - Without values the import is refused with `requirement_unmet` and creates nothing.
  - With values, the integration exists on the new agent with the file's settings, and `get_secret` returns the value.
  - Done as `an_integration_comes_with_the_key_the_importer_gives` in `tests/agent_file_import.rs`.

**Checkpoint**: Agents with integrations and secrets import completely.

---

## Phase 6: User Story 6 - The import is all or nothing (Priority: P1)

**Goal**: A failure anywhere leaves nothing behind and brings the page back with the reason. Schedules and triggers never fire before the agent has started.

**Independent test**: quickstart §6. A refused provider key leaves no rows, no blobs and no rail tile, and the page comes back with "Pele wasn't imported".

- [X] T043 [US6] Add `activate_imported(agent_id, task_slugs, trigger_slugs)` (one transaction per backend through `Dialect`) in `crates/vizier-core/src/storage/task.rs` and `crates/vizier-core/src/storage/trigger.rs`, with their SQL implementations under `crates/vizier-core/src/storage/sqlite/`. Call it as the activation step in `crates/vizier-core/src/agent_file/import.rs`.
- [X] T044 [US6] Make the WebUI show progress and failure correctly in `webui/app/lib/createAgent.ts` and `NewAgent.tsx`:
  - The Create button says "Importing…" and can't be pressed again.
  - The pending tile is removed on any failure.
  - An `import_failed` answer restores the page with every choice and the reason.
  - Leaving the page during an import still ends in the toast.
- [X] T045 [US6] Extend the purge tests (T030) with a provider refusal through the real build path on dummyplug: configure a custom provider whose key check fails. Assert the quickstart §6 query returns 0 and that `artifacts/<id>/` doesn't exist.

**Checkpoint**: Every P1 story is done.

---

## Phase 7: User Story 4 - Choose what comes along (Priority: P2)

**Goal**: The parts can be switched off on the import page, and a Vizierfile shows that the agent starts fresh.

**Independent test**: Import a `.vz` holding all four parts with two of them switched off, and check the new agent has only the other two.

- [X] T046 [US4] Honor `choices.parts` in `crates/vizier-core/src/agent_file/import.rs`, so a part left out is never read beyond its checksum. In `crates/vizier-core/src/service/agent_file.rs`, refuse a part the file doesn't hold.
- [X] T047 [US4] Bind the part switches of `ImportFileSection` to the draft in `webui/app/screens/agents/NewAgent.tsx`, and show the "newer Vizier" note from `plan.notes`.
- [X] T048 [US4] Add an `agent_file_parts` case in `crates/vizier-core/tests/dummyplug_e2e.rs`: import with `history` and `journal` off, and assert there are no `Imported` sessions or journal entries while the memories and artifacts are present. Check that the importer can read imported conversations (with authors shown as their names) when `history` is on.
  - Done in `conversations_come_along_as_the_importers_chats`: history off brings none, history on brings the importer's chats with author names.

---

## Phase 8: User Story 5 - Schedules and triggers come along (Priority: P2)

**Goal**: Exported schedules and triggers keep their on or off, a webhook gets a new address, and results go to the importer.

**Independent test**: Export one schedule on, one off and a webhook trigger that's on. Import, and check the states, that the webhook address is new, and that `delivers_to` is the importer.

- [X] T049 [US5] Stage schedules and triggers inactive in `crates/vizier-core/src/agent_file/import.rs`:
  - Tasks get `requester` set to the importer. A one-time schedule in the past is imported off.
  - Triggers get `delivers_to: None` (the owner), a new webhook address and secret, and their settings with secret fields re-asked through the requirements.
  - Only the slugs in `choices.schedules` and `choices.triggers` are imported. Activation turns on those marked `true`.
- [X] T050 [P] [US5] Add the "Schedules and triggers" section (a switch per item, set to its exported state) to `NewAgent.tsx` import mode, using the existing `SwitchRow`.
- [X] T051 [US5] Add an `agent_file_schedules` case in `crates/vizier-core/tests/dummyplug_e2e.rs`:
  - The states are kept.
  - The old webhook path answers 404 on the new install, and the new one accepts a POST.
  - No `task_run` row exists before activation.
  - States: the e2e case. The webhook: `an_imported_webhook_gets_its_own_address` in `crates/vizier-http/tests/agent_file.rs`. Rows are staged off and switched on only after create (`activate_imported`).

---

## Phase 9: User Story 7 - A role that can't give everything (Priority: P2)

**Goal**: What the importer's role can't give is left out, listed once, and never offered. Requirements used only by what was left out aren't asked for.

**Independent test**: quickstart §7, as a Chat preset user.

- [X] T052 [US7] Compute `left_out` in `crates/vizier-core/src/agent_file/inspect.rs`. It takes the caller's permissions and the effective kinds as arguments, so the format module stays free of access logic:
  - shell needs `agents:shell`;
  - functions need `agents:functions`;
  - secrets need `agents:secrets`;
  - integrations need `agents:integrations`;
  - a public webhook trigger needs `agents:public_webhooks`;
  - a kind unavailable in this build or turned off is `kind_unavailable` or `kind_turned_off`.

  Drop each requirement whose `used_by` is entirely left out, and remove left-out items from the prefilled request.
- [X] T053 [US7] In `crates/vizier-core/src/service/agent_file.rs`, pass the caller's permissions to inspect. In `import`, refuse with `not_allowed` and the item's `field` any kept item that inspect would leave out.
- [X] T054 [P] [US7] Build `LeftOutNote` on `Notice` (it lists each item with its reason) in `design/src/components/LeftOutNote/`, with `index.ts` and stories in both themes.
- [X] T055 [US7] Render `LeftOutNote` at the top of `NewAgent.tsx` import mode, and keep left-out items off the page.
- [X] T056 [US7] Add service tests for a Chat preset caller in `crates/vizier-core/src/service/agent_file.rs` (tests module): shell, a function, a webhook trigger and a function-only secret are left out or not asked for, and a hand-made request that keeps the trigger answers `not_allowed`.

---

## Phase 10: User Story 8 - Export and import from the command line (Priority: P2)

**Goal**: An administrator imports with a dry run, then for real, with requirements given as arguments.

**Independent test**: quickstart §8.

- [X] T057 [US8] Serve `CommandRequest::AgentImport` (a dry run answers the plan plus the missing list, and a real run answers the created agent) in `crates/vizier/src/command/mod.rs`, calling `service::agent_file::inspect` and `import`.
- [X] T058 [US8] Add `vizier agent import` per contracts/cli.md in `crates/vizier/src/cli/agent.rs`:
  - Flags: `--dry-run`, `--id`, `--name`, `--model`, `--integration NAME.PATH=VALUE`, `--secret NAME=VALUE|env:VAR|file:PATH`, `--drop`, `--skip-part`, `--no-schedules`, `--no-triggers`, `--off`, `--as` and `-c`.
  - Values are read in the CLI process and never printed.
  - The dry run uses the printed layout and the exit codes from the contract.
  - It accepts a file or an unpacked folder.
- [X] T059 [US8] Add an `agent_file_cli` case in `crates/vizier-core/tests/dummyplug_e2e.rs`, or a test in the `vizier` crate if the command socket isn't reachable from core tests:
  - export `--unpacked`;
  - import the folder;
  - a dry run exits 1 with the missing list;
  - a real run with `--secret …=env:…` exits 0.

---

## Phase 11: User Story 9 - Open a `.vz` from the desktop (Priority: P3)

**Goal**: Opening a `.vz` or a Vizierfile from the system brings the app forward on the import page, the same way on every operating system.

**Independent test**: quickstart §10 on Windows, macOS and Linux.

- [X] T060 [US9] Add `bundle.fileAssociations` for `vz` and `Vizierfile` in `app/src-tauri/tauri.conf.json`.
- [X] T061 [US9] In `app/src-tauri/src/shell.rs`, collect the opened path from three places and feed all three into one `open_import(path)`, which reads the file and emits an `import-file` event to the WebUI:
  - the launch arguments;
  - the single-instance plugin's forwarded arguments;
  - `RunEvent::Opened` (macOS).
- [X] T062 [US9] In `webui/app/api/transport/tauri.ts`, listen for `import-file` and hand the bytes to the same path the rail's + uses (T035). A person who may not create agents gets a message and no page.
- [ ] T063 [US9] Run `cargo clippy --all-targets` in `app/` and `just app-build`, then walk quickstart §10 on each operating system available. Record which were checked in the PR description.

---

## Phase 12: Polish and cross-cutting

- [X] T064 [P] Add a short "Export and import" note to `docs/architecture/agents.md`: the format module, the staging order and why schedules are staged off, the purge path, and the in-process reservation gap.
- [X] T065 [P] Add a user page `docs/src/getting-started/moving-an-agent.md` (exporting, importing, requirements, the CLI) and link it in `docs/src/SUMMARY.md`.
- [X] T066 Round trip (SC-007): add an `agent_file_round_trip` case in `crates/vizier-core/tests/dummyplug_e2e.rs` that exports, imports, exports again and compares the two Vizierfiles, ignoring `vizier_version`, `agent.id` and `written_at`.
  - In the e2e case: two exports compared, with `vizier_version` and the ID cleared (`written_at` is in the manifest, not the Vizierfile).
- [X] T067 Lint hygiene (constitution):
  - Zero clippy warnings in both Cargo workspaces, with `cargo clippy --workspace --all-targets` run in WSL.
  - `just web-check` passes, with no new token-lint findings.
  - No spec or task ids and no commented-out code left in comments.
  - No `cargo fmt` run on the workspace.
  - Clippy run on Windows for the root workspace and `app/`, zero warnings; not in WSL. `web-check` parts (typecheck, vitest, token lint) pass with no findings in touched files.
- [X] T068 Run `cargo test --workspace` and `cargo test -p vizier-core --no-default-features`, and the flags the code touches alone, as CI does.
  - Run per crate (`cargo test -p` each workspace member): all pass. A `--workspace` run hit build-cache files damaged while the disk was full, not test failures. `vizier-core --no-default-features --all-targets` checks clean. The conformance test found the new routes lacked vectors; they now have them.
- [ ] T069 End-to-end check on a running binary with dummyplug agents (the constitution's e2e gate): walk quickstart §1–9 on two workspaces and note any step that differs.
- [X] T070 Check the phone layout of the import page and the Export dialog against the mockup, in both themes.
  - The four new design components were checked at 375px in both themes in Storybook. The assembled import page was not, since that needs a running server.

---

## Dependencies and execution order

### Phases

- **Setup (1)** → **Foundational (2)**, which blocks every story.
- **US1 (3)** needs Phase 2. Import tests need exported files, so US2 starts after T011–T014.
- **US2 (4)** needs Phase 2 and the US1 core (T011–T014).
- **US3 (5)** and **US6 (6)** need US2's create sequence (T027–T029).
- **US4 (7)**, **US5 (8)** and **US7 (9)** need US2. They are independent of each other.
- **US8 (10)** needs US1's CLI (T021) and US2's service (T029).
- **US9 (11)** needs US2's WebUI flow (T035).
- **Polish (12)** comes last.

### Within a story

Core types → storage → service → HTTP → design component → webui → e2e. Design components (T018, T032, T033, T039, T054) can be built as soon as the phase starts, because they only need the mockup.

### Parallel opportunities

- T003 runs beside T002. T006 and T008 run beside T005 and T007.
- In US1, T016 and T018 run beside T011–T015.
- In US2, T032 and T033 run beside the core tasks T024–T030.
- T039, T050 and T054 run beside their phases' core work.
- After US2, US4, US5 and US7 can go to three people at once.
- T064 and T065 run in parallel.

## Parallel example: User Story 2

```text
Core:    T024 inspect → T025 memory store → T026 channel kind → T027 staging → T028 sequence → T029 service → T030 purge tests
Design:  T032 RailCreateDialog row  ‖  T033 ImportFileSection   (start at once, mockup only)
Then:    T031 HTTP → T034 transport + importDraft → T035 rail + import mode + useCreate → T036 e2e
```

## Implementation strategy

### MVP (US1 + US2)

1. Phases 1–2: the format, checked as bytes.
2. US1: an agent can be saved to a file. Stop and check quickstart §1–3, including the secret-marker test.
3. US2: an agent with no integrations can be imported. Stop and check quickstart §4–5 (without requirements).

### Then

4. US3 and US6 close out P1: real agents with keys, and the all-or-nothing guarantee. This is the first release-worthy point.
5. US4, US5 and US7 (in any order or in parallel).
6. US8, the command line for servers.
7. US9, the desktop file opening.
8. Polish, with the full quickstart on two workspaces.
