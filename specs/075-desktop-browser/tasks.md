---

description: "Task list for the desktop browser"
---

# Tasks: Desktop Browser

**Input**: Design documents from `specs/075-desktop-browser/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (browser-tools.md, client-tool-files.md, app-ipc.md), quickstart.md, trials.md

**Tests**: The plan asks for tests (research R15): engine tests for files on client tool results, the client-tools e2e case, unit tests for the page driver and the browser manager, and the quickstart's dummyplug steps (constitution e2e gate).

**Organization**: Tasks are grouped by user story. The client-tool files protocol (Story 3) is also a prerequisite of Story 1's pictures, so its engine half is foundational (Phase 2); its protocol docs and e2e checks stay in the Story 3 phase.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story the task belongs to (US1–US4)

## Path conventions

- Engine: `crates/vizier-core/src/`; HTTP: `crates/vizier-http/src/`
- Desktop app: `app/src-tauri/` (its own Cargo workspace)
- WebUI: `webui/app/`; design library: `design/src/components/`

---

## Phase 1: Setup

**Purpose**: Branches, dependencies and the empty module layout.

- [ ] T001 Create the spec branch in the submodules with `just checkout 075-desktop-browser`, after the person deals with the uncommitted change in `dummyplug` (ask first; never stash or discard it)
- [X] T002 Add the per-target dependencies to `app/src-tauri/Cargo.toml`: Windows `webview2-com = "0.39"` and `windows` features `Win32_System_Com`, `Win32_UI_Shell`; Linux `webkit2gtk = "2.0"`, `gio = "0.18"`, `cairo-rs = { version = "0.18", features = ["png"] }`; macOS `objc2-web-kit`, at the version already in `app/Cargo.lock`. Check `app/Cargo.lock` gains no new crate.
- [X] T003 [P] Add `happy-dom` as a dev dependency in `webui/package.json` (driver tests only, research R15)
- [X] T004 Create the module skeleton `app/src-tauri/src/browser/{mod,page,tools,live,handoff,downloads,guard}.rs`, `app/src-tauri/src/browser/picture/{mod,windows,macos,linux}.rs` and `app/src-tauri/assets/browser/driver.js`, and declare `mod browser;` behind the `shell` feature in `app/src-tauri/src/lib.rs`

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: Files on client tool results (engine and HTTP half), and the agent's browser switch. Story 1's pictures need the first; every story needs the second.

**⚠️ No browser story can be finished before this phase.**

### Files on client tool results (engine)

- [X] T005 Change `ClientAnswer::Ok(Value)` to `ClientAnswer::Ok { result: Value, files: Vec<ClientFile> }`, with `ClientFile { file_id: String, see: bool }`, in `crates/vizier-core/src/agents/client/connection.rs`. Update every construction and match (`agents/client/mod.rs`, `deliver_deferred`, tests).
- [X] T006 In `ClientTools::round_trip` (`crates/vizier-core/src/agents/client/mod.rs`), turn `files` into `VizierResponse.attachments`: one `VizierAttachment` per file, `filename` from the upload record and `content` pointing at the upload. Return the `see` file names beside the response so `ClientSource::call` can use them.
- [X] T007 In `ClientSource::call` (`crates/vizier-core/src/agents/client/mod.rs`), push each `see` file whose MIME type is `image/*` into `ctx.loaded_images`, as `read_image_file` does (`agents/tools/read_image/mod.rs`)
- [X] T008 In the "Store tool attachments in SessionFiles" step of `crates/vizier-core/src/agents/agent/mod.rs` (both the chat path and the resumed path that call `add_session_file`), record an attachment that is already an upload under its existing `file_id`, instead of resolving and re-uploading it. Other attachments keep today's path.
- [X] T009 Make `client_tool_result` async in `crates/vizier-http/src/api/v1/agents/channel.rs` and validate `files` per `contracts/client-tool-files.md`:
  - an array of at most 10 objects, each with a `file_id`;
  - each `file_id` an existing upload (`service::files::locate`), not an artifact, and not already a session file of this conversation.
  On a failure, answer `client_error("invalid_file", call_id, …)` and leave the call pending.
- [X] T010 Await the now-async `client_tool_result` where `crates/vizier-http/src/topic.rs` dispatches `client_tool_result` frames, passing the storage and session it needs
- [X] T011 [P] Engine tests in `crates/vizier-core/src/agents/client/` (next to the existing client tests):
  - files become attachments with the upload's `file_id`;
  - `see` images reach `ctx.loaded_images`;
  - non-image `see` files are kept only as files;
  - a result without `files` is unchanged.
- [X] T012 [P] HTTP tests in `crates/vizier-http/tests/` (next to the existing client tool tests): `invalid_file` for an unknown id, an artifact, 11 entries and an id already in the conversation. Each time the call stays pending, and a correct answer afterwards succeeds.

### Browser switch

- [X] T013 Add `browser: ToolConfig<()>` with `#[serde(default)]` to `AgentToolsConfig` in `crates/vizier-core/src/schema/agent.rs`. Add a test that an agent stored without it reads `enabled: false`.
- [X] T014 [P] Add `tools.browser` to the agent types and form model in `webui/app/api/frames.ts` (or the generated `webui/app/api/schema.d.ts`, whichever holds `AgentToolsConfig`) and `webui/app/lib/agentForm.ts`

**Checkpoint**: Files on client tool results work for any client, and agents carry the switch.

---

## Phase 3: User Story 1 — The agent browses while I watch (Priority: P1) 🎯 MVP

**Goal**: In the desktop app, an agent with the switch on opens, reads and acts on pages. A card under the trail shows the page live, and closes to a line listing the pages visited.

**Independent test**: Quickstart B1–B5 and C1–C8.

### Tests for User Story 1

- [X] T015 [P] [US1] Driver unit tests in `webui/app/lib/browser/driver.test.ts` (`// @vitest-environment happy-dom`), loading `app/src-tauri/assets/browser/driver.js`:
  - snapshot refs for links, buttons, inputs, selects, `[role]` and contenteditable;
  - a stale ref after a new read;
  - typing into a React-style controlled input (native setter + `input`/`change`);
  - Enter submits a form;
  - a change report (`changed`, `navigated`);
  - the driver still works after the page replaces `JSON.stringify` and `Array.prototype.map`.
- [X] T016 [P] [US1] Browser manager unit tests in `app/src-tauri/src/browser/mod.rs` (`#[cfg(test)]`, no webview): one browser per `(agent, topic)`, refs epoch bumps, and the result shapes of `contracts/browser-tools.md`

### Implementation for User Story 1 — the app

- [X] T017 [US1] Write the page driver in `app/src-tauri/assets/browser/driver.js` (research R3):
  - **Setup:** capture built-ins at load; install under a random per-window name; keep a `MutationObserver` mutation counter.
  - **Snapshot:** `snapshot({ text, maxChars, within })` returning `page_content` and `elements` with refs in a `WeakMap`.
  - **Actions:** `act({ action, ref | x,y, text, clear, submit, key, dx, dy })` covering click, type, select, key, scroll and hover, plus `elementFromPoint`.
  - **Reports:** a change report after every action.
  - **Async work:** `startWait(id, spec)` and `takeResult(id)` for park-and-poll.
  - *Note:* Done without park-and-poll: the driver is synchronous and the app does the polling.
- [X] T018 [US1] Implement `app/src-tauri/src/browser/page.rs`:
  - `eval` wraps every script in try/catch returning `{ok}|{err}`, and treats `""` as "could not run";
  - `eval_async(spec, deadline)` starts the work and polls every 20 ms;
  - load waiting for `open`/`go` uses `document.readyState` with a 15 s cap.
- [X] T019 [US1] Implement the `PagePicture` trait and the factory in `app/src-tauri/src/browser/picture/mod.rs`: `png(&WebviewWindow)` for saved pictures and `jpeg(&WebviewWindow)` for live frames
- [X] T020 [P] [US1] Windows picture in `app/src-tauri/src/browser/picture/windows.rs`: WebView2 `CapturePreview` (PNG and JPEG) through `with_webview` → `controller().CoreWebView2()`, using `SHCreateMemStream`. Port it from the trial program, then add the JPEG format.
- [X] T021 [P] [US1] macOS picture in `app/src-tauri/src/browser/picture/macos.rs`: WKWebView `takeSnapshotWithConfiguration:completionHandler:` via `objc2-web-kit`, encoded to PNG or JPEG through `NSBitmapImageRep`
  - *Note:* Written, not yet compiled or run.
- [X] T022 [P] [US1] Linux picture in `app/src-tauri/src/browser/picture/linux.rs`: WebKitGTK `snapshot(SnapshotRegion::Visible)`, then cairo `ImageSurface::write_to_png`. Use PNG for live frames too, if JPEG would need a new crate.
  - *Note:* Written, not yet compiled or run.
- [X] T023 [US1] Implement `BrowserManager` in `app/src-tauri/src/browser/mod.rs`:
  - browsers keyed by `(agent_id, topic_id)`;
  - each tab is a hidden `WebviewWindow` labelled `browser-<n>`, with `data_directory(<workspace>/.runtime/browser/<agent_id>)` and the driver as `initialization_script`;
  - the state field (`working`/`idle`, the rest in later stories);
  - `last_used`;
  - all browsers closed on app exit.
- [X] T024 [US1] Implement the navigation and invoke guards in `app/src-tauri/src/browser/guard.rs` (research R5), and register the invoke guard in `app/src-tauri/src/lib.rs`:
  - **`on_navigation`:** refuse `tauri:`, `ipc:`, `asset:`, `vizier-asset:`, `vizier-app:` and their `*.localhost` aliases;
  - **invoke guard:** refuse every command from a webview whose label starts with `browser-`.
- [X] T025 [US1] Implement the tools in `app/src-tauri/src/browser/tools.rs`, per `contracts/browser-tools.md`, with the error codes from that contract:
  - `open` and `go`, each with a PNG `picture` blob;
  - `read`, returning `page_content` under the untrusted-content wording;
  - `act`, with a PNG `picture` blob on navigation;
  - `wait`, for `settle`, `element`, `text` and `navigation`;
  - `screenshot`;
  - `close`.
- [X] T026 [US1] Add the Tauri commands `browser_call`, `browser_status`, `browser_close`, `browser_watch` and `browser_unwatch` in `app/src-tauri/src/browser/mod.rs`, per `contracts/app-ipc.md`. Register them in `app/src-tauri/src/lib.rs` and allow them only from the `main` window.
  - *Note:* The commands are in `browser/commands.rs`, registered in `shell.rs`.
- [X] T027 [US1] Implement live frames in `app/src-tauri/src/browser/live.rs` (research R7):
  - while watched, send a JPEG at most every 150 ms while the mutation counter, scroll or an action changes, and otherwise at least once a second;
  - send `action` frames with the target rect after each `act`;
  - send `state` frames on state, page or tab changes;
  - stop when unwatched or the browser closes.

### Implementation for User Story 1 — the WebUI

- [X] T028 [US1] Add `transport.desktop.browser` (`call`, `status`, `close`, `watch`, `unwatch`) in `webui/app/api/transport/common.ts` (types) and `webui/app/api/transport/tauri.ts` (invoke + `Channel`). Leave it absent in `webui/app/api/transport/http.ts`. Keep `boundary.test.ts` passing.
- [X] T029 [US1] Extend `webui/app/lib/clientTools.ts`:
  - an `offered?(agentId)` predicate on `ClientToolRegistration`, applied in `declaredClientTools` (give it the conversation's agent id);
  - a `placement?: 'trail'` option;
  - result files: a handler may return `{ result, files: [{ file_id, see }] }`, and `handleClientCall` sends them as `client_tool_result.files`;
  - tests in `webui/app/lib/clientTools.test.ts` (or next to it).
- [X] T030 [US1] Write the `browser` registrations in `webui/app/lib/clientTools/browser.ts`:
  - registered only when `isDesktop`, `offered` only when the agent's `tools.browser.enabled`;
  - the nine declarations with the descriptions, timeouts and `ends_turn` from `contracts/browser-tools.md`; `ask_person` is completed in US2;
  - `handle` calls `transport.desktop.browser.call`, uploads every returned blob with the existing file upload (`webui/app/api/endpoints/`), and returns `{ result, files }`.
  Load it where the WebUI loads its built-in client tools (`webui/app/lib/clientTools/builtin.tsx`).
- [X] T031 [US1] Track live browser state in `webui/app/lib/browser/live.ts` (a small store):
  - per conversation: watch and unwatch while the card is mounted and the conversation is on screen;
  - hold the latest frame, action and state;
  - word the caption from the call's arguments in the trail's wording.
- [X] T032 [US1] Build page records and the card model in `webui/app/lib/browser/cards.ts`, with tests:
  - from a turn's browser calls, one entry per distinct navigation (title, URL, time, picture file name);
  - whether the turn's card is live (latest turn to use a browser that is still open) or recorded.
- [X] T033 [US1] Draw `placement: 'trail'` client calls under the trail block they belong to (matched by time) in `webui/app/screens/chat/MessageList.tsx`, next to where the block's `FileStrip` is drawn. Leave them out of `renderClientCalls` (`webui/app/screens/chat/ClientCalls.tsx`).

### Implementation for User Story 1 — design, then UI

- [X] T034 [P] [US1] Build `BrowserCard` in `design/src/components/BrowserCard/`, with `BrowserCard.stories.tsx`, from the approved card mockup in both themes:
  - the header: site emphasized, the path quieter, the state mark, the tab count, and the bigger, window and close buttons;
  - the viewport, with the frame image, action marker and caption;
  - the Working and Closed states; Needs you and You are driving come in US2.
  Export it from `design/src/index.ts`.
- [X] T035 [P] [US1] Build `BrowserPages` in `design/src/components/BrowserPages/`, with stories: the closed line (thumbnail, "Browsed N pages", last time) opening to page cards built on `FileCard`/`AttachmentStrip`. Export it from `design/src/index.ts`.
- [X] T036 [US1] Render the card in the browser registration's `render` (`webui/app/lib/clientTools/browser.ts`):
  - one card per turn: the live `BrowserCard` while the turn's card is live, otherwise `BrowserPages`;
  - pictures loaded from the conversation's files;
  - the bigger view opens with design's `Dialog`/`SlideOver`, which give close on Escape and on an outside press (FR-031).
- [X] T037 [US1] Add the browser switch to the agent's tool settings, shown only when `isDesktop` (FR-001, FR-002), in `webui/app/screens/agents/` (the screen that edits `tools.*`, via `webui/app/lib/agentForm.ts`)

**Checkpoint**: Quickstart B and C pass in the desktop app. The MVP is usable.

---

## Phase 4: User Story 2 — Take over and hand back (Priority: P2)

**Goal**: The agent hands the browser to the person, who takes over in a real window and hands back. Sign-ins stay with the agent, and can be forgotten.

**Independent test**: Quickstart D1–D9.

### Tests for User Story 2

- [X] T038 [P] [US2] Driver test in `webui/app/lib/browser/driver.test.ts`: `type` into `input[type=password]` or `autocomplete=current-password|new-password` is refused with `refused:` (FR-014)
- [X] T039 [P] [US2] Hand-off state tests in `webui/app/lib/browser/handoff.test.ts`: the waiting, driving, handed_back, declined and closed transitions (data-model.md), and the trail wording reading "waiting" for a waiting ask

### Implementation for User Story 2

- [X] T040 [US2] Refuse password fields in `app/src-tauri/assets/browser/driver.js` `act`, with the contract's message
- [X] T041 [US2] Implement `browser_take_over` and `browser_hand_back` in `app/src-tauri/src/browser/handoff.rs`:
  - take over shows and focuses the current tab's window and sets the state to `driving`;
  - hand back hides it and returns the page;
  - a window closed by hand while driving counts as hand back.
  Emit `state` frames and register the commands in `app/src-tauri/src/lib.rs`.
- [X] T042 [US2] Implement `browser_forget_signins` in `app/src-tauri/src/browser/mod.rs`: close the agent's browsers, then delete `<workspace>/.runtime/browser/<agent_id>/`. Also add the startup sweep of profiles of agents that no longer exist, and the sweep on the inbox's agent-deleted event (research R12).
  - *Note:* A periodic sweep removes deleted agents' profiles, instead of the inbox event.
- [X] T043 [US2] Add `takeOver`, `handBack` and `forgetSignins` to `transport.desktop.browser` in `webui/app/api/transport/common.ts` and `webui/app/api/transport/tauri.ts`
- [X] T044 [US2] Implement `browser_ask_person` in `webui/app/lib/clientTools/browser.ts`: `ends_turn`. Its `handle` saves the call state `{ handoff: "waiting", reason, need, at }` and returns `{ status: "waiting" }`.
- [X] T045 [US2] Implement the hand-off flow in `webui/app/lib/browser/handoff.ts`:
  - **Take over:** save `driving`; if the conversation's turn is running, send the existing stop.
  - **Hand back:** hide the window; save `handed_back`; send a `client_event` "I’m done with the browser. It’s yours again, carry on." with `{ url, title }` and `source_call_id` = the ask call.
  - **Decline:** save `declined`; send a `client_event` "I won’t take over the browser. Carry on without that step.".
  - **A message while driving:** hand back before the message is sent (`webui/app/stores/turns.ts` or wherever chat messages are sent).
- [X] T046 [P] [US2] Add the Needs you and You are driving states to `design/src/components/BrowserCard/` (scrim, reason sentence, Take over / Decline, the Hand back bar), with stories, from the approved mockup
- [X] T047 [US2] Wire the states into the card's `render` in `webui/app/lib/clientTools/browser.ts`
- [X] T048 [US2] Make the trail line read "waiting for you…" without shimmer while the latest ask is waiting (FR-029), in the trail heading (`webui/app/screens/chat/` Trail, or `design/src/components/TrailHead/` if the wording lives there, with a story)
- [X] T049 [US2] Add **Forget sign-ins** and the FR-019b note under the browser switch in `webui/app/screens/agents/` (desktop only), calling `transport.desktop.browser.forgetSignins`

**Checkpoint**: Quickstart D passes.

---

## Phase 5: User Story 3 — A client tool hands back a file (Priority: P2)

**Goal**: The engine half shipped in Phase 2; this phase documents the protocol and checks it end to end, for any client.

**Independent test**: Quickstart A1–A6.

- [X] T050 [P] [US3] Add the files case to `scripts/client-tools-e2e.mjs` against a dummyplug agent: steps A1–A6 of `quickstart.md`
- [X] T051 [P] [US3] Document `files` and `invalid_file` in `docs/src/api-integration/client-tools.md`: §4 result, refusals table, the message list, and a note on deferred calls (per `contracts/client-tool-files.md`)
- [X] T052 [P] [US3] Add the files paragraph to the Client tools section of `docs/architecture/tools.md`: the result's `files` → attachments → session files with the upload id kept, and `see` → `loaded_images`

**Checkpoint**: Quickstart A passes, in the server build too.

---

## Phase 6: User Story 4 — Downloads and follow-ups (Priority: P3)

**Goal**: Downloads land in the conversation's files. A browser survives between turns until idle, with tabs and the 4-browser cap.

**Independent test**: Quickstart E1–E4 and E6.

- [X] T053 [P] [US4] Manager tests in `app/src-tauri/src/browser/mod.rs`: LRU eviction of the least recently used idle browser at 4, `limit_reached` when all are busy, the idle close at 10 minutes (with a fake clock), and `too_many_tabs` at 8
- [X] T054 [US4] Implement the cap, eviction and idle close in `app/src-tauri/src/browser/mod.rs` (data-model.md limits). An evicted or idle-closed browser emits a `closed` state frame.
- [X] T055 [US4] Implement tabs in `app/src-tauri/src/browser/tools.rs` and `mod.rs`:
  - `on_new_window` opens the page as a new hidden tab window in the same profile, and reports it as `new_tab`;
  - `browser_tabs` lists, switches and closes;
  - the tab count goes into `state` frames.
- [X] T056 [US4] Implement downloads in `app/src-tauri/src/browser/downloads.rs`:
  - `on_download` saves to `<workspace>/.runtime/browser-downloads/<topic>/`;
  - finished downloads are queued and reported as `downloads` plus blobs on the next call's result;
  - `browser_wait { for: "download" }`;
  - the staged copy is deleted after it's handed over, plus a startup sweep.
- [X] T057 [US4] Upload reported downloads as result files, not `see`, in `webui/app/lib/clientTools/browser.ts`

**Checkpoint**: Quickstart E1–E4 and E6 pass.

---

## Phase 7: Polish & cross-cutting

- [X] T058 [P] Add the static test site `app/src-tauri/tests/browser-site/` (`form.html`, `results.html`, `signin.html`, `download.html` + `report.pdf`, `inject.html`, `escape.html`) used by quickstart C–E
- [X] T059 [P] Write the desktop browser section in `docs/architecture/desktop.md`: where the browser lives, the client-tool seam, the guards, profiles, limits and live frames. Link it from `docs/architecture/README.md`.
- [X] T060 [P] Write the user page for the desktop browser in `docs/src/` (switch, watching, take over, Forget sign-ins, what it cannot do), and add it to the book's `SUMMARY.md`
- [ ] T061 Decide the mockup reference with the person: commit the card mockup with the feature, or remove its path from `specs/075-desktop-browser/spec.md` (constitution: no local design paths in project files)
- [ ] T062 Run the whole of `quickstart.md` (A–F) in the desktop app on Windows, and in the server build for A and F. Record the results in `specs/075-desktop-browser/quickstart.md`.
  - Windows desktop run done and recorded. Open: A and F against a server build (A ran over the app's web access), and B4, F1, F2.
- [X] T063 Lint and test with zero warnings:
  - `cargo clippy --workspace --all-targets` (Linux or WSL);
  - `cd app && cargo clippy --all-targets`;
  - `cargo test --workspace`;
  - `cd app && cargo test`;
  - `just web-check`, with no new `lint:tokens` findings.
  Format only the lines written; never `cargo fmt` the workspace.
  - `cargo test --workspace` ran in parts: core, HTTP, schema, derive and fleet on Windows, the `vizier` crate on Linux.

## Revision (2026-12-08): the browser as an addon

Replaces the agent switch of T013, T014, T037 and T049.

- [X] T064 `RuntimeOptions::addons`: a host's own integration kinds, in `crates/vizier-core/src/{runtime,dependencies,integrations/mod}.rs`
- [X] T065 The `web_browser` kind and its logo; remove `tools.browser` and its switch
- [X] T066 Offer the tools by the addon; Forget sign-ins in its settings; Remove forgets them
- [X] T067 Sweep the sign-ins of agents without the addon, and check it all in the desktop app

## Revision (2026-12-08): taking over

- [X] T068 Offer take over by clicking the picture, and a close icon on the card (`BrowserCard`)
- [X] T069 Try showing the browser inside the app, then remove it: one behaviour on every platform (`trials.md` §5, `research.md` R16)
- [X] T070 Drop the card's bigger view; take over is a hand icon, over a blurred picture on hover
- [X] T071 Mute and unmute, in `app/src-tauri/src/browser/sound.rs` (FR-029a)

---

## Dependencies & execution order

### Phases

- **Setup (1)**: T001 needs the person's answer about `dummyplug`; T002–T004 can start at once.
- **Foundational (2)**: after Setup. **Blocks all stories.** T005 → T006 → T007; T008 is independent of T005–T007; T009 → T010; T011 and T012 after their code; T013 and T014 are independent of the files work.
- **US1 (3)**: after Phase 2. It is the MVP.
- **US2 (4)**: after US1's card and manager (T023, T026, T030, T034, T036).
- **US3 (5)**: only needs Phase 2. It can run beside US1.
- **US4 (6)**: after US1's manager and tools (T023, T025).
- **Polish (7)**: after the stories it documents. T061 can be done any time.

### Within User Story 1

- Driver (T017) → page eval (T018) → tools (T025) → commands (T026) → transport (T028) → registrations (T030).
- Pictures (T019 → T020/T021/T022) before T025.
- Manager (T023) and guards (T024) before T025.
- Design components (T034, T035) before the card render (T036).
- `clientTools.ts` placement and files (T029) before T030, T033 and T036.

## Parallel opportunities

- Setup: T003 runs beside T002 and T004.
- Phase 2: T011, T012, T013 and T014 are separate files.
- US1:
  - the three picture shims (T020, T021, T022);
  - the two design components (T034, T035);
  - the driver tests (T015) beside the manager tests (T016).
- US3 (T050–T052) runs entirely beside US1.
- US2: the design states (T046) beside the app hand-off (T041, T042).
- Polish: T058, T059 and T060.

## Parallel example: User Story 1

```text
Together, after T019:
  T020 Windows picture in app/src-tauri/src/browser/picture/windows.rs
  T021 macOS picture in app/src-tauri/src/browser/picture/macos.rs
  T022 Linux picture in app/src-tauri/src/browser/picture/linux.rs

Together, once Phase 2 is done:
  T034 BrowserCard in design/src/components/BrowserCard/
  T035 BrowserPages in design/src/components/BrowserPages/
  T017 page driver in app/src-tauri/assets/browser/driver.js
```

## Implementation strategy

### MVP first (User Story 1)

1. Phase 1, then Phase 2: files on client tool results and the switch.
2. Phase 3: browse, read, act and screenshot, with the live card under the trail and the closed line.
3. Stop and check: quickstart B and C in the desktop app.

### Incremental delivery

1. Phase 2 alone is shippable: any client tool can hand back files (check with US3's e2e, T050).
2. Add US1: the MVP browser.
3. Add US2: take over, hand back, sign-ins per agent.
4. Add US4: downloads, tabs, limits, idle close.
5. Polish: docs, test site, full quickstart, lint.

## Notes

- Commit after each task or logical group, with conventional commits (`feat(app): …`, `feat(client-tools): …`, `test(…)`, `docs(…)`). Run `just commit` only once the submodule branches exist.
- Every UI piece is built in `design/` with a story before `webui/` uses it.
- Comments explain why, and never cite spec or task ids.
- Never edit `legacy/`. Only `webui/app/api/transport/` may import `@tauri-apps/*`.
