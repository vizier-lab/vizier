# Tasks: Companion mode

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

Paths are from the repository root. `app/` = `app/src-tauri/src/`, `comp/` = `app/src-tauri/src/companion/`, `core/` = `crates/vizier-core/src/`, `ui/` = `webui/app/`.

Rules for every task: `CLAUDE.md` applies (never `cargo fmt` the workspace, clippy at zero in both workspaces, no spec or task ids in comments, only `ui/api/transport/` talks to Tauri, no screen content in logs). System code lives only in `comp/platform/`.

**[M]** marks a task the maintainer does by hand, on macOS, Linux and, by their decision of 2026-12-23, Windows. Work goes on without waiting for it, but nothing there is reported as working before it is done, and fixes from it come first.

Tests are included because the plan asks for them: the rules in Rust are the safety of this feature.

## Phase 1: Setup, proof and mockups

**Purpose**: Prove the risky parts before building on them, and finish the design.

- [X] T001 Add the per-system dependencies of research R2 to `app/src-tauri/Cargo.toml` (target-specific, `tauri-plugin-global-shortcut` behind `shell`), and check with `cargo tree -d` which versions are doubled
- [X] T002 Add `libpipewire-0.3-dev` and `libclang-dev` to `install-app` in `justfile`, the README's list, and the app jobs of `.github/workflows/ci.yml` and `.github/workflows/release.yml`
- [X] T003 Write `comp/platform/mod.rs`: the `Desktop` and `Borrowed` traits and their types, as in `contracts/app.md`
- [X] T004 Write `app/src-tauri/examples/companion_probe.rs`: on any system, print what is allowed, list the windows of programs it is told to look at, and with `--try` read and act on a test window while sampling the pointer and front window
- [X] T005 Prove on Windows in a throwaway branch of `app/shell.rs`: a second window stays on top, is off the taskbar, and is shown again without taking focus; small windows let clicks through, never take focus, and can be cut to a cursor's shape. Record the results in `specs/091-companion-mode/research.md` (R5 to R7)
- [X] T006 Prove on Windows, in the probe: a borrowed step tells the person's input from its own, stops when they act, releases all keys, and puts the pointer and front window back. Record in `specs/091-companion-mode/research.md` (R13)
- [ ] T007 [M] Measure ten everyday programs on Windows with the probe for reading, acting and borrowing, and fill in the Windows column in `specs/091-companion-mode/quickstart.md`. Ask before using any program that holds the person's own data
- [X] T008 [P] Mock up what is not drawn yet in `specs/091-companion-mode/companion-mode.html` and `mockups/computer-companion.html`: the request to borrow and the notice while it lasts, permission requests, "not possible on this system", server needs an update, a shortcut already taken
- [ ] T009 Get T008 approved, and settle with the maintainer from T005 to T007 whether story 2 ships together with story 1; note both in `specs/091-companion-mode/plan.md`
- [ ] T010 [M] Run the probe (`cargo run --example companion_probe`) on macOS, Linux X11 and Linux Wayland, and send back its output; record it in `specs/091-companion-mode/research.md` (R3, R4, R13)

**Checkpoint**: The approach is confirmed on Windows, the maintainer has the probe, and every screen has a mockup.

---

## Phase 2: Foundational

**Purpose**: The connection, the island's window and the session. Nothing is seen yet. Blocks every story.

### The engine

- [X] T011 [P] Add the kind `computer_use` in `core/integrations/kinds/computer_use.rs` with the settings `click_and_type` and `borrow_input`; register it in `core/integrations/kinds/mod.rs` and `core/integrations/mod.rs`, and leave it out of the tool-name test there as `web_browser` is
- [X] T012 [P] Add its logo in `design/src/components/IntegrationLogo/brands.ts` and its tool list in `ui/lib/integrations.ts`; check that its settings form reads well in `ui/screens/integrations/AddonForm.tsx`

### The app

- [X] T013 Make `app/shell.rs` safe for a second window: `on_window_event` closes topics and hides or quits only for `main`; `desktop://reload` and `desktop://navigate` go to `main` only
- [X] T014 [P] Add `app/src-tauri/capabilities/companion.json` with only events and window dragging, and let the `companion` window call the `browser_*` commands in `app/browser/commands.rs`; test in `app/browser/guard.rs` that agent windows are still refused
- [X] T015 Write `comp/session.rs`: the session and its states from `data-model.md`, with unit tests for each transition, one session at a time, and ending clearing everything
- [X] T016 Write `comp/window.rs`: build the island hidden, show it on the monitor in use, show it without activating, resize and hide it
- [X] T017 (the shortcut was removed on 2026-12-23, for a separate spec) Write `comp/shortcut.rs`: the global shortcut through the plugin, the Wayland portal through `ashpd`, and a clear reason when it cannot be set; add `companion.shortcut` to `app/settings.rs`
- [X] T018 Write `comp/commands.rs` with `companion_status`, `companion_open`, `companion_end`, `companion_hide` and `companion_size`, the `companion://changed` event, and which window may call what; register them in both handler lists of `app/shell.rs`
- [X] T019 End the session on account switch, sign-out, quit and screen lock, in `app/shell.rs` and `comp/session.rs`
- [X] T020 Add Companion and the green sharing dot to the tray menu and icon in `app/shell.rs`

### The island

- [X] T021 [P] Build the island in `design/src/components/Island/` with stories for every state of the mockup, from the existing Composer, QuestionSet and VoiceRecorder parts
- [X] T022 Add the companion commands and events to `ui/api/transport/common.ts` and `ui/api/transport/tauri.ts`, and a store in `ui/stores/companion.ts`
- [X] T023 Add the route `companion` outside `AppShell` in `ui/routes.ts`, with `ui/routes/companion.tsx` and `ui/screens/companion/Island.tsx`: the conversation, composer, activity line, agent picker (agents with Computer on; another agent starts a new conversation), hide, end and Escape
- [X] T024 (removed with it) Add the shortcut row to `ui/routes/settings-desktop.tsx`
- [X] T025 [P] Test the island's states in `ui/screens/companion/island.test.ts`: × hides while working and ends otherwise, and a hidden island comes back when the agent finishes or needs the person

**Checkpoint**: The shortcut, tray and Escape work; a person can chat with an agent in the island, and closing it never disturbs the main window's conversations.

---

## Phase 3: User Story 1 - Ask about what is on screen (Priority: P1) 🎯 MVP

**Goal**: Share windows, ask about them, and see where to look.

**Independent Test**: Share a window, ask where a setting is, and get an answer and a mark. A window that is not shared never reaches the agent.

### Rules and tools

- [X] T026 [US1] Write `comp/platform/fake.rs`: a desktop with scripted windows, controls and failures, for tests
- [X] T027 [US1] Write `comp/outline.rs`: controls to text, refs never reused, limits of 400 controls and 20,000 characters, password values dropped; unit tests for each
- [X] T028 [US1] Write `comp/rules.rs` for looking and pointing: nothing without a shared item, `stale_ref` when a control changed, and Vizier's own windows never listed; tests against the fake for `not_shared`, `stale_ref`, `not_visible` and `ended`
- [X] T029 [US1] Write `comp/tools.rs` and `companion_call` in `comp/commands.rs` for `look`, `point` and `wait`, with results and errors as in `contracts/tools.md`
- [X] T030 [US1] Add `companion_windows`, `companion_share`, `companion_unshare` and `companion_permission` to `comp/commands.rs`; the entire screen and single windows exclude each other

### The three systems

- [X] T031 [P] [US1] `comp/platform/windows.rs`: list, read (with `AutoSetFocus` off, on a thread of its own), place and picture
- [X] T032 [P] [US1] `comp/platform/macos.rs`: the same through the accessibility functions and Core Graphics, with both permissions checked and opened
- [X] T033 [P] [US1] `comp/platform/atspi.rs`: read controls on Linux, shared by X11 and Wayland
- [X] T034 [US1] `comp/platform/x11.rs`: list windows, place and picture through `x11rb`, and match them to AT-SPI programs
- [X] T035 [US1] `comp/platform/wayland.rs`: the ScreenCast portal when a picture is taken, one frame per picture through `pipewire`, and `place` answering that it is not possible
- [X] T036 [US1] Paint over Vizier's own windows in pictures of the entire screen, in `comp/tools.rs`, with a test on a made-up picture

### What is drawn on screen

- [X] T037 [US1] Write `comp/overlay.rs`: the outline of shared items and marks with labels, in small click-through windows that follow or disappear with their control
- [X] T038 [US1] Move the island aside when a mark would be under it, in `comp/window.rs`, with unit tests for the geometry

### The island

- [X] T039 [US1] Build the choice of what to share in `ui/screens/companion/Choose.tsx`: pictures and names, several windows, and the entire screen with its warning
- [X] T040 [US1] Show shared items as chips with ×, permission requests and "not possible here" in `ui/screens/companion/Island.tsx`
- [X] T041 [US1] Declare `computer_look`, `computer_point` and `computer_wait` on the island's conversation only, in `ui/lib/clientTools/computer.ts`, with pictures uploaded as the browser does, activity lines, and the client context note
- [X] T042 [US1] Test in `ui/lib/clientTools/computer.test.ts` that the tools are declared only by the island and only for agents with the connection on
- [X] T043 [US1] Test end to end in `app/src-tauri/tests/companion.rs` with a `dummyplug` agent and the fake desktop: quickstart rows 1 to 3, 10 and 11
- [ ] T044 [M] [US1] Walk quickstart (`specs/091-companion-mode/quickstart.md`) rows 1 to 3 and hand steps 1 to 5 and 8 on Windows
- [ ] T045 [M] [US1] Hand steps 1 to 5 and 8 of `specs/091-companion-mode/quickstart.md` on macOS and Linux

**Checkpoint**: Looking and pointing work by themselves and could be released.

---

## Phase 4: User Story 2 - Let the agent do it (Priority: P1)

**Goal**: The agent does the work after one permission, without the person's mouse; borrowing is the backup.

**Independent Test**: The agent fills in several fields in a window behind, while the person types elsewhere undisturbed. A deletion is asked about first.

### Without the person's mouse

- [X] T046 [US2] Extend `comp/rules.rs`: control once per session, `effect` and the word list (English and Indonesian), unnamed controls asked about, passwords refused, and Stop checked right before each action; one test per rule and per error code
- [X] T047 [US2] Add questions that wait inside a call, up to 10 minutes, in `comp/session.rs`, with `companion_answer`, `companion_stop` and the `companion://question` event in `comp/commands.rs`
- [X] T048 [US2] Add `act` and `ask_step` to `comp/tools.rs`; `ask_step` goes on by itself when the marked control or its window changes
- [X] T049 [P] [US2] `act` in `comp/platform/windows.rs`
- [X] T050 [P] [US2] `act` in `comp/platform/macos.rs`
- [X] T051 [P] [US2] `act` in `comp/platform/atspi.rs`
- [X] T052 [US2] Draw the agent's cursor with its name in `comp/overlay.rs`
- [X] T053 [US2] Build the questions for control, sending, deleting and "Your turn" in `ui/screens/companion/Asks.tsx`, and the one-line working state with Stop in `ui/screens/companion/Island.tsx`
- [X] T054 [US2] Declare `computer_act` (only with `click_and_type` on) and `computer_ask_step` in `ui/lib/clientTools/computer.ts`; Stop also ends the agent's turn
- [X] T055 [US2] Test on a real Windows desktop in `app/src-tauri/tests/companion_windows.rs` (`COMPANION_DESKTOP=1`): acting on a window behind changes neither the pointer nor the front window, and Stop holds within half a second
- [X] T056 [US2] Extend `app/src-tauri/tests/companion.rs` with quickstart rows 4 to 7

### Borrowing

- [X] T057 [US2] Extend `comp/rules.rs` for borrowing: its own permission once per session, only after `cannot_act` on that control, only to a shared window, Enter and Delete asked about unless explained, `no_borrowing` and `wrong_window`; tests with the fake, including that nothing stays held down after success, failure and Stop
- [X] T058 [P] [US2] `borrow` in `comp/platform/windows.rs` with `SendInput`
- [X] T059 [P] [US2] `borrow` in `comp/platform/macos.rs` with `CGEventPost`
- [X] T060 [P] [US2] `borrow` in `comp/platform/x11.rs` with XTest
- [X] T061 [US2] `borrow` in `comp/platform/wayland.rs` through the RemoteDesktop portal, only if T010 showed that the person taking over can be noticed; otherwise answer that it is not possible
- [X] T062 [US2] Add `computer_input` to `comp/tools.rs` and `ui/lib/clientTools/computer.ts`, declared only when both switches are on and the system allows it
- [X] T063 [US2] Build the request to borrow and the notice while it lasts in `ui/screens/companion/Asks.tsx` and `ui/screens/companion/Island.tsx`
- [X] T064 [US2] Extend `app/src-tauri/tests/companion.rs` with quickstart rows 8 and 9, and `app/src-tauri/tests/companion_windows.rs` with a borrowed step that is interrupted and one that is not
- [ ] T065 [M] [US2] Walk quickstart (`specs/091-companion-mode/quickstart.md`) rows 4 to 9 and hand steps 6, 7, 9 and 10 on Windows
- [ ] T066 [M] [US2] Hand steps 6, 7, 9 and 10 of `specs/091-companion-mode/quickstart.md` on macOS and Linux

**Checkpoint**: The agent works in a window behind; borrowing asks first and gives way at once.

---

## Phase 5: User Story 3 - Move between chat and companion mode (Priority: P2)

**Goal**: One conversation, in the chat or in the island.

**Independent Test**: Open companion mode from a chat, exchange a message, end it, and read everything back in the main app.

- [X] T067 [P] [US3] Add the `square-mouse-pointer` icon to `design/src/icons/map.ts`
- [X] T068 [US3] Add the companion button beside Share in `ui/screens/chat/ConversationHeader.tsx`: lit while on, ends the mode when pressed again, only in the desktop app and for agents with Computer on
- [X] T069 [US3] Show "This conversation is open in the island" in `ui/screens/chat/ChatView.tsx`
- [X] T070 [US3] Declare `computer_request` in the main window in `ui/lib/clientTools/computer.ts`, with its card (**Choose window**, **Not now**) and a next message that says what the person did
- [X] T071 [US3] Draw what was looked at and done, with its pictures, when a conversation is read back, in `ui/lib/clientTools/computer.ts`; other devices show the same record
- [X] T072 [US3] Test the button, card and banner in `ui/lib/companion.test.ts`, and quickstart row 12 in `app/src-tauri/tests/companion.rs`

**Checkpoint**: Both ways in work, and there is one history.

---

## Phase 6: User Story 4 - The same with a server's agent (Priority: P2)

**Goal**: No difference for the person between This computer and a server.

**Independent Test**: The tests of stories 1 to 3 against `just run` as a server account.

- [X] T073 [US4] Say that the server needs an update when it does not list `computer_use`, in `ui/stores/companion.ts` and `ui/screens/companion/Island.tsx`
- [X] T074 [US4] Name the server in the island, and say in `ui/screens/integrations/AddonForm.tsx` where text and pictures are saved
- [X] T075 [US4] Halt the work when the connection to the server is lost, and say so in the island, in `comp/session.rs` and `ui/screens/companion/Island.tsx`
- [ ] T076 [M] [US4] Run the end-to-end cases of `app/src-tauri/tests/companion.rs` against a remote backend too, as `app/src-tauri/tests/remote.rs` does, with an older server and a dropped connection

**Checkpoint**: Quickstart rows 1 to 12 give the same results on both.

---

## Phase 7: User Story 5 - Talk instead of type (Priority: P3)

**Goal**: Voice messages and live voice from the island.

**Independent Test**: Record a message and hold a live conversation about a shared window.

- [ ] T077 [M] [US5] Let the island's page use the microphone in `comp/window.rs`, on each system as the main window does
- [X] T078 [US5] Connect the recorder in `ui/screens/companion/Talk.tsx`, shown or hidden as in chat. Live calls are left out: their turns carry no client tools (research R14)
- [ ] T079 [M] [US5] Try both on macOS and Linux with step 5 of `specs/091-companion-mode/quickstart.md`

**Checkpoint**: All stories work.

---

## Phase 8: Polish and cross-cutting

- [X] T080 [P] Write the user page `docs/src/app/companion.md` and link it in `docs/src/SUMMARY.md`: how to open it, what the agent can see, what is saved and where, borrowing, what each system cannot do, and the macOS permissions after an update
- [X] T081 [P] Write `docs/architecture/companion.md`, link it from `docs/architecture/README.md` and `CLAUDE.md`, and add the feature to `docs/feature-map.md`
- [X] T082 [P] Update `DESIGN.md` with the island's rules
- [ ] T083 [M] Measure the island's opening time (under 1 second) and Stop (under half a second) on Windows, and fix what is over, in `comp/window.rs` and `comp/session.rs`
- [X] T084 Review the safety rules once as a whole in `comp/rules.rs` and `comp/commands.rs`: what a hostile page, a hostile window title and a mistaken agent can reach
- [X] T085 Lint hygiene: zero clippy warnings in both workspaces, `just web-check` clean, no spec or task ids in comments, in every file this feature touches under `comp/`, `ui/` and `design/src/`
- [ ] T086 [M] Run `cargo test --workspace`, `just app-test` and `just web-check`, and walk all of `specs/091-companion-mode/quickstart.md` on Windows with a `dummyplug` agent
- [ ] T087 [M] Full checklist of `specs/091-companion-mode/quickstart.md` on macOS and Linux, with the program list filled in

---

## Dependencies

- **Phase 1** comes first. T010 does not block Phase 2, but it does block T061, and its findings feed T032 to T035.
- **Phase 2** blocks every story.
- **US1** needs only Phase 2. **US2** needs US1 (it acts on what was read). **US3** needs US1. **US4** needs US1 to US3 for its full test, though its tasks can start after US1. **US5** needs only Phase 2, and US1 for looking during a call.
- In a story: rules, then tools, then systems, then screen, then end-to-end tests.

```text
Phase 1 ─▶ Phase 2 ─▶ US1 ─┬─▶ US2 ─┬─▶ US4 ─▶ Polish
                           ├─▶ US3 ─┘            ▲
                           └─▶ US5 ──────────────┘
```

## Parallel work

- Phase 2: T011, T012, T014 and T021 touch different files.
- US1: T031, T032 and T033 once T026 to T029 fix the shapes.
- US2: T049 to T051, then T058 to T060.
- US3 and US5 can be done side by side after US1; both edit little of the other's files.

## Implementation strategy

1. **Phases 1 to 3 are the MVP**: ask about a window and be shown where to look. It changes nothing on the person's computer.
2. **Then US2**, first without borrowing. How often borrowing is needed is known by the time it is built.
3. **Then US3, US4, US5.** Each can be left out without breaking the ones before.
4. After phases 2 to 7, leave a commit the maintainer can build, and push it when they say so. Their findings are fixed before the next phase's work goes on.
