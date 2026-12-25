# Tasks: Remote mode

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [frames](contracts/client-host-frames.md), [app and WebUI](contracts/app-and-webui.md), [quickstart.md](quickstart.md)

Tests are included: the constitution requires them to pass, plus an end-to-end dummyplug check. Never run `cargo fmt` on the workspace. Comments cite no spec or task ids.

**[maintainer]** marks what an agent cannot do alone: locking a real screen, approving a design.

## Phase 1: Setup

**Purpose**: settle the two things that can still change the design.

- [X] T001 Run `just checkout 095-remote-mode` for matching submodule branches, then record the baseline of `cargo test -p vizier-core -p vizier-http`, `just web-check` and `just app-test`, noting any failure that exists already. *Baseline: WebUI clean (the viewer tests time out under load and pass alone), root workspace clean except `a_turn_looks_the_same_over_the_socket_and_the_dispatcher`, which fails about 4 runs in 10 on frame order. The app was already edited, so it has no baseline of its own.*
- [X] T002 [P] Write the five-minute browsing script and local test page for quickstart step 1 in `specs/095-remote-mode/locked-screen/`: it repeats open, read, click and screenshot, and records each call's time and whether the picture is blank
- [ ] T003 **[maintainer]** Run T002 with today's app on Windows, macOS and Linux (X11 and Wayland), locked and with the display asleep; write the results into R12 of `specs/095-remote-mode/research.md`. If any system fails, try R12's fallbacks and settle FR-013 before T027
- [X] T004 [P] Draw the four missing states in `specs/095-remote-mode/remote-mode.html`: replacing another host, web access needed, quitting, switching account or signing out. Light and dark, phone width where it applies
- [X] T005 **[maintainer]** Approve T004; then add the button, panel, host line and sidebar mark to the rules in `DESIGN.md`

**Checkpoint**: no UI task starts before T005. Phase 2 does not depend on either and can start now.

## Phase 2: Foundational

**Purpose**: a turn can use tools from two connections, and the server knows a conversation's host. Blocks every story.

- [X] T006 In `crates/vizier-core/src/agents/client/mod.rs`, give each `ClientEntry` its own `ClientLink` and a `lent` flag; `ClientTools::resolve` takes a list of (binding, link, lent), names all tools together with earlier ones first, and drops a lent tool with the category and name of one already there; `announce` tells each socket only its own tools; the display event names the socket that answers. Adapt the callers in `crates/vizier-core/src/agents/agent/mod.rs` and `crates/vizier-core/src/agents/agent/system_prompt/sandbox.rs`. Unit tests: two links, a duplicate, one link behaves as before
- [X] T007 In `crates/vizier-core/src/agents/client/connection.rs` and `relay.rs`, add `lending` to `ClientConnection`, a `lent` flag on `register` and `Relay::Call` (`#[serde(default)]`), and `revoke()`, which ends waiting lent calls with `remote_off`, sends `client_tool_cancelled` for each and refuses later ones; own calls are untouched. Add `Relay::Revoke` for a connection on another node. Unit tests, one of them over the bus from another node
- [X] T008 In `crates/vizier-core/src/agents/client/mod.rs`, for lent calls: never defer, put `lent: true` on the call frame, and tell `host_offline` (nothing sent) from `host_lost` (sent, no answer) with the contract's texts; the stored outcome stays `disconnected`. Unit test each ending
- [X] T009 [P] Add `VizierRequest.borrower` (`serde(skip)`, `schemars(skip)`, schema ignored) in `crates/vizier-core/src/schema/request.rs` and carry it in `RequestWire` in `crates/vizier-core/src/transport/wire.rs`; test that it survives the wire and is not read from a client's JSON
- [X] T010 Create `crates/vizier-core/src/agents/client/host.rs`: the record of data-model.md on `bus.state` with `claim` (`cas`, refused as `host_taken`), `beat`, `offline`, `release` and `get`, field checks, and the rule that only the named connection refreshes it or marks it offline. Unit tests: every arrow of the state diagram, two claims at once, a late close after a replacement
- [X] T011 [P] Add `SessionFrame::ClientHost` in `crates/vizier-core/src/transport/mod.rs`, and `ServerFrame::ClientHost` and `ClientToolCall.lent` in `crates/vizier-core/src/transport/frames.rs`, as in the frames contract; round-trip tests
- [X] T012 In `VizierAgent::chat` (`crates/vizier-core/src/agents/agent/mod.rs`), when the request has a `borrower`, read the record; if its `user_id` matches and it is connected, resolve its binding as lent after the sender's; skip it when both are the same connection. Depends on T006, T009, T010
- [X] T013 In `crates/vizier-http/src/topic.rs`, clear `borrower` in `stamp_on_receipt` and set it for `Jwt` and `Desktop` callers on the request kinds that take client tools, question answers included (`answer_turn` in `crates/vizier-http/src/api/v1/agents/channel.rs`). Set it for live voice turns too, through `LiveVoiceSession::set_client` in `crates/vizier-core/src/live_voice/session.rs`. Unit tests for each caller kind
- [X] T014 In `crates/vizier-http/src/topic.rs`, handle `client_host` `on`, `beat` and `off` with the contract's refusals, publish the state on each, send the current state to a socket that opens, mark the host offline in `close()`, and call `revoke()` on `off` and on replacement, also when that connection is on another node. Tests in `crates/vizier-http/tests/topic.rs`. Depends on T007, T010, T011
- [X] T015 Raise `API_VERSION` to 1.4 in `crates/vizier-http/src/lib.rs`, run `just api-lock`, regenerate the proto with `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`, and update `webui/app/api/schema.d.ts`. Depends on T011, T014
- [X] T016 Add dummyplug tests in `crates/vizier-core/tests/dummyplug_e2e.rs`: a second client of the same person calls a lent tool and the host answers; another user id, a request without a borrower (task, API key) and a turned-off host get none. Depends on T012, T014. *Done through the gateway in `crates/vizier-http/tests/topic.rs` (real frames, sockets and agent); the other person and the API key are unit tests in `host.rs` and `topic.rs`, because no other person can open the conversation.*

**Checkpoint**: two scripted WebSocket clients can lend and borrow a tool. No UI yet.

## Phase 3: User Story 1 - Use the computer's browser from the phone (P1) 🎯 MVP

**Goal**: turn remote mode on for a chat, and use the browser from another device.

**Independent test**: quickstart step 2.

- [X] T017 [P] [US1] In `webui/app/lib/clientTools.ts`, add `device` to the registration, and `signal` and `lent` to the call context; mark the tools in `webui/app/lib/clientTools/browser.ts` (`Web browser`, remote) and `webui/app/lib/clientTools/computer.ts` (`Companion`, not remote, with the request to share); add `remoteTools(agentId)`, which returns the declarations to lend. Tests in `webui/app/lib/clientTools.test.ts`: an unmarked tool is never lent
- [X] T018 [P] [US1] Add the `client_host` frames and `lent` to `webui/app/api/frames.ts`, with a parsing test
- [X] T019 [P] [US1] Create `app/src-tauri/src/remote.rs`: `remote_host` (`host_id` kept in `app/src-tauri/src/settings.rs`, name through `gethostname` without `.local`), `remote_hosting` and its count
- [X] T020 [P] [US1] Create `app/src-tauri/src/awake.rs` with one function per system as in research R11 and the `remote_awake` command; add the features to `app/src-tauri/Cargo.toml`. The hold ends when it is dropped
- [X] T021 [P] [US1] In `app/src-tauri/src/browser/manager.rs` and `commands.rs`, add `browser_cancel`: checked before input is sent and while waiting for a page, never between a press and its release; `end_call` always runs. Test a cancelled wait, and that a cancelled click leaves no button held
- [X] T022 [US1] Register the new commands for the main window in `app/src-tauri/src/shell.rs` and `app/src-tauri/capabilities/main.json`, and expose them in `webui/app/api/transport/common.ts` and `tauri.ts`. Depends on T019, T020, T021
- [X] T023 [US1] Create `webui/app/stores/remote.ts`: turning on and off, a beat every 15 s, `on` again after a reconnect or `host_unknown`, stopping when another `host_id` takes over, removing its own leftover record, and holding the computer awake while anything is hosted. Turning off refuses and cancels first, then sends `off`. Tests in `webui/app/stores/remote.test.ts`. Depends on T017, T018, T022
- [X] T024 [US1] In `webui/app/stores/turns.ts`, keep a hosted conversation's socket when the person leaves it (`close`, `dropIfDone`, the reopen path); abort a call's `signal` on `client_tool_cancelled`; refuse a lent call that is not hosted or not marked remote. In `webui/app/lib/clientTools/browser.ts`, pass the abort on to `browser_cancel`. Tests in `webui/app/stores/turns.test.ts`. Depends on T023
- [X] T025 [P] [US1] In `design/`, add the `remote` icon (`src/icons/map.ts`), the button to `src/components/Composer/Composer.tsx` beside the companion's, and a new `src/components/RemotePanel/` with Turn on and Turn off; stories in both themes. Needs T005
- [X] T026 [US1] Create `webui/app/screens/chat/useRemoteToggle.ts` and use it in `webui/app/screens/chat/Composer.tsx` and `ChatView.tsx`: shown as the contract says, the panel through `useDismiss`. Depends on T023, T025
- [ ] T027 [US1] Create `app/src-tauri/tests/remote_mode.rs`: an app host and a second client, against the embedded engine and a server account; a lent browser call, Stop from the second client, and the window on another chat. Depends on T003, T024

**Checkpoint**: usable on its own. Release it only together with story 2.

## Phase 4: User Story 2 - Know what is lent, and take it back (P1)

**Goal**: the person sees what is lent, always, and can end it at once.

**Independent test**: quickstart step 3.

- [X] T028 [P] [US2] In `design/src/components/RemotePanel/`, add the rows for lent tools and tools that stay, the notes on sleep and on web access, and the question before replacing a host; stories for each. Needs T005
- [X] T029 [US2] In `webui/app/screens/chat/useRemoteToggle.ts`, fill the panel from the `device` marks of the tools this agent is offered, show web access when it is off or local only on This computer (with a link to its setting), handle `host_taken` with `replace`, and say when the system refused to stay awake. Depends on T026, T028
- [X] T030 [US2] When the agent's connection is turned off or disallowed, lend without that tool from the next message: send `on` again when `useAddons` changes, and turn off when nothing is left. In `webui/app/stores/remote.ts`, with a test
- [X] T031 [P] [US2] Mark hosted conversations in the sidebar: the mark in `design/src/components/NavItem/` with a story, used in `webui/app/screens/shell/AgentConversations.tsx`. Needs T005. *The rows are drawn by `Shell/SessionList.tsx`, so the mark is there.*
- [X] T032 [US2] Ask before ending remote mode by Quit (tray, window close without close-to-tray, installing an update), switching account, signing out, removing the account or restarting the engine: `quit` and the account commands in `app/src-tauri/src/shell.rs`, the dialog in `webui/app/screens/accounts/AccountDialogs.tsx`. Then send `off`, waiting at most 1 s. A page reload sends `off` too. Depends on T022, T023
- [X] T033 [US2] Extend `app/src-tauri/tests/remote_mode.rs`: turning off ends a running lent call and refuses the next one of the same script within 1 s; `computer_*` is never offered to the second client; an unscoped API key is offered nothing. *The API key is a unit test in `crates/vizier-http/src/topic.rs`.*

**Checkpoint**: stories 1 and 2 together are the first release.

## Phase 5: User Story 3 - Know what the other device can use (P2)

**Goal**: other devices name the computer and notice when it is gone; so does the agent.

**Independent test**: quickstart step 4.

- [X] T034 [P] [US3] Create `design/src/components/HostLine/` (connected, offline; phone and wide) with stories. Needs T005
- [X] T035 [US3] In `webui/app/stores/remote.ts`, keep what `client_host` frames say of each open conversation and count it as offline after `fresh_ms` without another; tests with fake timers
- [X] T036 [US3] Draw the line above the message box in `webui/app/screens/chat/ChatView.tsx`, on every device but the host. Depends on T034, T035
- [X] T037 [US3] In `crates/vizier-core/src/agents/client/host.rs` and `crates/vizier-core/src/agents/agent/mod.rs`, add the connected or offline note to the turn's client context, outside the client's own limit of notes, and not for a message from the host itself. Unit tests, and a dummyplug `context` check in `crates/vizier-core/tests/dummyplug_e2e.rs`
- [X] T038 [US3] Extend `app/src-tauri/tests/remote_mode.rs`: the host's connection cut during a call gives `host_lost` and the step runs once; after a reconnect the next message has the tools

**Checkpoint**: a sleeping laptop explains itself.

## Phase 6: User Story 4 - Meet a step only the computer can do (P2)

**Goal**: other devices say where a sign-in must be done, and can skip it.

**Independent test**: quickstart step 5.

- [X] T039 [P] [US4] In `design/src/components/BrowserCard/`, add the waiting state for another device: the request, the computer's name, Skip, no Take over; story. Needs T005
- [X] T040 [US4] In `webui/app/lib/browser/handoff.ts`, let `decline` save its state and tell the agent without a desktop shell, only while the saved state is `waiting`; tests
- [X] T041 [US4] In `webui/app/screens/chat/client/BrowserTurnCard.tsx`, draw T039's state on devices without the browser, and release the host's browser when the saved state becomes `declined` elsewhere. Depends on T035 for the name, T039, T040

**Checkpoint**: all stories work.

## Phase 7: Polish

- [X] T042 [P] Write `docs/src/app/remote-mode.md` (what is lent and to whom, the warning about signed-in accounts, staying connected, what needs the computer) and link it in `docs/src/SUMMARY.md` and `docs/src/app/browser.md`
- [X] T043 [P] Document the frames, `lent` and the errors in `docs/src/api-integration/client-tools.md`
- [X] T044 [P] Update `docs/architecture/tools.md` (two links, borrowers), `docs/architecture/desktop.md` (hosting, awake, cancelling), `docs/feature-map.md`, and add the rule "a client tool is lent only by its mark, and only to its person" to `CLAUDE.md`
- [X] T045 Run `cargo clippy --workspace --all-targets` and the same in `app/`, `cargo test --workspace`, `just web-check` and `just app-test`; confirm `proto_in_sync` and `every_operation_served` pass and that comments hold no spec or task ids
- [ ] T046 Walk quickstart steps 2 to 6 against a running binary with a dummyplug agent on this machine, in both themes; note the results in `specs/095-remote-mode/quickstart.md`. *The phone's side is walked; the app's window is still to do (see the results).*
- [ ] T047 **[maintainer]** Repeat quickstart steps 2 to 6 on the other two systems, and the eight-hour check of SC-007; note the results in `specs/095-remote-mode/quickstart.md`

## Dependencies

- T001 first. T002 → T003. T004 → T005 → every `design/` task (T025, T028, T031, T034, T039).
- Phase 2: T006 → T007 → T008 (shared files); T009, T010 and T011 beside them; then T012, T013 → T014 → T015 → T016.
- Story 1 needs phase 2. Stories 2 and 3 need story 1's store (T023). Story 4 needs T035 from story 3.
- T027, T033 and T038 share one test file, so they run in that order.
- Polish comes last.

## Parallel

- **Now**: T002, T004 and phase 2 (T006, T009, T010, T011).
- **Story 1**: T017, T018, T019, T020, T021 and T025 touch different files.
- **Story 2**: T028 and T031. **Story 3**: T034 with T035 or T037. **Story 4**: T039 with T040.
- **Polish**: T042, T043 and T044.

## Implementation strategy

1. Phase 1's questions and phase 2 side by side: the server part holds whatever the locked screen shows.
2. Stories 1 and 2 are the first release. Story 1 works alone, but lending a signed-in browser without showing what is lent should not ship.
3. Story 3, then story 4, each a release of its own.
