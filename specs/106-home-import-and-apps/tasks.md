# Tasks: Home, Import and Export, and Better Apps

**Input**: `specs/106-home-import-and-apps/` (plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: included where the plan calls for them: refusals of app files, the file kind check, the name rules, the sidebar description, and the dummyplug end-to-end checks.

## Rules for every task

- Screen ids like [h1] open as `design/mockups/export-import-refine.html#h1`. Their sources are `design/mockups/export-import-refine/*.tsx`. The mockup decides layout and wording; the spec decides behavior.
- A component is built in `design/` with a story, then used in `webui/`.
- Only `webui/app/api/transport/` may call `fetch`, build `/api/v1` URLs or import `@tauri-apps/*`.
- Every new dialog, menu or panel closes with a visible control, Escape and an outside press.
- UI text is English; people see "Connections", never "integrations".
- No spec or task ids in code comments. Never run `cargo fmt` on a workspace.

## Phase 1: Setup

- [X] T001 Run `just install` at the repository root, then `just web-check` and `just app-test`, and note any failure that exists before this feature
- [ ] T002 Commit `design/mockups/export-import-refine.html`, `design/mockups/export-import-refine/` and `.impeccable/config.json` **after the user has agreed**; also commit the plan pointer in `CLAUDE.md`

## Phase 2: Foundational

**Blocks the stories named in each task.**

- [X] T003 [P] Add `picture: Option<String>`, `name_by_person: bool` and `icon_by_person: bool` to `AppRecord` in `app/src-tauri/src/apps/store.rs` (the two bools default to **true** when absent; `create` sets them from whether a name and icon were given), and `summary: Option<String>` with `#[serde(default)]` to `AppVersion` and `Change`. Add a test in `app/src-tauri/src/apps/store_tests.rs` that a record without the new fields reads as protected (US5–US9)
- [X] T004 Change `Transport.saveFile` in `webui/app/api/transport/common.ts` to take an optional `AbortSignal` and return `{ status: 'saved'; folder?: string } | { status: 'cancelled' }`; implement in `webui/app/api/transport/http.ts` (abort the fetch; no folder), `webui/app/api/transport/tauri.ts` (pass a `ticket`, call `save_cancel` on abort) and `webui/app/api/transport/index.ts`; update `webui/app/api/transport/transport.test.ts` (US2, US5)
- [X] T005 In `app/src-tauri/src/shell.rs` and `app/src-tauri/src/desktop.rs`: `save_file` takes `ticket`, answers `{status:"saved", folder}` (the chosen file's parent folder name), `{status:"cancelled"}` when the dialog is closed or `save_cancel` is called, or the server's refusal as today; add the `save_cancel` command, register it in both `generate_handler!` lists, and remove a half-written file on cancel (US2, US5)
- [X] T006 Update every caller of `saveFile` (search `saveFile(` and `saveExport(` in `webui/app`) so that `cancelled` does and says nothing

**Checkpoint**: `just web-check` and `just app-test` pass.

## Phase 3: User Story 1 - Make Something New, or Bring Something In (P1) 🎯 MVP

**Goal**: plus makes, Import brings in, and a dropped file lands on Import [r1–r4].

**Independent Test**: press Import and choose a `.vz`; drag the same file onto the window; choose a random binary file and be told it is neither.

- [X] T007 [P] [US1] Create `webui/app/lib/importKind.ts`: `importKind(file): Promise<'agent' | 'app' | 'neither'>` by content (research R2): read the zip end record and central directory; `vizier-app.json` listed → app; `Vizierfile` listed → agent; zip64 → agent; UTF-8 text with no NUL → agent; else neither
- [X] T008 [P] [US1] Test `importKind` in `webui/app/lib/importKind.test.ts` with zips built in the test, a Vizierfile, random bytes, an empty file, and an app file named `.vz`
- [X] T009 [US1] In `design/src/components/Shell/Rail.tsx` add `onImport?: () => void` and `importLabel?: string`: a second dashed tile after the plus, with the down arrow; `receiving` lights this tile instead of the plus. Add a story in `design/src/components/Shell/Shell.stories.tsx`
- [X] T010 [US1] Create `webui/app/screens/shell/openImportFile.ts`: refuse several files ("Choose one file"); run `importKind`; agent → `openImport` (today's permission rule); app → where apps are off say "Apps are part of the desktop app", else hand to the app import (until T031 exists, a toast); neither → "That isn't an agent or app file. Nothing was changed."
- [X] T011 [US1] In `webui/app/screens/shell/ShellRail.tsx` remove the "Import agent" create choice, pass `onImport` (shown when the person may create agents or apps are on) with label "Import agent or app" or "Import agent", and a hidden file input (`accept=".vz,.vzapp,.Vizierfile,Vizierfile"`, `multiple` so the several-files message can be shown) calling `openImportFile`
- [X] T012 [US1] In `webui/app/lib/importDrop.ts` add `.vzapp` to the named files, let `may` be true when either kind can be imported, and pass **all** dropped files on (no more "first one wins"); keep the rule that files among other attachments stay with the message box. In `webui/app/screens/agents/import/ImportDrop.tsx` call `openImportFile` and use the hint "An agent or app file" [r4]. Update `webui/app/lib/importDrop.test.ts`
- [X] T013 [US1] Before replacing an agent import that is `ready` or creating, ask "Discard this import?" in `webui/app/screens/agents/openImport.ts` (store the pending file in `webui/app/lib/importDraft.ts`, draw the dialog in `webui/app/routes/agent-import.tsx`); extend `webui/app/screens/agents/openImport.test.ts`
- [X] T014 [P] [US1] Make import point down and export point up everywhere: `webui/app/lib/shortcuts/actions.ts` (`import-agent` → download, `export-agent` → upload), `webui/app/screens/search/pages.ts`, `webui/app/routes/agent-config.tsx`, `webui/app/routes/settings-appearance.tsx`, `design/src/components/Shell/ContextSidebar.tsx`; search for other import or export buttons. Saving an ordinary file keeps the down arrow
- [X] T015 [US1] Add rail and drop rules to `DESIGN.md`, update `docs/src/configuration/rail.md` and the export/import row of `docs/feature-map.md`

**Checkpoint**: quickstart §1.

## Phase 4: User Story 2 - Export an Agent in One Press (P1)

**Goal**: one screen, one press, and it says what happened [e1–e5].

**Independent Test**: open Export, press Export, import the file elsewhere and compare with the screen.

- [X] T016 [US2] Rewrite `webui/app/routes/agent-export.tsx` as one screen [e1] with sections Always, Memory and files, Connections, Automation, keeping `startingChoice`, `exportFile`, the `export_items_gone` notice and the barred/failed states. Each row opens its list with `?open=<memory|channel|addon|mcp|schedules|triggers>` and a back link [e2], with today's search and paging (`GroupList`, `PickAll`)
- [X] T017 [US2] In the same file add the states [e3–e5] on `StepBar`: busy with indeterminate progress and a Cancel that aborts; saved with a notice naming the file and folder ("your downloads" without one) and that keys are not in it, buttons "Export again" and "Done"; failed with the reason and "Try again". Choices survive every state
- [X] T018 [US2] Delete `webui/app/screens/agents/export/ReviewStep.tsx`, and reduce `MemoryStep.tsx`, `ConnectionsStep.tsx` and `AutomationStep.tsx` to what the one screen and its lists use

**Checkpoint**: quickstart §2.1.

## Phase 5: User Story 3 - Import an Agent in Two Steps (P1)

**Goal**: choose and set up in one place, then a summary [i0–i3].

**Independent Test**: a connection without a key; switch it off and the question goes; switch it on, press Continue and the field has the focus.

- [X] T019 [US3] In `webui/app/lib/importDraft.ts` make `stepOf` know two steps (`choose`, `review`), and count in `setUpOf` only what is kept; order the problems as the page draws them. Update `webui/app/lib/importDraft.test.ts`
- [X] T020 [P] [US3] If `design/src/components/EntryList/` cannot hold a field under a row, add that slot with a story [i2]
- [X] T021 [US3] Merge `webui/app/screens/agents/import/SetupStep.tsx` into `ChooseStep.tsx`: each connection has a switch and, while on, its missing fields directly under it; the model, secrets and collections sections appear as today when needed; footer "N left to set up" / "Everything is set up"; Continue focuses the first missing field and its helper says how to go on [i2]
- [X] T022 [US3] Create `webui/app/screens/agents/import/ReviewStep.tsx`: a summary whose rows lead back to Choose, the model's line and notes, and "Edit settings" opening `AgentSettings` at `?step=settings` with a way back to the summary; server refusals on a setting open it there [i3]
- [X] T023 [US3] Update `webui/app/routes/agent-import.tsx`: steps "What to bring" and "Review"; receiving is a state that moves on by itself [i1]; unreadable offers "Choose another file" [i0]; `BesideCard` beside both steps; Create sends the same `ImportChoices` as today. Trim `UploadStep.tsx` to the receiving and failed states

**Checkpoint**: quickstart §2.2.

## Phase 6: User Story 4 - A Home That Feels Like a Chat (P1)

**Goal**: greeting, faces, quiet waiting lines, message box at the foot [h1–h4]. Needs US1 for Import.

**Independent Test**: nothing waiting, two waiting, no agents; wide and phone.

- [X] T024 [P] [US4] In `design/src/components/AgentFaces/AgentFaces.tsx` add the state `waiting` (amber dot, ", waiting for you" for assistive technology); update its story
- [X] T025 [US4] Rewrite `webui/app/screens/home/QuietHome.tsx`: greeting, faces (waiting and failed), at most 3 waiting lines (2 on a phone) with agent, matter and action and "N more", and the composer docked at the foot with the same padding and width as `webui/app/screens/chat/ChatView.tsx`. Remove the resume line, the chat link and "working" headline variants; keep the "could not be loaded" line. One agent: no faces, but New and Import stay on a phone. Update `webui/app/lib/home.ts` and `home.test.ts`
- [X] T026 [US4] In `webui/app/routes/home.tsx` remove the "New agent" button and let `QuietHome` own its scroll and dock
- [X] T027 [US4] Phone tiles [h4]: "New" (opens the rail's create choices: export `RailCreateDialog` from `design/src/components/Shell/`) and "Import" (the same file input and `openImportFile` as the rail), after the faces; the Apps list stays below
- [X] T028 [US4] In `webui/app/screens/home/FirstRun.tsx` add the third choice "Import" — "From a file exported from Vizier." [h3]; it opens the file window and `openImportFile`
- [X] T029 [US4] Update the Home rules in `DESIGN.md` and the Home row of `docs/feature-map.md`

**Checkpoint**: quickstart §3. All P1 stories work.

## Phase 7: User Story 5 - Share an App as a File (P1)

**Goal**: export and import an app [a2–a4]. Read `contracts/app-file.md` and research R3–R7 first.

**Independent Test**: export without data and import: empty tables. With data: same rows and files.

- [X] T030 [US5] Create `app/src-tauri/src/apps/bundle.rs` (add `zip` to `app/src-tauri/Cargo.toml`, version and features as the root `Cargo.toml`; register the module in `apps/mod.rs`): `export(app_id, with_data, dest)` of the **running** version with the latest version's migrations, written beside `dest` and renamed; `inspect(path) -> Preview` doing checks 1–5; `add(path, driver) -> AppRecord` doing checks 6–7, built in `<account>/.import-<uuid>/` and renamed last. Add the 2 GiB unpacked limit to `apps/limits.rs`; remove stale `.import-*` folders in `AppStore::open`
- [X] T031 [US5] In `app/src-tauri/src/apps/database.rs` add the schema comparison and `quick_check` of research R4, opening the incoming file with the same hardening as `open`
- [X] T032 [US5] Tests in `app/src-tauri/src/apps/bundle_tests.rs`: round trip with and without data (rows and file bytes equal), imported twice gives two apps, and one refusal per rule of the contract, including an added trigger, an added view, a wrong hash, an unknown entry, an entry named `../x`, an oversize page and a newer `format`; each leaves the account folder unchanged
- [X] T033 [US5] In `app/src-tauri/src/apps/routes.rs` add `GET /apps/{id}/export/summary` (422 for a draft); in `apps/host.rs` make `download` also answer `/apps/{id}/export?data=0|1` (`contracts/desktop-app.md`); test in `apps/routes_tests.rs`
- [X] T034 [US5] Create `app/src-tauri/src/apps/staging.rs` (temporary files by id, dropped when idle) and the commands `app_file_begin`, `app_file_part`, `app_file_inspect`, `app_file_add`, `app_file_discard` in `app/src-tauri/src/shell.rs`, registered in both handler lists; `app_file_add` checks the driver as `POST /apps` does and emits `apps://changed`
- [X] T035 [US5] Add those calls to `webui/app/api/transport/common.ts` and `tauri.ts` (parts of 4 MiB), and the export summary and `saveAppExport` to `webui/app/api/endpoints/apps.ts`
- [X] T036 [US5] Create `webui/app/screens/apps/ExportApp.tsx` [a2, a3]: "Data and files" off by default (a `data` prop turns it on), the file name and size, the warning that anyone with the file can read the data, then "Saved to <folder>"; add "Export app" (up arrow) to `webui/app/screens/apps/AppMenu.tsx`, hidden for drafts, shown when locked; wire in `AppView.tsx`
- [X] T037 [US5] Create `webui/app/stores/appImport.ts` (states of data-model.md; asks before replacing), `webui/app/routes/import-app.tsx` [a4] with the notice, App, Tools it offers, Data, Driver and "Add app"; add `/import-app` to `webui/app/routes.ts` and `webui/app/screens/shell/pages.ts`; make `openImportFile.ts` send app files there. With no usable agent, "Add app" still works
- [X] T038 [P] [US5] Describe app files in `docs/src/configuration/apps.md` (remove the line that says apps cannot be exported or moved), `docs/architecture/apps.md` and `docs/feature-map.md`

**Checkpoint**: quickstart §4.

## Phase 8: User Story 6 - Start an App by Saying What It Should Do (P2)

**Goal**: describe first; the agent names it [a5, a6].

**Independent Test**: one sentence, no name: the app is being built under a fitting name.

- [X] T039 [US6] In `app/src-tauri/src/apps/routes.rs` let `POST /apps` take an empty name ("Untitled app", `name_by_person` false) and make `PATCH` set the `*_by_person` flags; test in `routes_tests.rs`
- [X] T040 [US6] In `app/src-tauri/src/apps/tools/stage.rs` add `asked_by_person: bool` to `DetailsInput` (update its doc comments: they are what the model reads); keep a person's name or icon without it and list what was kept; on a draft with no version write name and icon to the record at once with `changed: Some("details")`. In `apps/commands.rs` `notes()` add the "no name yet" note. Tests in `apps/tools/tests.rs`
- [X] T041 [US6] Update `app/src-tauri/assets/app-guide.md`: the person may not have named the app; suggest name and icon first with `app_details`
- [X] T042 [US6] Create `webui/app/routes/new-app.tsx` [a5]: "What should this app do?", agent faces ("Built by"), composer at the foot; add `/new-app` to `routes.ts` and `screens/shell/pages.ts`. Keep the description in `webui/app/stores/appImport.ts`'s neighbour `webui/app/stores/appFirstMessage.ts`, create the draft and navigate to it
- [X] T043 [US6] In `webui/app/screens/apps/AppView.tsx` send the kept description **after** the app's client tools are registered and the connection is open; if it can't be sent, leave it in the chat's box (`webui/app/stores/chatDrafts.ts`). A draft's header shows the "Name and icon" button [a6]
- [X] T044 [US6] Point "New app" in `ShellRail.tsx`, the Apps section of `QuietHome.tsx` and any other `nameApp({ title: '' })` caller to `/new-app`; `NameApp.tsx` then serves only "Add to rail"
- [X] T045 [US6] Add a case to `app/src-tauri/tests/apps.rs`: a dummyplug agent names an unnamed draft with `app_details`, and cannot rename it after the person did

**Checkpoint**: quickstart §5.1–5.3.

## Phase 9: User Story 7 - Give an App Its Own Face (P2)

**Goal**: 100+ searchable icons, or a picture [a10–a12].

**Independent Test**: search "recipe"; upload, crop and see it on the rail.

- [ ] T046 [P] [US7] In `design/src/icons/map.ts` add the missing icons of `design/mockups/export-import-refine/icons.tsx`, and create `design/src/icons/apps.ts` exporting `appIcons` (groups of `{ name: IconName, words }`), at least 100, including every name in `webui/app/lib/apps/details.ts` `OFFERED`
- [ ] T047 [US7] Extend `design/src/components/IconPicker/IconPicker.tsx` with groups, search over name, words and group, the first-letter cell and the empty message; add a `src` for a picture to the app faces in `design/src/components/Shell/Rail.tsx` and `AppRow/AppRow.tsx`; stories
- [ ] T048 [US7] In `app/src-tauri/src/apps/routes.rs` and `store.rs`: `picture` on `PATCH` and `from-page` (PNG magic, at most 1 MiB, stored as a blob; setting one clears `icon`, setting an icon or `""` clears it), `picture` as a `data:` URL in summaries and detail; `bundle.rs` carries it; tests
- [ ] T049 [US7] Replace `webui/app/screens/apps/RenameApp.tsx` with `NameAndIcon.tsx` [a10–a12]: name, preview, "Upload picture" with `ImageCropper` (`outputSize` 256; PNG, JPG, WebP only, else say which), search, picker; use the same picker part in `NameApp.tsx`; rename the menu entry "Name and icon"; update `webui/app/lib/apps/details.ts` and its test
- [ ] T050 [US7] Show the picture wherever the icon shows: `ShellRail.tsx`, `AppMenu.tsx`, the Apps list in `QuietHome.tsx`, `import-app.tsx`, and search results for apps; add `picture` to the app types in `webui/app/api/endpoints/apps.ts`
- [ ] T051 [US7] Create `app/src-tauri/assets/app-icons.txt` and `scripts/app-icons.test.mjs` (fails when it differs from `appIcons`); have `app-guide.md` and the `icon` doc comment in `tools/stage.rs` point agents to the list, appended to what `app_guide` returns in `tools/read.rs`

**Checkpoint**: quickstart §6 (icons).

## Phase 10: User Story 8 - Know What Each Version Changed (P2)

**Goal**: one line per version [a7].

**Independent Test**: two saved changes show two lines; an older version shows number and time.

- [ ] T052 [US8] In `app/src-tauri/src/apps/tools/stage.rs` give `app_save` an optional `summary` (newlines collapsed, cut at 120), pass it through `staged.rs` `save_staged` to `Change`, and return it in `GET /apps/{id}/versions` in `routes.rs`; ask for it in the tool's description and `app-guide.md`; tests in `tools/tests.rs`
- [ ] T053 [US8] Show it in `webui/app/screens/apps/VersionHistory.tsx`: the summary as the title and "v4 · 2 hours ago" under it, else "Version 1" and the time; update `webui/app/lib/apps/versions.ts` and the type in `api/endpoints/apps.ts`

**Checkpoint**: quickstart §5.4.

## Phase 11: User Story 9 - Try Things Without Risk (P2)

**Goal**: duplicate, and export before removing [a1, a8, a9]. Needs US5.

**Independent Test**: change a copy and the original stays; Export first does not remove.

- [ ] T054 [US9] Add `duplicate(app_id, name, with_data)` to `app/src-tauri/src/apps/bundle.rs` (data-model.md) and `POST /apps/{id}/duplicate` to `routes.rs`; tests for with and without data, a rolled-back version, and a locked source
- [ ] T055 [US9] Create `webui/app/screens/apps/DuplicateApp.tsx` [a8] (name "<name> copy", "Data and files" on), add "Duplicate" to `AppMenu.tsx` (not for drafts), a `duplicate` action in `stores/apps.ts`, and open the copy
- [ ] T056 [US9] In `webui/app/screens/apps/RemoveApp.tsx` add "Export first" [a9] (not for drafts), which opens `ExportApp` with data on and removes nothing

**Checkpoint**: quickstart §6.

## Phase 12: User Story 10 - An App With Its Own Sidebar (P3)

**Goal**: the app describes, Vizier draws [s1–s3]. Read `contracts/app-sidebar.md` first.

**Independent Test**: an overview and categories; pressing a row changes the page; a new category appears live.

- [ ] T057 [P] [US10] Create `webui/app/lib/apps/sidebar.ts` (zod schema, limits, `parseSidebar(value) -> { sidebar, problems }`, event types) and `sidebar.test.ts` (each limit, unknown icon, invalid input, unknown fields)
- [ ] T058 [P] [US10] Create `design/src/components/AppSidebar/` with stories [s1]: header button (picture/icon, name, version line, menu), context `Select`, `SearchField`, main action, rows, groups with add, filters, foot rows, status; all keyboard reachable with names for assistive technology; also the disabled state
- [ ] T059 [US10] Add the `sidebar` ability to `app/src-tauri/src/apps/frame.rs` `ABILITIES` and to `webui/app/kit/runtime.ts` (`vizier.sidebar.set` / `onEvent`, message `sidebar.set`, incoming `sidebar.event`); parse it in `webui/app/lib/uiPage/host.ts` `parseFrameMessage`
- [ ] T060 [US10] Create `webui/app/stores/appSidebar.ts` (per app: description, ready, open; last one and open kept with `lib/remember.ts`); in `webui/app/screens/chat/client/SandboxedPage.tsx` handle `sidebar.set` (parse, report problems through `onProblem` and the test run), and send events calling `gate.current.interacted(Date.now())`; test runs use their own entry
- [ ] T061 [US10] Draw it: `webui/app/screens/apps/AppSidebarPane.tsx` used in `webui/app/layouts/AppShell.tsx` for `view === 'app'`; `ShellRail.tsx` `sidebarToggle` for an app with a sidebar; the app menu sits in the sidebar while open and in the header while shut or absent (`AppView.tsx`, extract the menu list from `AppMenu.tsx`); header title per [s1, s2]; before the page is ready the last sidebar is shown and cannot be pressed
- [ ] T062 [US10] When the window can't hold the sidebar, the page's least width and the chat, hide the sidebar first, in `AppShell.tsx`
- [ ] T063 [US10] Phone [s3]: show the sidebar in `webui/app/screens/shell/MobileNavDrawer.tsx` above Home and Settings, close on a row; the top bar's title is the app and its current row
- [ ] T064 [US10] Test runs: `app/src-tauri/src/apps/tools/test.rs` and `webui/app/lib/clientTools/appTest.ts` — `app_test_read` also returns the sidebar, `app_test_act` gains `sidebar` with an event
- [ ] T065 [US10] Write the sidebar section of `app/src-tauri/assets/app-guide.md`: when it suits an app, when not, what stays in the page, the API, limits, and that a file picker still needs a press in the page; update `scripts/ui-kit-reference.test.mjs` if the ability list check needs it
- [ ] T066 [US10] Add the sidebar rules to `DESIGN.md`, `docs/src/configuration/apps.md`, `docs/architecture/apps.md` and `docs/feature-map.md`

**Checkpoint**: quickstart §7.

## Phase 13: Polish

- [ ] T067 [P] Update `docs/src/getting-started/moving-an-agent.md` to the new export and import screens, and search `docs/src/` for the old four steps and "Import agent" in the plus dialog
- [ ] T068 Compare every new screen with the mockup in light and dark, and phone versions; fix differences
- [ ] T069 Lint hygiene: zero clippy warnings in both Cargo workspaces, `just web-check`, `just test-scripts`; no spec ids or commented-out code in comments
- [ ] T070 Walk `specs/106-home-import-and-apps/quickstart.md` on the running desktop app with `dummyplug` agents, and §1.4 in a browser
- [ ] T071 With a live provider, if the user has one connected: check the name suggestion, the version line and a sidebar described from the guide

## Dependencies

```text
Setup → Foundational → US1 → US4
                     → US2
                     → US3
                     → US1 + US2 → US5 → US9
                                   US5 → US6, US7 (US7 edits bundle.rs and routes.rs after US5)
                     → US8 (after T003)
                     → US10 (independent; app icons from T046 if done)
```

## Parallel opportunities

- T007, T008 with T009; T014 alongside any of US1.
- US2 and US3 touch different files and can run side by side.
- T046 (icons) and T057, T058 (sidebar library and component) can start any time.
- `app/src-tauri/src/apps/routes.rs`, `tools/stage.rs`, `AppMenu.tsx` and `AppView.tsx` are shared by US5–US10: do those tasks one at a time.

## Implementation strategy

1. **MVP**: Setup, Foundational, US1. Import is visible and works for agents.
2. Finish P1: US2, US3, US4, then US5. Each ends with its checkpoint and a commit.
3. P2: US6 to US9.
4. P3: US10 last; it can ship in a later pull request.

Commit after each story, in conventional-commit format.
