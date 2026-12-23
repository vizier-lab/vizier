# Tasks: Apps on the person's machine

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

Paths are from the repository root. `core/` = `crates/vizier-core/src/`, `http/` = `crates/vizier-http/src/`, `app/` = `app/src-tauri/src/`, `ui/` = `webui/app/`.

Rules for every task: `CLAUDE.md` applies (never `cargo fmt` the workspace, clippy at zero in both workspaces, no spec or task ids in comments, only `ui/api/transport/` talks to Tauri). Code is **copied** into the app crate first and deleted from the engine in Phase 6, so every phase compiles.

## Phase 1: Setup and gates

- [X] T001 Spike in `webui/app/kit/runtime.ts`: from inside a sandboxed app frame, outline the page with element refs, click, type and press keys on a ref, and report console errors over `postMessage`; record what does not work in `specs/090-client-side-apps/research.md` R9
- [ ] T002 Spike in `app/browser/`: take a DevTools picture of the main window clipped to a given rectangle, using `browser::page::Tab`'s session code; record per-platform results in research.md R9
- [X] T003 [P] Mock up in `specs/090-client-side-apps/mockups/app-screens.html`, both themes: driver picker without readiness; app menu and view without schedules, functions and requirements; the "Testing" bar with Stop; the mark on a page-sent message; the account removal confirmation naming its apps. Approved 2026-12-23
- [X] T004 [P] Mock up side-by-side cards in `specs/090-client-side-apps/mockups/card-grid.html`. Approved 2026-12-23

## Phase 2: Foundational (the local apps host)

- [X] T005 Add `rusqlite` (bundled) and `schemars` to `app/src-tauri/Cargo.toml`, at the versions the root `Cargo.toml` uses; create `app/apps/mod.rs` and declare it in `app/lib.rs`
- [X] T006 [P] Copy `core/apps/database.rs`, `database_tests.rs` and `limits.rs` (database and file limits only) to `app/apps/`, replacing core-only imports
- [X] T007 [P] Copy `core/apps/assets.rs` to `app/apps/assets.rs`
- [X] T008 [P] Copy `core/apps/manifest.rs` and its tests to `app/apps/manifest.rs` without functions, schedules, requirements or page-callable lists; keep migrations append-only and page tool checks through `vizier_core::agents::client::declare::validate`
- [X] T009 Write `app/apps/store.rs` per data-model.md: account folders keyed by `Backend::browser_profile_key()`, `app.json`, `versions/<n>.json`, `blobs/<sha256>`, kept files, atomic writes, one lock per app; with unit tests for create, save, rollback, remove and account isolation
- [X] T010 Write `app/apps/staged.rs` from `core/apps/staged.rs` over the store (one staged change per app, `stale_base`)
- [X] T011 In `crates/vizier-http/src/ui_frame.rs` and `lib.rs`, make the frame document builder and kit reader public; no behaviour change
- [X] T012 Write `app/apps/frame.rs`: `FrameSource` for local apps, ticket signing with an install key, asset serving, and the folder policy moved from `app_frame_csp` in `ui_frame.rs` (delete it there in T041)
- [X] T013 In `app/shell.rs` and `app/ipc.rs`, serve `vizier-app` from `app/apps/frame.rs` instead of the active backend; keep refusing browser windows; answer `Range` requests for media files
- [ ] T014 Write `app/apps/routes.rs`: the routes of `contracts/app-host.md` as an axum router with the same response shapes as `http/api/v1/apps.rs`, refusing another account's app with `404`
- [ ] T015 In `app/ipc.rs`, answer `/apps` paths with that router before the active backend
- [ ] T016 Emit `apps://changed` from the store; subscribe through `ui/api/transport/` and feed `ui/stores/apps.ts` in place of the topic `app_*` frames and `InboxEvent::App`
- [ ] T017 Keep the apps rail arrangement in `rail.json` behind a local route; in `ui/screens/shell/useRailList.ts` and `ui/api/endpoints/rail.ts` read and write the apps section there
- [ ] T018 In `app/engine.rs` stop setting `apps: true`; remove the fallback to the engine in the `vizier-app` handler of `app/shell.rs`; in the WebUI decide `apps` from the desktop transport instead of server capabilities (`ui/layouts/AppShell.tsx` and the capabilities store)

## Phase 3: User Story 1 - build and use an app with a server's agent (P1) 🎯 MVP

**Test**: quickstart rows 1 to 3 and 6 against `just run` as a server account.

- [ ] T019 [US1] In `core/agents/client/declare.rs` raise `MAX_TOOLS` to 128 and update `docs/src/api-integration/client-tools.md`; bump `API_VERSION` to 1.1 in `http/lib.rs`
- [ ] T020 [P] [US1] In `core/ui_pages/` expose the element reference and examples texts as public constants
- [ ] T021 [US1] Write `app/apps/tools/mod.rs`: one trait per tool (name, description, input schema, run), the registry, category `app` with the stable rules in its 512-byte description, and the locked-app subset
- [ ] T022 [P] [US1] `app/apps/tools/read.rs`: `guide` (from `crates/vizier-core/assets/app-kit/GUIDE.md`, moved to `app/src-tauri/assets/`, rewritten without functions or schedules, plus T020's texts), `read`, `query`, `files`, `set_badge`
- [ ] T023 [P] [US1] `app/apps/tools/stage.rs` from `core/apps/stage_tools.rs`: `write`, `patch`, `remove`, `manifest`, `migrate`, `details`, `save`, `discard`
- [ ] T024 [US1] `app/apps/tools/promote.rs`: `promote` fetches the session file through the active backend into the staged assets
- [ ] T025 [US1] Add Tauri commands `app_tool_declarations` and `app_tool_call` in `app/apps/commands.rs`, register them in `app/shell.rs` (both handler lists); the app id comes from the conversation, never from tool arguments
- [ ] T026 [US1] Write `ui/lib/clientTools/apps.ts` (through the transport): declare the tools only on requests of an app's conversation, forward calls, upload result files as `browser.ts` does; scope the registry in `ui/lib/clientTools.ts` per conversation
- [ ] T027 [US1] Add app state to `client_context` for those requests (name, version, lock, tables, staged change), clipped to the 8 notes of 512 bytes shared with `ui/lib/clientContext.ts`
- [ ] T028 [US1] In `ui/screens/apps/AppPage.tsx`, `AppConversations.tsx`, `ui/routes/app.tsx` and `ui/stores/apps.ts`, use ordinary conversations and remember their topic ids in the app record; a deleted topic starts a new one
- [ ] T029 [US1] Per the approved mockup, `ui/screens/apps/AppDrivers.tsx` and `design/src/components/DriverPicker`: any agent the person may chat with, no readiness; a missing driver shows `NoDriver.tsx`
- [ ] T030 [US1] In `ui/screens/apps/AddToRail.tsx` and the route for `/apps/from-page`, fetch the page source from the active backend
- [ ] T031 [US1] Removing a saved account deletes its apps folder after the confirmation names the apps; signing out keeps it (`app/accounts.rs`, `ui/screens/accounts/`)
- [ ] T032 [US1] `app/src-tauri/tests/apps.rs`: headless engine with a `dummyplug` agent and a socket that declares and answers the tools; cover quickstart rows 1, 2, 3, 6 and 7

## Phase 4: User Story 2 - This computer behaves the same (P1)

**Test**: User Story 1's steps on This computer.

- [ ] T033 [US2] Extend `app/src-tauri/tests/apps.rs` to run its cases against the embedded backend as well as a remote one
- [ ] T034 [US2] Check that web access, channels and scheduled tasks get no app tools and no app screens; add the web access case to the tests

## Phase 5: User Story 3 - the agent acts on what the app can do (P2)

**Test**: quickstart row 4 and a button that asks the agent for data.

- [ ] T035 [US3] Declare the current version's page tools as category `app_page` while the page is open (`ui/lib/apps/pageTools.ts`, `ui/screens/chat/client/appHost.ts`); closed page answers `unavailable`
- [ ] T036 [US3] Page `chat.send` becomes a `client_event` with `data.app`, keeping the press gate and rate limit in `ui/screens/chat/client/appHost.ts`; first confirm `check_client_event` accepts an event with neither `source_call_id` nor `page`
- [ ] T037 [US3] Draw the page-sent mark from `data.app` in `ui/screens/chat/MessageList.tsx`, per the mockup
- [ ] T038 [US3] Remove the `fn` ability from `webui/app/kit/runtime.ts` and from the frame's boot data

## Phase 6: User Story 4 - the engine no longer knows apps (P2)

**Test**: quickstart's engine check, and a workspace with old apps opens with its conversations.

- [ ] T039 [US4] Delete `core/service/apps.rs`, `core/storage/app.rs`, `core/storage/sqlite/app.rs` and every module of `core/apps/` except the stored shapes old records need; fix the callers in `core/agents/`, `core/scheduler/mod.rs`, `core/notifications/`, `core/service/`, `core/transport/`, `core/channels/whatsapp/`, `core/runtime.rs`, `core/dependencies.rs`
- [ ] T040 [US4] Remove `ToolCategory::Apps` (first confirm nothing stored names it) and the `app_edit` entry of `RETIRED_TOOL_NAMES` in `core/agents/tools/mod.rs`
- [ ] T041 [US4] Delete `http/api/v1/apps.rs`, the app parts of `channel.rs`, `topic.rs`, `utils.rs` (capability), the rail `apps` field (`core/service/rail.rs`, keeping the stored column) and `crates/vizier-http/tests/apps.rs`
- [ ] T042 [US4] Delete `crates/vizier-grpc/src/services/apps.rs`, regenerate `crates/vizier-schema/proto/` (`UPDATE_PROTO=1`) and fix its conformance tests
- [ ] T043 [US4] Delete `crates/vizier-http/api.lock.json`, run `just api-lock`, and check no release tag contains the versioned API (`git tag --contains 8090efc6` is empty); if one does, stop and ask
- [ ] T044 [US4] Remove the `subapp` feature from every `Cargo.toml` and `.github/workflows/ci.yml`; delete `scripts/apps-e2e.mjs` and the app cases in `crates/vizier-core/tests/`
- [ ] T045 [US4] Delete now-unused WebUI code for schedules, functions and requirements in `ui/screens/apps/`, `ui/lib/apps/`, `ui/api/endpoints/apps.ts`, `ui/api/frames.ts`
- [ ] T046 [US4] Test in `crates/vizier-core/tests/` that a stored `app__` conversation, app notification and app usage row still load

## Phase 7: User Story 5 - the agent tries the app (P2)

**Test**: quickstart row 5.

- [ ] T047 [US5] `app/apps/testrun.rs`: a temporary copy of `data.sqlite` and files, the staged or saved version, recorded sends and badge; dropped on close, stop, leaving the screen or a closed socket
- [ ] T048 [US5] `app/apps/tools/test.rs`: `test_open`, `test_read`, `test_act`, `test_wait`, `test_screenshot`, `test_errors`, `test_close`, input shapes following `app/browser/tools.rs`; `unavailable` when the app is off screen or the test was stopped
- [ ] T049 [US5] Drive the frame from `webui/app/kit/runtime.ts` and `ui/screens/chat/client/appHost.ts` (messages accepted only from the host, only during a test); picture by T002's clipped capture
- [ ] T050 [US5] "Testing" bar with Stop over the app in `ui/screens/apps/AppView.tsx` (design component in `design/` first), restoring the saved version afterwards
- [ ] T051 [US5] Tests: real data unchanged after a test that deletes rows; a stopped test refuses further calls

## Phase 8: User Story 6 - pages look like the rest of Vizier (P3)

Independent of Phases 2 to 7. **Test**: a page with every element, both themes, against [page-elements.html](page-elements.html).

- [ ] T052 [P] [US6] Add the card, stat, table, chart, tabs and callout variants in `design/src/components/` with stories, without changing defaults other screens use
- [ ] T053 [US6] Use them in `webui/app/kit/elements/index.tsx`; 34px buttons, 40px inputs and 10px images in `webui/app/kit/base.css`
- [ ] T054 [US6] Build side-by-side cards as approved in T004: option A, vertical hairlines between columns, no boxes
- [ ] T055 [US6] Run `node --test scripts/ui-kit-reference.test.mjs` and `just web-check`; update `crates/vizier-core/assets/ui-kit/` texts if an element's description changed

## Phase 9: Polish

- [ ] T056 [P] Rewrite `docs/src/configuration/apps.md` (one machine, what passes through the server, no functions or schedules, test runs)
- [ ] T057 [P] Update `docs/architecture/apps.md`, `desktop.md`, `docs/feature-map.md` and the apps line in `CLAUDE.md`
- [ ] T058 [P] Add the leftovers to [#82](https://github.com/vizier-lab/vizier/issues/82): kept stored shapes, rail column, old app tables. **Ask before editing the issue**
- [ ] T059 Run `cargo test --workspace`, `cargo clippy --workspace --all-targets` (root in WSL, `app/` on its own), `just app-test`, `just web-check`, and every row of quickstart.md

## Dependencies

- Phase 1 → 2 → 3. Phases 4 and 5 need 3. Phase 6 needs 3, 4 and 5 (nothing may still use the engine's apps). Phase 7 needs 3, T001, T002 and T003. Phase 8 needs only T004 for T054.
- UI tasks T029, T037 and T050 wait for T003.
- T043 must land before the next release.

## Parallel work

- T003 and T004; T006, T007 and T008; T022 and T023; T056 to T058.
- Phase 8 can run alongside any phase.

## Strategy

MVP is Phases 1 to 3: apps working with a server account. Then 4, 5 and 6 make it the only implementation; 7 and 8 can ship later. Phases 3 to 6 should reach `master` together, so nobody gets two kinds of apps.
