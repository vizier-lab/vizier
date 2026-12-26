# Tasks: Live Voice Controls

**Input**: Design documents from `specs/097-live-voice-controls/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/live-voice-frames.md](contracts/live-voice-frames.md), [quickstart.md](quickstart.md), [mockup.html](mockup.html)

**Tests**: included. Steering is a matter of timing that only tests can hold, several current tests pin the behaviour being replaced, and the constitution asks for dummyplug end-to-end checks.

**Organization**: by user story. Rn refers to a decision in research.md; like FR and task ids, it never goes into code comments.

**Paths**: `core/` stands for `crates/vizier-core/src/`, `http/` for `crates/vizier-http/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US5 from spec.md

---

## Phase 1: Setup

- [ ] T001 Run `just install`, then `cargo test -p vizier-core live_voice`, `cargo test -p vizier-core steer`, `cargo test -p vizier-http --test live_voice_barge_in --test live_voice_session --test live_voice_frames --test live_voice_delivery` and `just web-check` on the untouched branch, so a later failure is known to be new

---

## Phase 2: Foundational (blocking)

**Purpose**: the session can follow several sentences at once, and the call row can draw its controls. Nothing a person sees changes yet.

- [ ] T002 In `core/live_voice/session.rs`, split the two meanings of `generation` (R2): add a `cancelled` counter moved only by `abort_turn`, make the loop of `run_turn_with` leave on it (or on `is_stopped`) instead of on the generation, and have it read the generation when it starts `speak_reply`. Split `interrupt()` into `silence_reply()` (moves the generation only) and the part that drops an open utterance. `abort_turn` still moves both counters, so nothing changes yet
- [ ] T003 In `core/live_voice/session.rs`, replace `busy: AtomicBool` with a `following` count held by a guard that decrements on drop (R5); `is_busy()` reads it. When a follower ends, set `Waiting` while others remain, else `Listening`. Put speaking behind an async lock and reset `turn_seq`, `reply_segments` and `reply_pcm` inside it. `abort_turn` sends `Command("abort")` only while something is followed, and must not send it twice. Test: two followers, the first to end leaves the state on `Waiting`; two replies never interleave their segments (depends on T002)
- [ ] T004 Split `run_turn_with` in `core/live_voice/session.rs` into sending (opens the reply channel, builds and sends the request) and following, and in `drive_utterance` in `http/src/topic.rs` await the first and spawn only the second, so two sentences keep the order they were said in. Keep `run_turn` for the tests. Test the order with two sentences sent back to back (depends on T003)
- [ ] T005 [P] Add `mic-off` (Lucide `MicOff`) to both tables in `design/src/icons/map.ts`, beside `mic`
- [ ] T006 Add `muted`, `onMutedChange`, `spokenReplies` and `onSpokenRepliesChange` to `design/src/components/CallRow/CallRow.tsx` as in the contract and `mockup.html` (depends on T005): two toggles between the waveform and End, 26 px and 44 px on a phone, `aria-pressed` with fixed names, pressed drawn with the `pressed` step so it shows on the dark lifted box. While `listening`, muted draws "Muted", an `unlit` dot and a flat `unlit` waveform; while `speaking` only the button shows it. No handler, no button
- [ ] T007 Add stories for every state in `mockup.html` to `design/src/components/CallRow/CallRow.stories.tsx`, in both themes and at 375 px, and extend `callWord.test.ts` for the word shown while muted. Compare with the mockup (depends on T006)

**Checkpoint**: all tests of T001 pass unchanged.

---

## Phase 3: User Story 1 - Steer a running task by voice (P1) 🎯 MVP

**Goal**: speaking during a task adds to it instead of cancelling it, and one answer comes back.

**Independent Test**: start a task with several steps, say a correction between two of them, and check the task finishes with one reply and the voice message inside its turn.

### Tests (write first, see them fail)

- [ ] T008 [P] [US1] In `core/agents/steer.rs`, replace `a_spoken_message_waits_for_its_own_turn`: `AudioChat` with its words steers, spoken or not; `AudioChat` without them queues; one whose words are a skill invocation queues; `queue: true` still queues
- [ ] T009 [P] [US1] In `http/tests/live_voice_barge_in.rs`, rewrite the tests to the new rule: a finished sentence while the agent works sends no `abort` and moves the generation; one while a reply is spoken stops it and sends no `abort`; `live_voice_interrupt` still sends exactly one; a burst too short changes nothing
- [ ] T010 [P] [US1] Add follower tests in `core/live_voice/session.rs` for each row of the table in R4: `Message`, `Steered` then the answer in the conversation's events, `Abort`, `Error`, `Empty`, closed channel. Also: an event stamped before `Steered` is not taken for the answer; two sentences steering one task give one spoken reply; an answer from a turn the call did not start is spoken; ending the call ends every follower
- [ ] T011 [US1] In `crates/vizier-core/tests/dummyplug_e2e.rs`, add tests named `live_voice_*` with a `LiveVoiceSession` over scripted engines (R12): a call's own shell task is steered by a second sentence and answers once; a typed task is steered by voice and its answer is spoken; a sentence sent as the task ends is stored once and answered; an unintelligible sound leaves the task running

### Engine

- [ ] T012 [US1] In `mode` in `core/agents/steer.rs`, take the words from `Chat(text)` or `AudioChat(_, Some(text))` and drop the `spoken` rule (R3). Check that `read_steered` in `core/agents/agent/mod.rs` gives the model a voice message's words through `to_prompt` and saves the recording with it (depends on T008)
- [ ] T013 [US1] In `close_utterance` in `core/live_voice/session.rs`, replace `abort_turn` with `silence_reply()` for a sentence long enough to be one, and publish the state that holds afterwards (`Waiting` while something is followed). Correct the doc comments there and beside `UtteranceEnd` in `http/src/topic.rs` (depends on T009)
- [ ] T014 [US1] Follow after `Steered` in `core/live_voice/session.rs` (R4): subscribe with `subscribe_session_events()` before sending; on `Steered`, read this conversation's `SessionFrame::Response` until `ends_turn()`, skipping events stamped earlier and going on after a lag. Never publish `Steered` itself. Before delivering, claim the reply's `history_uid` in `delivered`, so it is spoken once (depends on T010, T013)

### WebUI

- [ ] T015 [P] [US1] In `webui/app/lib/liveVoice/session.ts`, leave the state on `waiting` when a sentence ends while the agent works; only `speaking` moves to `listening`. Test in `session.test.ts` that a reply arriving after a steering sentence, with the generation moved, is played
- [ ] T016 [P] [US1] In `webui/app/lib/trail.ts`, make a mid-turn `audio_chat` request a `steer` block like a `chat` one, and draw it as a voice message with its transcript in the steer branch of `webui/app/screens/chat/MessageList.tsx`. Check `turnWords` in `webui/app/lib/companion.ts` shows its words. Tests in `trail.test.ts` and `companion.test.ts`
- [ ] T017 [US1] In `webui/app/lib/frames.test.ts`, test that a sentence drawn by `adopt` during a running turn gives way to its stored mid-turn request, leaving one entry and the turn still running; fix `webui/app/lib/frames.ts` if it does not (depends on T016)
- [ ] T018 [US1] Walk quickstart 1 to 3, with Stop during a call cancelling the task and leaving the call open

**Checkpoint**: usable on its own. A call never loses a task to a word or a noise.

---

## Phase 4: User Story 2 - Mute the microphone (P1)

**Goal**: be out of earshot without ending the call.

**Independent Test**: mute, speak, unmute: nothing said while muted was sent or drawn, and the next sentence works.

- [ ] T019 [P] [US2] In `webui/app/lib/liveVoice/session.test.ts`, test: muting in a sentence sends its end; muting with none open sends nothing; no chunk, `speech_start` or level while muted; a reply plays to its end; after minutes of zeros, room noise does not open a sentence on unmuting; muting before the device opens applies when it does; a new call starts unmuted; the lost-microphone path still ends the call
- [ ] T020 [P] [US2] Add `setMuted(muted)` to `Capture` in `webui/app/lib/liveVoice/capture.ts`, setting `enabled` on the audio tracks; muting must not trigger `onLost`
- [ ] T021 [US2] In `webui/app/lib/liveVoice/session.ts`, add `muted` to the view and `setMuted()` (R10): move the end-of-sentence code out of `onWindow` so muting runs the same code, then stop feeding `sendAudio` and the gate and clear the pre-roll. Reset on `start()` (depends on T019, T020)
- [ ] T022 [US2] Expose `muted` and `setMuted` from `webui/app/screens/chat/useLiveVoice.ts`, with no microphone level while muted, and pass them to the row in `webui/app/screens/chat/ChatView.tsx` and `webui/app/screens/companion/Talk.tsx` (depends on T006, T021)
- [ ] T023 [US2] Walk quickstart 4

**Checkpoint**: mute works in the chat and in the island.

---

## Phase 5: User Story 3 - Turn spoken replies off and on (P1)

**Goal**: talk, and read the answers.

**Independent Test**: turn replies off and ask something: the answer is text, nothing is heard, and Usage has no new speech row.

### Tests (write first, see them fail)

- [ ] T024 [P] [US3] In `core/live_voice/frame.rs`, test the shapes in the contract: `live_voice_replies`, `spoken_replies` in a start frame (absent is `true`), and the `replies` control
- [ ] T025 [P] [US3] In `core/live_voice/session.rs`, test: off means `speak` is never called, the request goes without `spoken`, and the state never says `Speaking`; turning off during a reply sends no further segment and no `abort`, and the call listens again; off and on within one reply leaves it silent and speaks the next; a task that began with replies on and ends with them off is not spoken

### Engine

- [ ] T026 [US3] Add the `live_voice_replies` client frame, `spoken_replies` on `StartFrame` and `LiveVoiceControl::Replies { available, spoken }` in `core/live_voice/frame.rs` (depends on T024)
- [ ] T027 [US3] Add `can_speak()` to `LiveVoiceEngines` in `core/live_voice/engines.rs`, `true` by default. In `core/live_voice/session.rs` hold `spoken_replies`, add `set_spoken_replies()` (off calls `silence_reply()`) and `speaks()`, set the request's `spoken` from it when sending, and check it when a reply is delivered, using the session's current engines rather than those the turn began with (R6, R8). Update the doc of `VizierRequest.spoken` in `core/schema/request.rs` (depends on T025, T026)
- [ ] T028 [US3] In `http/src/topic.rs`, take the choice from the start frame, first or repeated, handle `live_voice_replies` for the call's owner, and answer both with the `replies` control. Extend `http/tests/live_voice_frames.rs`, including that a scoped `live_voice` key may send it (depends on T027)

### WebUI

- [ ] T029 [P] [US3] In `webui/app/lib/liveVoice/frames.ts`, add `repliesFrame()`, `spoken_replies` in `startFrame()` and decoding of `replies`; add the type in `webui/app/api/frames.ts`
- [ ] T030 [US3] In `webui/app/lib/liveVoice/session.ts`, add `spokenReplies` and `canSpeak` to the view and `setSpokenReplies()`: off stops the player before the frame leaves, and speech that arrives while off is dropped. Send the choice with every start, a reconnect's included. Check that `outbox.ts` lets the frame pass in order. Tests in `session.test.ts` (depends on T029)
- [ ] T031 [US3] Remember the choice in `webui/app/lib/remember.ts` under `vizier.live-voice.spoken-replies`, and wire it through `useLiveVoice.ts` to the rows in `ChatView.tsx` and `Talk.tsx`, with no handler when the agent can't speak (depends on T006, T030)
- [ ] T032 [US3] In `webui/app/screens/chat/MessageList.tsx`, don't draw `PendingAudio` when replies are not spoken; pass that from `ChatView.tsx` beside `liveCall` (depends on T031)
- [ ] T033 [US3] Walk quickstart 5

**Checkpoint**: all three P1 stories work together: with replies off, a steered task answers once, in text.

---

## Phase 6: User Story 4 - Stay on a call as long as you like (P2)

**Goal**: silence ends nothing, and a vanished client still frees its call.

**Independent Test**: a call silent past the old limit answers the next sentence.

- [ ] T034 [US4] In `core/live_voice/session.rs`, replace the idle tests: a silent call is never ended, also with `idle_stop_seconds: 5` saved; one whose lane has been closed for 30 s ends with `connection_lost`, sends no `abort`, and leaves the map; a rebind before that keeps it; a stopped one is skipped
- [ ] T035 [US4] Rewrite `sweep` in `core/live_voice/session.rs` to that rule with `lane_lost_at`, cleared by `rebind`, and remove `last_activity`, `touch`, `idle_for` and `idle_limit`. Rename `IDLE_SWEEP` in `core/live_voice/mod.rs` and its use in `core/runtime.rs`. Keep `EndReason::Idle` on the wire (R9) (depends on T034)
- [ ] T036 [P] [US4] In `core/schema/agent.rs`, keep `idle_stop_seconds` and say in its doc that it is not read (#82). The loading tests stay as they are
- [ ] T037 [US4] Walk quickstart 7

---

## Phase 7: User Story 5 - Call an agent that has no voice (P2)

**Goal**: a recogniser is enough for a call. Needs Phase 5.

**Independent Test**: with recognition on and no voice, a call is offered and answers in text, with no error about a voice.

- [ ] T038 [P] [US5] In `core/service/agents.rs`, change the availability test, then `live_voice_available` (a recogniser is enough) and `live_voice_missing` (only `recognizer`), and the docs of the three `live_voice*` fields of the agent detail
- [ ] T039 [US5] In `core/live_voice/engines.rs`, make the voice of `CascadeEngines` optional, built only when the agent's `tts` tool is on, with `can_speak()` saying so. Pass that from `http/src/topic.rs`; a voice that is on but can't start still fails the start (depends on T027)
- [ ] T040 [US5] In `follow_agent` in `core/live_voice/session.rs`, keep the call when the voice goes or comes, publish `replies` after swapping the engines, and still end with `agent_changed` when the recogniser goes. Test all three, and a voice removed while the agent works: that reply is text (depends on T038, T039)
- [ ] T041 [US5] In `webui/app/screens/chat/ChatView.tsx` and `webui/app/screens/companion/Talk.tsx`, correct the comment that a call needs both halves and pass the detail's `tts` as the first value of `canSpeak`. Look for text that says a call needs a voice in `webui/app/screens/agents/` and `webui/app/api/endpoints/agents.ts`, and correct it (depends on T031)
- [ ] T042 [US5] Update `http/tests/live_voice_frames.rs`: a start is ignored without a recogniser and accepted without a voice, whose `replies` says `available: false` (depends on T039)
- [ ] T043 [US5] Walk quickstart 6

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T044 [P] Rewrite the affected parts of `docs/src/configuration/live-voice.md`: what a call needs, the two controls, steering and how to stop a task, spoken words joining a typed task, no silence limit, a dropped connection, text-only calls, and the limits and reasons tables
- [ ] T045 [P] Update `docs/architecture/live-voice.md` (generation is audio only, followers and `Steered`, the claim, the closed-lane sweep, `can_speak`) and the steering paragraph in `docs/architecture/agents.md`; add the call row's two controls to the message box in `DESIGN.md`; point `specs/055-live-voice/contracts/live-voice-frames.md` to this contract
- [ ] T046 [P] Add `design/` `CallRow` and `webui/app/lib/liveVoice/` to the live voice row of `docs/feature-map.md` if they are missing there
- [ ] T047 Regenerate the proto with `UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync` and the API types in `webui/app/api/schema.d.ts`, and commit them with `field-numbers.lock`; `every_operation_served` passes
- [ ] T048 Update `webui/e2e/live-voice-lifecycle.spec.ts` and `webui/e2e/live-voice-failures.spec.ts` for the changed offer and row, and add muting and turning replies off to the lifecycle one
- [ ] T049 Lint: zero clippy warnings from the change in both Cargo workspaces, `just web-check` with no new token findings, `cargo test --workspace`, and `cargo test -p vizier-core --no-default-features --features provider-media`. No spec or task ids and no commented-out code in comments, and none of the old rules left in the comments of `core/live_voice/`
- [ ] T050 Walk the whole of quickstart.md on a running binary with a dummyplug agent, in the browser and in the desktop app's island (`just app-dev`), in both themes and at 375 px. Do the real-provider steps if a key is available, and say which were not done
- [ ] T051 Ask the user, then add `idle_stop_seconds` to the live voice entry in issue #82

---

## Dependencies & Execution Order

```text
T001 → Phase 2 ─┬─ T002 → T003 → T004 ─┬─ US1 (T008–T018)
                │                      ├─ US3 (T024–T033) ── US5 (T038–T043)
                │                      └─ US4 (T034–T037)
                └─ T005 → T006 → T007 ─── US2 (T019–T023), and the row in US3
All stories → Phase 8
```

- US1, US2, US3 and US4 don't need each other. US5 needs US3.
- US1, US3, US4 and US5 all edit `core/live_voice/session.rs`, and US1, US2 and US3 all edit `webui/app/lib/liveVoice/session.ts`. One person takes them in order; two can split engine and WebUI within a story.

## Parallel Examples

- **Phase 2**: T002–T004 (engine) beside T005–T007 (design)
- **US1**: T008, T009 and T010 together; then T012–T014 beside T015 and T016
- **US2**: T019 beside T020, and the whole story beside US1's engine tasks
- **US3**: T024 beside T025; T029 beside T026
- **US5**: T038 beside T039
- **Phase 8**: T044, T045 and T046

## Implementation Strategy

1. **MVP**: Phases 1 to 3. It stops calls from losing work, and needs nothing from the other stories.
2. Then mute, then spoken replies: each ships alone.
3. Then the length of a call, and calls without a voice.
4. Commit after each task or small group, in conventional-commit format; at least one commit per phase.
