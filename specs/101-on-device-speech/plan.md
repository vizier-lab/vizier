# Implementation Plan: On-Device Speech

**Branch**: `101-on-device-speech` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/101-on-device-speech/spec.md`

## Summary

Three steps. First, a call's speech moves from the gateway to the worker that runs the agent, through two new operations on `AgentsClient`. Second, `local_speech: device` stops every server process from loading Whisper or Kokoro, and the desktop app recognises speech instead. Third, the app also speaks the replies.

The engine's Whisper and Kokoro code is reused by the app, which already links it. The server keeps deciding what is said and when; the device only turns sound into words and words into sound.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript 5 / React

**Primary Dependencies**: existing only: whisper-rs, any-tts, tokio, axum, Tauri 3. No new crate; `any-tts` gains its `accelerate` feature on macOS

**Storage**: no schema change. Models in the app's data folder; oversized speech passes through the blob store

**Testing**: `cargo test`, vitest, Storybook; end-to-end: dummyplug steps in [quickstart.md](quickstart.md), automated in `dummyplug_e2e.rs` and `vizier-fleet`'s worker tests. Real models by hand

**Target Platform**: servers on Linux and macOS; the app on macOS, Linux and Windows; browsers

**Project Type**: engine library, server, desktop app and WebUI

**Performance Goals**: transcript within 2 s of a 10 s sentence and first sound within 2 s, for 90%; at most 150 ms added by the worker hop, for 95%. Measured figures are in [research.md](research.md) R10

**Constraints**: 1 MiB per bus message; older clients keep working; no server fallback in device mode

**Scale/Scope**: one agent-seam addition, one setting, four socket frames, one app module, a few WebUI states

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. No new crate. One setting with two values. `CascadeEngines` is replaced, not kept beside the new engine. |
| II. Trait-based | Pass. Worker speech is a `LiveVoiceEngines` implementation. Whether a half runs on the device is decided by one function; the session has two places that read it (justified below). |
| III. Self-contained | Pass. The default is unchanged. Models are downloaded only after the person agrees. |
| IV. Portability | Pass. The app builds both engines on all three systems today. |
| V. Errors and logging | Pass. |
| Design before UI code | **Open gate for step 2.** The download question, progress, unavailable states, settings page and agent-settings note need a reviewed mockup before any UI code. Step 1 has no UI. |
| API change carries its proto | Applies in steps 2 and 3. |
| End-to-end with dummyplug | Applies. Quickstart sections 1 to 3. |
| Roles independent | Pass. The gateway knows only `AgentsClient`. |
| Compatibility tracked | Applies. `live_voice: false` in device mode is kept for older clients, so it goes on #82. |
| Matching submodule branches | Not needed. Neither submodule changes. |

Checked again after design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/101-on-device-speech/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/{agent-speech,frames,app-speech}.md
├── checklists/requirements.md
├── mockup.html          # before step 2's UI
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── agents_client.rs, transport/{mod,wire}.rs, schema/commands.rs   # transcribe, speak, the raw audio reply
├── agents/mod.rs, agents/agent/mod.rs                              # answering them; no server model for Device
├── live_voice/{engines,session,frame}.rs                           # AgentSpeech; waiting sentences; say
├── speech.rs                                                       # new: SpeechPlace and the one function
├── local_speech.rs                                                 # new: models for a host app (provider-media)
├── stt/whisper.rs, tts/kokoro.rs, setup.rs                         # shared by it; checksum, retries, cancel
├── config/mod.rs, service/agents.rs, transport/frames.rs
└── channels/{discord,whatsapp}                                     # the note for the agent
crates/vizier-http/src/{topic,lib}.rs, src/api/v1/utils.rs, api.lock.json
crates/vizier-schema/proto/                                         # regenerated
crates/vizier-fleet/tests/worker.rs

app/src-tauri/src/speech/                                           # new: commands, supported list, folder
design/src/components/                                              # model download, unavailable state
webui/app/
├── api/transport/                                                  # the speech commands
├── lib/speech/                                                     # new: which device can do what
├── lib/liveVoice/{session,frames}.ts
├── stores/turns.ts                                                 # a voice message with its words
└── screens/{chat,companion,settings,agents/settings}/

docs/src/{configuration/live-voice,configuration/tools-embedding,fleet/guide}.md
docs/architecture/{live-voice,agents,desktop,tools}.md, docs/feature-map.md
```

**Structure Decision**: changes go where each part already lives. Three new modules: the place rule, the engine's public face for local models, and the app's commands.

## Order of work

1. **Speech on the worker** (story 1): the two operations and their wire form, `AgentSpeech`, removal of `CascadeEngines`, failures, fleet tests, the reworded bus rule and fleet sizing. Server only.
2. **Device mode, recognition** (stories 2 to 5):
   1. the setting, `SpeechPlace`, agents without server models, refusals, capabilities and agent detail;
   2. the mockup, and its review;
   3. `local_speech` and the app's commands;
   4. voice messages, then calls;
   5. settings, unavailable states, the channels' note, docs.
3. **Device mode, voice** (story 6): first measure the voice on an ordinary Windows and Linux laptop (R10), then `live_voice_say`, speaking in the app, `reply_audio`, spoken replies to voice messages.

2.1 already takes the models off every server, so it can be tested before the app can do anything.

## Risks

| Risk | Guard |
|---|---|
| Waiting for the device's text blocks its own socket | Sentences wait in the session, not in the reading loop; a test sends the end and the text on one socket. |
| Sentences reach the agent out of order | One queue, released from the front. |
| The first sentence after an agent moves waits for a model to load | The call says it is waiting; the 120 s limit covers a load, not a download, which happens while the agent is built. |
| A malicious server names a model to download | A fixed list in the app, and a checksum. |
| Slow computers can't speak in real time (likely: an M5 needs 0.57 s per second of sound today) | Accelerate on macOS; a measurement on ordinary laptops opens step 3; a computer that can't keep up answers in text and says why. |
| Both models take about 2.4 GB of memory on the person's computer | A model is loaded on first use and freed when the call or message is done with it for a while. |
| Workers get busier in server mode | The fleet guide's sizing, and device mode itself. |

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| The session reads `SpeechPlace` in two places instead of calling one trait | On the device, words arrive later as a frame and speech leaves as text; neither is a call that returns a result | A device `LiveVoiceEngines` that waits for a frame would block the socket's reading loop or need a second task and channel per sentence |
