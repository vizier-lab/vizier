# Tasks: Agent Access on the Desktop, and Voice Calls That Can Do What Chat Can

**Input**: Design documents from `specs/099-desktop-agent-access/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: Included. FR-006 asks for an automatic check, and the constitution asks for a `dummyplug` end-to-end check of anything an agent can observe.

**Format**: `[ID] [P?] [Story?] Description with file path`. `[P]` means different files and no dependency on an unfinished task. R1 to R12 are the decisions in research.md. None of these ids go into code comments.

---

## Phase 1: Setup

- [X] T001 Run `just install` in this worktree: `design/node_modules` and `webui/node_modules` are missing, the submodules are not initialised, and `crates/vizier-http/build.rs` panics without a WebUI build
- [ ] T002 Record the baseline before any change: `cargo test -p vizier-core live_voice`, `cargo test -p vizier-http`, `cargo test` in `app/`, `just web-check`. Note anything that already fails in the pull request, so it is not taken for a regression (partly: the WebUI before any change, the server crates on the pure move of T004; `app/` was not run before it changed)
- [X] T003 [P] Read `docs/architecture/{live-voice,agents,companion,desktop,webui,tools}.md` before touching those areas, and open `design/mockups/desktop-agent-access.html` in both themes and at 390 px: its render was not checked again after the switches became on by default

---

## Phase 2: Foundational

No task blocks every story. Story 1 depends on nothing but Setup. Stories 3, 4 and 5 build on story 2's record.

---

## Phase 3: User Story 1 - A call can do what chat can (P1) 🎯 MVP

**Goal**: A spoken sentence carries what a typed message would and passes the same checks, in the chat and in the island.

**Independent Test**: For one agent and conversation, compare what the agent is offered and told for a typed message and for a spoken sentence. Apart from the note that the message was spoken, they are the same.

### One admission for typed and spoken messages (server)

- [X] T004 [US1] Move the checks of a typed message out of the receive loop in `crates/vizier-http/src/topic.rs` into `admit(&mut VizierRequest) -> Result<(), refusal>`: model override permission and availability, `check_client_context`, `bind_client_tools`, the borrower, the refusal of attachments that are not uploads, and `file_manager.adopt`. Move only: same order, same error codes and words. `cargo test -p vizier-http` stays green, in a commit of its own (R1)
- [X] T005 [US1] In `crates/vizier-core/src/live_voice/frame.rs`, replace `CallClient` with `SentenceExtras` on `live_voice_utterance_end` (`client_tools`, `client_categories`, `client_context`, `model_override`, `effort_override`, `attachments`, `metadata`, all optional), keep only tools and notes on `live_voice_start`, and add `carried: bool` to the `transcript` control. Update the frame unit tests, including a frame from an older client without extras (contracts/live-voice-sentence.md)
- [X] T006 [US1] In `crates/vizier-core/src/live_voice/session.rs`, make `send_turn` take the admitted request instead of building one with `..Default::default()`, and keep only the call's newest tools and notes as the fallback for sentences without them, including the length-limit path (R2)
- [X] T007 [US1] In `crates/vizier-http/src/topic.rs`, build the sentence's request from its extras and run `admit` before recognition. On refusal send the `error` control and `transcript.submitted = false`, and keep the call open. For a key limited to live voice read only `client_context` (FR-003, FR-008). Set `carried` when the sentence was submitted with its extras (depends on T004, T005, T006)
- [X] T008 [P] [US1] Extend `SPOKEN_TURN_NOTE` in `crates/vizier-core/src/agents/agent/mod.rs` to say aloud what the agent needs when it hands something to the person, and update the test that pins its words (FR-007, R6)

### Tests (server)

- [X] T009 [US1] Parity test in `crates/vizier-http/tests/live_voice_frames.rs`: send the same extras typed and spoken, compare the two requests as the agent receives them, and destructure `VizierRequest` without `..`, so that a new field does not compile until someone decides on it. Only the fields the contract names may differ (FR-006, SC-001; depends on T007)
- [X] T010 [US1] Tests in `crates/vizier-http/tests/live_voice_session.rs`: each refusal in the contract's table gives the typed message's words, submits nothing, and leaves the call running for the next sentence; a limited key gets no tools, model, files or references; a sentence without extras uses the newest tools and notes, but never an earlier sentence's model, files or references (depends on T007)

### One set of extras for typed and spoken messages (client)

- [X] T011 [P] [US1] Create `webui/app/lib/messageExtras.ts` with `messageExtras({ agentId, topicId, choice, attachments, references })`, use it in `request()` in `webui/app/stores/turns.ts`, and add `webui/app/lib/messageExtras.test.ts`. What a typed message sends does not change (FR-001, R1)
- [X] T012 [US1] In `webui/app/lib/liveVoice/{frames,session,outbox}.ts`, send the extras on every `live_voice_utterance_end`, read when the sentence ends (FR-002), and read `carried` from the transcript. Make the source of the extras a required argument, so that a caller can't leave it out as the chat does today. Update `session.test.ts` and `outbox.test.ts` (depends on T011)
- [X] T013 [US1] Upload files as soon as they are in the box while a call runs, in `webui/app/screens/chat/Composer.tsx` and `webui/app/stores/drafts.ts`. When a sentence ends, stored files go with it and files still uploading stay; an upload never delays speech. Without a call, files still upload on Send. Cover both in `webui/app/stores/drafts.test.ts` (R3)
- [X] T014 [US1] Pass the chat's tools, notes, model, effort, files and references to the call in `webui/app/screens/chat/useLiveVoice.ts` and `webui/app/screens/chat/ChatView.tsx`. Remove exactly the files and references that were sent, and only on `carried: true`; typed text stays (R4; depends on T012, T013)
- [X] T015 [US1] Do the same for the island in `webui/app/screens/companion/Talk.tsx`, keeping Companion's own tools there (FR-005; depends on T012, T013)
- [X] T016 [US1] Hand a borrowed browser back with `releaseForMessage` from `webui/app/lib/browser/handoff.ts` on a transcript with `submitted: true`, never at the end of a sentence, so a cough hands nothing back. Wire it in `webui/app/screens/chat/useLiveVoice.ts` for both windows and cover it in `webui/app/lib/browser/handoff.test.ts` (FR-004, R5; depends on T014, T015)

### Finishing the story

- [X] T017 [P] [US1] Describe the new behaviour in `docs/src/configuration/live-voice.md` and `docs/architecture/live-voice.md`
- [ ] T018 [US1] Walk quickstart.md section 1 on a running binary with `dummyplug`, in the chat, the island and a web browser, with the live-provider step. Record what was run and what was not in the pull request

**Checkpoint**: Voice parity works with the addons as they are, and can ship as its own pull request. Run T046 to T048 for it first.

---

## Phase 4: User Story 2 - Decide in the app what agents may do (P2)

**Goal**: One page in the app switches the web browser and Companion for every agent, on by default, and the app itself enforces it.

**Independent Test**: With an agent that has no addons, turn each feature on and off and check that the next message offers or withholds its tools.

### The record and its enforcement (app)

- [X] T019 [US2] Add `AgentAccess { browser, companion, level }` to `app/src-tauri/src/settings.rs` under `agent_access` in `desktop.json`: missing means on, a damaged file means both off, `level` stays optional, and keys this version doesn't know survive a save. Unit tests for each case (FR-010, FR-011, data-model.md)
- [X] T020 [US2] Create `app/src-tauri/src/agent_access.rs` with `agent_access_get`, `agent_access_set` and the event `agent-access://changed` to both windows. Save first, then answer once the use is over: browser off closes every agent browser, Companion off ends the session, and a lowered level applies at once and, from borrow, stops the step in progress. Register the commands in both lists in `app/src-tauri/src/shell.rs`, for the main window and the island only (FR-012; depends on T019)
- [X] T021 [US2] Decide the first level in `app/src-tauri/src/agent_access.rs`: the lowest one the Companion addons of the active account's agents allow, leaving out addons that are switched off, and `borrow` when there are none. Store nothing while the account can't be reached. Tests for each row of the rule (R8; depends on T020)
- [X] T022 [P] [US2] Refuse `browser_call` with `not_allowed: the person turned the web browser off in this app` when a call starts and again before each input, in `app/src-tauri/src/browser/{commands,manager}.rs`, with tests (depends on T019)
- [X] T023 [US2] Take `Allowed` from the level instead of the server in `app/src-tauri/src/companion/{mod,commands}.rs`; while off, `companion_begin` gives `false` and `companion_message` gives `null` and ends the session. The consents do not change (FR-013). Update `app/src-tauri/src/companion/tests.rs` and `app/src-tauri/tests/companion.rs` (depends on T020)
- [X] T024 [US2] **In the same commit as T022**: make `sweep_profiles` in `app/src-tauri/src/browser/manager.rs` remove only the profiles of deleted agents. Replace `Backend::browser_agents` with `agent_ids` in `app/src-tauri/src/backend/{mod,embedded,remote}.rs` and drop `browser_agent_ids` from `app/src-tauri/src/engine.rs`. An account that can't be reached sweeps nothing. Tests: an agent without the addon keeps its profile, a deleted agent loses it. Shipping T022 without this signs agents out (FR-019, SC-003, R10)

### The store and what reads it (WebUI)

- [X] T025 [US2] Add the three calls and the event to `webui/app/api/transport/{common,tauri}.ts` and create `webui/app/stores/agentAccess.ts`: `{ ready, browser, companion, level }`, both `false` until ready, filled at start and by the event. Test it in `webui/app/stores/agentAccess.test.ts` (depends on T020)
- [X] T026 [US2] Offer the browser's tools and `computer_request` from the new store in `webui/app/lib/clientTools/{builtin.tsx,browser.ts,computer.ts}`, and update `webui/app/lib/clientTools/computer.test.ts` (depends on T025)
- [X] T027 [US2] Move the other readers of the addon store to the new one: `webui/app/stores/remote.ts`, `webui/app/screens/chat/{useCompanionToggle.ts,useRemoteToggle.tsx}`, `webui/app/screens/search/Omnisearch.tsx`, `webui/app/screens/companion/Island.tsx`, `webui/app/layouts/useAppActions.ts`. Offer every agent the person may chat with in the island. Remote mode itself does not change (FR-016). Then delete `webui/app/lib/clientTools/addons.ts` and replace `webui/app/lib/browser/addon.test.ts` with tests of the switches (R11; depends on T026)

### The page

- [X] T028 [P] [US2] Add a variant of `FilterTabs` that fills its row, with a story, in `design/src/components/FilterTabs/{FilterTabs,FilterTabs.stories}.tsx`, letting `design/src/components/Segment/Segment.tsx` grow. Match the level control of the mockup in both themes
- [X] T029 [US2] Create `webui/app/routes/settings-agent-access.tsx` as in the mockup, without its saved browsers: the two switches, the level, the keys with a link to Shortcuts (FR-014), the note that names the server, and the footer. Shown in the app only, for local and server accounts (FR-009). Register it in `webui/app/routes.ts`, `webui/app/screens/settings/SettingsSidebar.tsx` and `webui/app/screens/search/pages.ts` (depends on T025, T028)
- [X] T030 [US2] Test the page in `webui/app/routes/settings-agent-access.test.tsx`: a switch moves only after the app has answered, a failed save puts it back and says why, and a change made in the other window shows (depends on T029)
- [ ] T031 [US2] Walk quickstart.md section 2 on the desktop app with `dummyplug`, including the damaged `desktop.json` and a `browser_open` sent while the browser is off (SC-002, SC-004; depends on T024, T027, T029)

**Checkpoint**: The switches decide, whatever the addons say.

---

## Phase 5: User Story 3 - See and forget saved browsers (P2)

**Goal**: The page lists which agents have a saved browser and forgets one at a time.

**Independent Test**: Browse with two agents, forget one, and check that it is signed out while the other is not.

- [ ] T032 [US3] Add `browser_saved` to `app/src-tauri/src/browser/{commands,manager}.rs` and register it in `app/src-tauri/src/shell.rs`: the active account's existing agents with a profile, newest first. `last_used` is the newest change time of the profile folder and its direct children. Check on macOS, Windows and Linux that browsing moves it; where it doesn't, write a small marker file. Test the order, another account's profiles and a deleted agent's (R10; depends on T024) (built and tested on made-up profiles; that browsing moves the folder time was not checked on any system)
- [X] T033 [US3] Add the call to `webui/app/api/transport/{common,tauri}.ts` and the "Saved browsers" list to `webui/app/routes/settings-agent-access.tsx`, with `EntryList`, `EntryRow` and `ConfirmDialog`: agent, "Used today", Forget. Forgetting asks first and affects that agent alone. The list stays while the browser is off, and never says that an agent is signed in (FR-017, FR-018; depends on T029, T032)
- [X] T034 [US3] Test the list in `webui/app/routes/settings-agent-access.test.tsx`: empty, two agents, forget one, a failed forget, browser off (depends on T033)
- [ ] T035 [US3] Walk quickstart.md section 3 on the desktop app, waiting for the sweep (depends on T033)

**Checkpoint**: Sign-ins are visible and can be forgotten per agent.

---

## Phase 6: User Story 4 - Find Companion while it is off (P2)

**Goal**: Every way to open Companion works while it is off, and it can be turned on there.

**Independent Test**: With Companion off, open it in each way (message box, tray, keys, search) and turn it on from the island.

- [X] T036 [P] [US4] Add the off state to `design/src/components/Island/{Island,Island.stories}.tsx` as in the mockup: "Companion is off", "Turn on", "Agent access settings" and a visible close
- [X] T037 [US4] Show it in `webui/app/screens/companion/Island.tsx` while the store is ready and Companion is off. "Turn on" goes on to choosing what to share; closing leaves it off. Drop the `old_server` state and reword `no_agent`, which no longer means a missing addon. Update `webui/app/screens/companion/Island.test.tsx` (depends on T027, T036)
- [X] T038 [US4] Always show the companion button in the app's message box in `webui/app/screens/chat/useCompanionToggle.ts`, and let the tray, the keys (`app/src-tauri/src/shell.rs`), `webui/app/layouts/useAppActions.ts` and `webui/app/screens/search/Omnisearch.tsx` open the island while Companion is off (FR-015, SC-005; depends on T037)
- [ ] T039 [US4] Walk quickstart.md section 4 on the desktop app, each of the four ways (depends on T038)

**Checkpoint**: Nobody has to know where the setting is.

---

## Phase 7: User Story 5 - Upgrade from the addons (P2)

**Goal**: The old addons are gone from sight, and nothing that was stored or signed in is lost.

**Independent Test**: Update an install where one of two agents had both addons, and check the switches, the sign-ins and the pages where the addons were.

- [ ] T040 [P] [US5] Return `false` from `agents_may_install()` in `crates/vizier-core/src/integrations/kinds/{web_browser,computer_use}.rs` and keep both kinds registered. Tests: an agent's management tools don't offer them, and a stored agent and an agent file that name them load (FR-020, FR-021, R9) (done but for one test: importing an agent file that names them)
- [X] T041 [US5] Hide the two kind ids with one constant in `webui/app/lib/integrations.ts`, used by `webui/app/lib/access.ts` (`offeredAddons`), `webui/app/routes/{integrations-addons,integrations-channels,agent-import}.tsx` and `webui/app/screens/agents/NewAgent.tsx`. Remove their settings from `webui/app/screens/integrations/AddonForm.tsx`. Update `webui/app/lib/access.test.ts` (depends on T027)
- [X] T042 [US5] Draft the entries for [#82](https://github.com/vizier-lab/vizier/issues/82) (the two kinds, the hidden ids, the first level read from addons, sentences without extras) in the pull request description of `specs/099-desktop-agent-access/`, and add them to the issue when the user agrees to it being edited (drafted in pull-request.md; the issue itself was not edited)
- [ ] T043 [US5] Walk quickstart.md section 5: update from the last release, wait for the sweep, and check the last release's app on a new server and the new app on the last release's server (SC-003; depends on T021, T024, T040, T041)

**Checkpoint**: All five stories work.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T044 [P] Update the user docs: `docs/src/app/{browser,companion,remote-mode}.md` and `docs/src/configuration/{shortcuts,search}.md`. Say that the switches live in the app and that both features start on (FR-022)
- [X] T045 [P] Update `docs/architecture/{companion,desktop,webui}.md` and `docs/feature-map.md` for the new module, store and page, and the entry points that went away (FR-022)
- [X] T046 Lint hygiene: `cargo clippy --workspace --all-targets` at the root (Linux/WSL) and in `app/` with zero warnings, `just web-check` with no new token findings, no spec or task ids and no commented-out code. No `cargo fmt` on the workspace (on macOS; Linux is left to CI)
- [X] T047 Check that the REST API did not change: `cargo test -p vizier-grpc --test proto_in_sync`. If it did, regenerate with `UPDATE_PROTO=1` and add the gRPC handler
- [X] T048 Run the whole suite again and compare with T002: `cargo test --workspace`, `cargo test` in `app/`, `just web-check`, and the design stories' tests
- [X] T049 Compare the page and the island with `design/mockups/desktop-agent-access.html` in both themes and at 390 px, and go through every control with Tab and Space (against a real server, with a stand-in for the desktop shell)
- [X] T050 Write the release note in the pull request description: both features are now on for every agent, and are turned off in Settings › Agent access (FR-023). Label the pull request `full-ci`, since `app/` is built for macOS and Windows (drafted in pull-request.md; the label goes on when the pull request is opened)

---

## Dependencies & Execution Order

```text
Setup ─┬─ US1 (voice) ─────────────────────────────── own pull request
       └─ US2 (switches) ─┬─ US3 (saved browsers)
                          ├─ US4 (island while off)
                          └─ US5 (old addons)
                                    all ─ Polish
```

- **US1** needs only Setup. It reads what is offered, so it works before and after US2.
- **US2** needs only Setup. T024 lands with T022, in one commit.
- **US3** needs the sweep (T024) and the page (T029). **US4** and **US5** need the new store (T027). US3, US4 and US5 don't depend on each other.
- US1 and US2 can run side by side, with one meeting point: `webui/app/screens/companion/`, where US1 changes `Talk.tsx` and US2 `Island.tsx`.
- Polish follows the stories. T046 to T048 also run before the voice pull request.

## Parallel Examples

```text
US1: server T004 → T005 → T006 → T007 → T009, T010
     beside  T008
     beside  client T011 → T012, with T013 → T014, T015 → T016
US2: app     T019 → T020 → T021, T023
     beside  T022 + T024 after T019
     beside  T028
US3, US4, US5: one person each, once T027 and T029 are done
```

## Implementation Strategy

1. **MVP**: Setup and US1. Stop, walk quickstart.md section 1, and ship it as its own pull request.
2. **The switches**: US2, app side first. Until T027 the pages still read the addons, so don't release between T022 and T027.
3. **The rest**: US3, US4, US5, in any order. Release US2 to US5 together: US2 alone would leave the old addons on show with nothing behind them.
4. **Polish**, then the second pull request.

## Notes

- Commit after each task or logical group with a conventional message, and update the docs named in the task in the same commit.
- Tick a walk-through task only when it was really done. If a platform or a live provider was not available, say so.
