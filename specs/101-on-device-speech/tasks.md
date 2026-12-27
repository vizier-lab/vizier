# Tasks: On-Device Speech

**Input**: Design documents from `specs/101-on-device-speech/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: included. The constitution asks for dummyplug end-to-end checks, and ordering, timeouts and refusals are only held by tests. Write a story's tests first and see them fail.

**Organization**: by user story, in the plan's three delivery steps. Story 4 comes before story 3 because the app can't recognise anything until it has a model.

**Paths**: `core/` is `crates/vizier-core/src/`, `http/` is `crates/vizier-http/`, `app/` is `app/src-tauri/src/`, `web/` is `webui/app/`. Rn is a decision in research.md. Task, FR and research ids never go into code comments.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1–US6 from spec.md

---

## Phase 1: Setup

- [ ] T001 Run `just install`, then on the untouched branch `cargo test -p vizier-core live_voice`, `cargo test -p vizier-http --test live_voice_barge_in --test live_voice_session --test live_voice_frames --test live_voice_delivery`, `cargo test -p vizier-fleet --test worker` and `just web-check`, so a later failure is known to be new

---

## Phase 2: Foundational (blocking)

**Purpose**: a sentence no longer holds up the call's socket. Step 1 needs it because a lost worker is noticed only after two minutes, and step 2 because the device's text arrives on that same socket.

- [X] T002 In `core/live_voice/session.rs`, add a queue of closed sentences, oldest first: id, stored recording, when it was said, and its text once known. A sentence is released to the agent only from the front, and leaves the queue on text, empty text, error or an interruption. Unit tests: two texts arriving in reverse order are sent in the order they were said; an error in front lets the next one through; an interruption empties the queue, and hanging up still sends what was said
- [X] T003 In `drive_utterance` in `http/src/topic.rs`, keep the sentence's start (silencing the reply, storing the recording, `heard`) in order, then recognise in a spawned task that fills the queue of T002. The socket's reading loop never awaits recognition. Test in `http/tests/live_voice_barge_in.rs` with an engine that never answers: a typed message, an interrupt and the end of the call are still handled at once (depends on T002)

**Checkpoint**: the tests of T001 pass; calls behave as before.

---

## Phase 3: User Story 1 - Calls use the agent's worker for speech (P1) 🎯 MVP, delivery step 1

**Goal**: the agent's worker recognises and speaks; the gateway only carries the call.

**Independent Test**: [quickstart.md](quickstart.md) section 1.

### Tests

- [X] T004 [P] [US1] In `core/transport/wire.rs`, test the wire form of [agent-speech.md](contracts/agent-speech.md): `transcribe` and `speak` survive a round trip, a reply of kind `agent_audio_reply` carries raw bytes and not JSON, and an unknown command is dropped as today
- [X] T005 [P] [US1] In `crates/vizier-core/tests/agent_host.rs`, test with `dummyplug` speech: `transcribe` returns the text of a stored recording; `speak` returns PCM16 mono 16 kHz; both answer while a turn runs; an agent without the tool answers `no_recognizer` or `no_voice`; a changed voice is used by the next `speak`; each writes one usage row in the named conversation
- [X] T006 [P] [US1] In `crates/vizier-fleet/tests/worker.rs`, test over a real bus: a gateway-side `AgentsClient` gets speech from the worker; audio over `MAX_PAYLOAD` arrives whole and its blob is gone afterwards; with no worker the call fails at once with `NoOwner`; after a worker takes the agent it works again
- [X] T007 [P] [US1] In `http/tests/live_voice_session.rs`, test: a failed sentence sends an `error` and leaves the call open; `no_recognizer` ends it with `agent_changed`; `no_voice` goes on in text and sends the `replies` control; a recording that can't be stored fails that sentence with a message

### Implementation

- [X] T008 [US1] Add the `transcribe` (conversation, `VizierAttachment`) and `speak` (conversation, text) commands and their replies, including `AudioStored { key }` and the two refusals, to `core/schema/commands.rs`, and their encoding with the raw `agent_audio_reply` envelope to `core/transport/wire.rs` and `core/transport/mod.rs`
- [X] T009 [US1] Move the conversion to PCM16 16 kHz (`to_pcm16_16k` and its helpers) from `core/live_voice/session.rs` to a place `core/agents/` can use too, with its tests, so the worker converts before sending
- [X] T010 [US1] In `handle_command` in `core/agents/mod.rs`, answer both commands in their own task, as `RunCheck` does, with the running agent's own `VizierStt`/`VizierTts`, language, voice and speed, its usage scope set to the named conversation. Store PCM over `MAX_PAYLOAD` at `speech/{uuid}` and answer with the key. Expose what is needed from `core/agents/agent/mod.rs` (depends on T008, T009)
- [X] T011 [US1] Add `transcribe` and `speak` to `AgentsClient` in `core/agents_client.rs`, with `SPEECH_TIMEOUT` of 120 s. Read and delete a stored reply. Map the failures as in the contract's table (depends on T008)
- [X] T012 [US1] In `core/live_voice/engines.rs`, add `AgentSpeech` over `AgentsClient` and change `LiveVoiceEngines::transcribe` to take the stored recording. `can_speak` is a hint from the saved config, corrected by `no_voice`. Delete `CascadeEngines` and update `core/live_voice/mod.rs` and the engines in the tests under `http/tests/`, `crates/vizier-core/tests/dummyplug_e2e.rs` and `http/src/topic.rs`. Update `crates/vizier-core/public-api.txt` with its `Justfile` recipe (depends on T011)
- [X] T013 [US1] In `http/src/topic.rs`, build `AgentSpeech` at `live_voice_start`, and turn its failures into the frames T007 expects. In `core/live_voice/session.rs`, have `follow_agent` build `AgentSpeech` too (depends on T003, T012)
- [X] T014 [P] [US1] In `core/cleanup/mod.rs`, remove blobs under `speech/` older than a day, whether or not the operator turned the scheduled cleanups on. Test in `core/cleanup/tests.rs`: an old one goes, a new one and an upload stay
- [X] T015 [US1] Add a call over a stored recording to `crates/vizier-core/tests/dummyplug_e2e.rs`: a sentence said during a slow tool is transcribed at once and read by the running turn (depends on T013)
- [X] T016 [P] [US1] Docs: replace `CascadeEngines` and "audio never rides the bus" with the new rule in `docs/architecture/live-voice.md`; add the two operations to `docs/architecture/agents.md`; in `docs/src/fleet/guide.md`, say workers carry the speech of live calls and are sized for it, and gateways are not; update `docs/feature-map.md`
- [ ] T017 [US1] Run quickstart section 1 on `examples/fleet/single-master`, including its real-model step. Measure the hop (SC-009: at most 150 ms for 95% of sentences) against a single process, and write the figures into `specs/101-on-device-speech/research.md` R10 (depends on T013)

**Checkpoint**: delivery step 1 is complete and can ship alone. No gateway loads a speech model.

---

## Phase 4: User Story 2 - Keep speech models off the servers (P1), delivery step 2 begins

**Goal**: with `local_speech: device`, no server process downloads or loads a speech model. No UI changes here, so the mockup isn't needed yet.

**Independent Test**: quickstart section 2, steps 1, 3, 4, 7 and 8.

### Tests

- [X] T018 [P] [US2] In `core/config/mod.rs`, test: missing means `server`; both values load; `phone` fails and the message names `server` and `device`
- [X] T019 [P] [US2] In the new `core/speech.rs`, test every row of the `SpeechPlace` table in [data-model.md](data-model.md), for hearing and for speaking, with `dummyplug` counted as hosted
- [X] T020 [P] [US2] In `crates/vizier-core/tests/dummyplug_e2e.rs`, test in device mode with `whisper` and `kokoro`: the agent starts without touching the models folder and answers a typed message; `tools` lists neither `stt_transcribe` nor `tts_generate`; `audio_chat: [attachment, null]` never loads a model; an agent on hosted speech works as in server mode
- [X] T021 [P] [US2] In `http/tests/live_voice_frames.rs`, test in device mode: `audio_chat: [attachment, null]` is refused with `speech_on_device` and starts no turn; the same with words is accepted; `live_voice_start` without `device.hears`, also from a scoped key, gets `on_device_only` and leaves no call behind; agent detail and capabilities match [frames.md](contracts/frames.md)

### Implementation

- [X] T022 [US2] Add `local_speech: server | device`, default `server`, to `core/config/mod.rs`
- [X] T023 [US2] Add `core/speech.rs` with `SpeechPlace` (`Off`, `Server`, `Device`) and the one function that derives it. "Is this Vizier's own model" is a method on the two provider enums in `core/schema/agent.rs`, beside `credentials()` (depends on T022)
- [X] T024 [US2] In `core/agents/agent/mod.rs`, build `VizierStt` and `VizierTts` only for `Server`, so their tools aren't registered, and make the automatic transcription and the spoken reply skip `Device` without an error. Give any request that still arrives as a recording without words a note instead of an invented transcript (depends on T023)
- [X] T025 [US2] In `core/service/agents.rs`, add `speech` (`hears`, `speaks`) to the agent detail as in frames.md, and make `live_voice` false when hearing runs on the device. Add `local_speech` to the capabilities in `http/src/api/v1/utils.rs` (depends on T023)
- [X] T026 [US2] Add the refusals `speech_on_device` and `on_device_only` in `core/live_voice/frame.rs`, `core/transport/frames.rs` and `http/src/topic.rs`, and the `device: { hears, speaks }` field of `live_voice_start`. Apply `speech_on_device` to `http/src/api/v1/agents/channel.rs` as well, if it accepts a voice message (depends on T023)
- [X] T027 [US2] Raise `API_VERSION` to 1.10 in `http/src/lib.rs`, regenerate `http/api.lock.json`, `web/api/schema.d.ts` and the proto (`UPDATE_PROTO=1 cargo test -p vizier-grpc --test proto_in_sync`), and carry the new fields in `crates/vizier-grpc/src/services/`. Update `crates/vizier-core/public-api.txt` with its `Justfile` recipe (depends on T025, T026)
- [X] T028 [US2] Add an entry to issue #82 for `live_voice: false` in device mode, kept for clients that don't know `speech` (depends on T025)

**Checkpoint**: the models are off every server (SC-001), and nothing changes for a deployment that doesn't set this (SC-007).

---

## Phase 5: The mockup (gate for stories 3 to 6)

- [X] T029 Draw `specs/101-on-device-speech/mockup.html` after reading `DESIGN.md` and the Storybook entries `Composer`, `CallRow`, `VoiceRecorder`, `ProgressBar`, `EntryRow` and `Callout`. Both themes, and 375 px. States: the download question with name and size (one model, and two together); progress with cancel; failed; no disk space; speech unavailable in a browser; recognition failed with try again; reply shown as text and why; "On-device speech" in Settings, empty and filled; the note beside local models in the agent's settings; the companion's island
- [X] T030 **Gate**: the user reviews `specs/101-on-device-speech/mockup.html`. Apply their changes. No code in `design/` or `webui/` for this feature before they approve it (depends on T029)

---

## Phase 6: User Story 4 - Get the model onto the computer (P1)

**Goal**: the app asks, downloads with progress, checks, and keeps one copy per computer.

**Independent Test**: on a computer without the model, press the microphone, follow the download, cancel it, start it again, then speak; see and delete the model in Settings.

### Tests

- [X] T031 [P] [US4] In `core/setup.rs`, test the downloader against a local server: a wrong SHA-256 or size leaves no finished file; cancelling stops it promptly; the retry count is the caller's; the server's own downloads keep today's behaviour
- [X] T032 [P] [US4] In the new `core/local_speech.rs`, test the states missing → downloading → ready, failed and cancelled; two callers share one download; delete is refused with `in_use`; a model that isn't ready is `not_ready`, never downloaded
- [X] T033 [P] [US4] In the new `app/speech/mod.rs`, test the supported list: `owner/repo`, `../x` and a web address are `unsupported_model`; older saved names map to the same model; too little disk space is `no_space`; a model in the *This computer* workspace is hard-linked, or copied when linking fails
- [X] T034 [P] [US4] In `web/lib/speech/speech.test.ts`, test what each place can do from the agent's `speech` and the device's models: browser, app with and without the model, older server without `speech`, *This computer*

### Implementation

- [X] T035 [US4] In `core/setup.rs`, let `download_file` take an expected SHA-256, a retry limit, a cancel signal and a progress callback. A file gets its final name only after its checks (depends on T031)
- [X] T036 [US4] Split finding, downloading and loading a model from using it in `core/stt/whisper.rs` and `core/tts/kokoro.rs`, so both work from a folder the caller names. The engine's own paths don't change (depends on T035)
- [X] T037 [US4] Add `core/local_speech.rs` (feature `provider-media`), public: list, status, download, cancel, delete, transcribe and speak, over T036 and `core/local_models.rs`. A model is loaded on first use and freed after a few idle minutes (depends on T036)
- [X] T038 [US4] Add `app/speech/` with the commands and the `desktop://speech` event of [app-speech.md](contracts/app-speech.md), the fixed list with sizes and SHA-256 sums, and the folder `<app data>/speech`. Register them in both handler lists in `app/shell.rs`. The main window and the companion may call them; agents' browser windows stay refused (depends on T037)
- [X] T039 [US4] Add the speech commands and event to `web/api/transport/common.ts`, `tauri.ts` and `http.ts` (unavailable there), and `web/lib/speech/` on top: what this device can do for this agent, and the running download (depends on T038)
- [X] T040 [US4] Build the approved download question and progress in `design/src/components/SpeechDownload/`, with a story for each state (depends on T030)
- [X] T041 [US4] Show it in `web/screens/chat/ChatView.tsx` and `web/screens/companion/Talk.tsx` when the microphone or the call button is pressed without a model: one confirmation, typing still works, and speaking starts after it (SC-005). Test in `web/screens/chat/Composer.test.tsx` and `web/screens/companion/Talk.test.tsx` (depends on T039, T040)
- [X] T042 [US4] Add the "On-device speech" section, with each model's size and a delete button, to `web/routes/settings-desktop.tsx`, tested in `settings-desktop.test.tsx` (depends on T030, T039)

**Checkpoint**: models can be fetched, checked, listed and deleted.

---

## Phase 7: User Story 3 - Speak to an agent from the desktop app (P1)

**Goal**: voice messages and calls are recognised on the computer.

**Independent Test**: quickstart section 2, steps 5 and 6.

### Tests

- [X] T043 [P] [US3] In `http/tests/live_voice_session.rs`, test with `device.hears`: `heard` comes before any text; the end and the text of a sentence sent back to back on one socket work; texts out of order reach the agent in order; empty text is `unintelligible`; `error` is `provider_failed`; an unknown id is ignored; the server's length limit closes a sentence; a sentence during a task steers it
- [X] T044 [P] [US3] In `web/lib/liveVoice/session.test.ts`, test: recognition starts at the sentence's end or at an unexpected `heard`; one runs at a time, in order; its text goes out as `live_voice_utterance_text`; a failure goes out as `error`
- [X] T045 [P] [US3] In `web/stores/turns.test.ts`, test a voice message in device mode: it is sent with its words; empty words send nothing and say so; a failure keeps the recording for another try

### Implementation

- [X] T046 [US3] Add `live_voice_utterance_text` to `core/live_voice/frame.rs` and `core/transport/frames.rs`, keep each half's `SpeechPlace` in `core/live_voice/session.rs`, and have `http/src/topic.rs` put a device's sentence into the queue of T002 without recognising it. A device that never answers fails the sentence after `SPEECH_TIMEOUT` (depends on T043)
- [X] T047 [US3] When the server accepts a transcript from a device, in a call or a voice message, record usage with `local: true` and `variant: "on_device"` and the length measured from the recording, in `core/live_voice/session.rs` and `core/service/topics.rs`. A price must never apply to it: test in `core/usage/mod.rs` (depends on T046)
- [X] T048 [US3] In `web/lib/liveVoice/session.ts`, `frames.ts` and `web/screens/chat/useLiveVoice.ts`, send `device` at the start, keep a copy of each sentence, recognise it through the transport and send its text. Offer calls when `speech.hears` is `device` and this device can hear, although `live_voice` is false (depends on T039, T044, T046)
- [X] T049 [US3] In `web/stores/turns.ts` and `web/screens/chat/Composer.tsx`, recognise a voice message before sending it, with the approved failed state and try again (depends on T030, T039, T045)
- [X] T050 [US3] Do the same for the companion in `web/screens/companion/Talk.tsx` (depends on T048, T049)
- [ ] T051 [US3] Run quickstart section 2, steps 5 to 7, in the app with the real model. Measure SC-003 on a release build and add it to `specs/101-on-device-speech/research.md` R10 (depends on T048, T049)

**Checkpoint**: device mode is useful; answers in calls are text.

---

## Phase 8: User Story 5 - Know why speech is unavailable (P2), completes delivery step 2

**Goal**: wherever speech can't work, people are told, with what would work.

**Independent Test**: quickstart section 2, steps 2 to 4, and a voice message from WhatsApp or Discord.

### Tests

- [X] T052 [P] [US5] In `web/screens/chat/Composer.test.tsx`, test in a browser: microphone and call button are disabled, and the reason is readable with a keyboard and a screen reader; hosted speech leaves both enabled
- [X] T053 [P] [US5] In `core/channels/whatsapp/mod.rs` and `core/channels/discord/mod.rs`, test in device mode: a voice message carries the note and no transcript; in server mode, and with a hosted recogniser, there is no note

### Implementation

- [X] T054 [US5] Show the approved unavailable state, taken from `web/lib/speech/`, in `web/screens/chat/Composer.tsx` and `web/screens/companion/Talk.tsx`, extending `design/src/components/Composer/` with a story if it can't draw it (depends on T030, T039, T052)
- [X] T055 [US5] Add the approved note beside local speech models in `web/screens/agents/settings/Abilities.tsx` when capabilities say `device`, tested in `Abilities.test.tsx` (depends on T027, T030)
- [X] T056 [US5] Add one shared note to `core/channels/mod.rs` and use it with `with_notes` in `core/channels/whatsapp/` and `core/channels/discord/mod.rs`: voice messages can't be listened to here, so ask the person to type (depends on T023, T053)
- [X] T057 [P] [US5] Docs: the setting, what stops working and what to use instead, in `docs/src/configuration/live-voice.md`, `main-config.md` and `tools-embedding.md`; the choice for clusters in `docs/src/fleet/guide.md`; `docs/architecture/{live-voice,agents,desktop,tools}.md`; `docs/feature-map.md`
- [ ] T058 [US5] Run all of section 2 of `specs/101-on-device-speech/quickstart.md` (depends on T054, T055, T056)

**Checkpoint**: delivery step 2 is complete and can ship.

---

## Phase 9: User Story 6 - Hear the agent from the computer's own voice (P2), delivery step 3

**Goal**: the app speaks replies, and what was heard can be replayed anywhere.

**Independent Test**: quickstart section 3.

- [ ] T059 [US6] **Measure first**: time Kokoro, in a release build, on an ordinary Windows laptop and an ordinary Linux laptop (the user provides or names them), as in R10. Write the figures and the limit below which a computer answers in text into `specs/101-on-device-speech/research.md`. If neither keeps up, stop and ask the user whether step 3 is macOS only

### Tests

- [X] T060 [P] [US6] In `http/tests/live_voice_delivery.rs`, test with `device.speaks`: `live_voice_say` goes only to the call's socket, in order, with the last one `final`; a slow socket loses none; an interruption makes older generations stale; without `device.speaks`, `replies.available` is false and the answer is text
- [X] T061 [P] [US6] In `http/tests/live_voice_frames.rs`, test `reply_audio`: accepted once for the agent's message in this conversation, and published to every tab; `reply_audio_refused` for another conversation, a person's message, a message that has audio, a voice that runs on the server, a file that isn't stored audio; refused for a scoped key
- [X] T062 [P] [US6] In `web/lib/liveVoice/session.test.ts`, test: segments play in order; a stale one is dropped; interrupting, turning replies off and ending the call stop the sound at once; the upload holds only what was heard; a voice that fails or falls behind goes on in text and says why

### Implementation

- [X] T063 [P] [US6] Turn on `any-tts/accelerate` for macOS in the root `Cargo.toml` and `crates/vizier-core/Cargo.toml`, and check that Linux and Windows builds don't change
- [X] T064 [US6] In `core/live_voice/{frame,session}.rs`, `core/transport/frames.rs` and `http/src/topic.rs`, send a reply's segments as `live_voice_say` when speaking runs on the device, with the segmenter and generation counter used today (depends on T060)
- [X] T065 [US6] Add `reply_audio` to `core/transport/frames.rs` and `http/src/topic.rs`. Its checks and the write live in `core/service/topics.rs`. Record usage as in T047 (depends on T061)
- [X] T066 [US6] In `web/lib/liveVoice/session.ts` and `web/screens/chat/useLiveVoice.ts`, speak segments through the transport, making the next while one plays, own the `speaking` state, and upload what was heard and send `reply_audio`. Apply the limit from T059. Include the voice in the question of T041 (depends on T062, T064, T065)
- [X] T067 [US6] In `web/stores/turns.ts`, when the person asked for a spoken reply to a typed or recorded message, make the audio on arrival, only on the device that asked, and attach it with `reply_audio` (depends on T065, T066)
- [X] T068 [US6] Show the approved "reply shown as text, and why" state in `web/screens/chat/LiveCallRow.tsx` and `web/screens/companion/Talk.tsx`, and speak there too (depends on T030, T066)
- [X] T069 [US6] Regenerate the API lock, `web/api/schema.d.ts` and the proto if step 3 changed them, and add voice on the device to `docs/src/configuration/live-voice.md`, `docs/architecture/live-voice.md` and `docs/feature-map.md` (depends on T065, T067)
- [ ] T070 [US6] Run quickstart section 3 and measure SC-004 on a release build, into `specs/101-on-device-speech/research.md` R10 (depends on T067, T068)

**Checkpoint**: delivery step 3 is complete.

---

## Phase 10: Polish

Run T071 and T072 at the end of each delivery step, not only the last.

- [X] T071 Run `cargo test --workspace`, `cargo clippy --workspace --all-targets`, clippy and tests in `app/`, `just web-check`, `just test-scripts`, and alone the parts touched: `cargo test -p vizier-core --no-default-features --features provider-media`, and `-p vizier --no-default-features` with `role-worker` and with `role-gateway-http`
- [X] T072 Search the change for spec, FR, R and task ids in code comments, for text shown to people that breaks `PRODUCT.md`, and for new `lint:tokens` findings in `design/` and `webui/`; fix them
- [X] T073 [P] Label the pull request of step 2 and of step 3 `full-ci`, so `.github/workflows/ci.yml` builds the app on macOS and Windows (only when the user asks for a pull request)

---

## Dependencies

```text
Setup → Foundational → US1 (step 1, ships alone)
                         └→ US2 ──┬→ US4 → US3 → US6 (step 3)
              mockup gate (T030) ─┴→ US5 (needs US4's lib/speech)
```

- US2 needs US1: without it a gateway would still have its own way to load a model.
- The mockup (T029) needs no code and can be drawn at any time; reviewing it early removes the only wait on the user before step 3.
- US5's channel note (T056) and docs (T057) need only US2.
- US6 also waits for T059, which needs computers I don't have.

## Parallel examples

- **US1**: T004, T005, T006 and T007 together; T014 and T016 beside the main line T008 → T013.
- **US2**: T018 to T021 together, and T029 beside the whole story.
- **US4**: T031 to T034 together; T040 beside T035 to T039.
- **US3**: T043 to T045 together; T048 and T049 touch different files.
- **US5**: T052 and T053 together; T056 and T057 beside T054.
- **US6**: T060 to T063 together.

## Implementation strategy

1. **MVP**: phases 1 to 3. It helps every split cluster, changes no setting and needs no mockup.
2. **Step 2**: phases 4 to 8. Don't release after phase 4 alone: it takes speech away before the app gives it back.
3. **Step 3**: phase 9, starting with the measurement.
4. All of it stays on this branch, as decided. Commit after each task or group that belongs together.
