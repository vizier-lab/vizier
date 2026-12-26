# Implementation Plan: Live Voice Controls

**Branch**: `097-live-voice-controls` | **Date**: 2026-12-26 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/097-live-voice-controls/spec.md`

## Summary

Five changes to a live voice call: speaking steers a running task instead of cancelling it, the microphone can be muted, spoken replies can be turned off, silence never ends a call, and an agent needs only a recogniser to take one.

Steering reuses the agent's existing path. A spoken sentence is allowed to steer like a typed one; if the running turn reads it, the call waits for that turn's reply in the conversation's events and speaks it once, and if not, the sentence runs as its own turn. For that the session stops using one counter for both "this audio is stale" and "this turn is cancelled". Mute is entirely in the client. Spoken replies are a choice the client remembers and the server obeys, so nothing is synthesised or paid for while they are off.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript 5 / React

**Primary Dependencies**: tokio, axum, the existing `VizierTransport`; Lucide (the `mic-off` icon). No new dependency.

**Storage**: none changed

**Testing**: `cargo test`, vitest, Storybook stories; end-to-end: dummyplug steps in [quickstart.md](quickstart.md), and automated ones in `crates/vizier-core/tests/dummyplug_e2e.rs`

**Target Platform**: server, browsers, and the desktop app through the same WebUI

**Project Type**: web application with an engine library

**Performance Goals**: sound stops within 200 ms of turning replies off (done in the client, before the round trip)

**Constraints**: older clients keep working; no audio on the bus; one call per person

**Scale/Scope**: the `live_voice` module, one rule in `steer.rs`, one socket handler, one design component, one hook

## Constitution Check

| Gate | Result |
|---|---|
| I. Lean | Pass. No new crate or trait; one method on an existing trait, one client frame, one control. The idle clock is removed. |
| II. Trait-based | Pass. "Has a voice" is `LiveVoiceEngines::can_speak`, not a branch on the provider. |
| III. Self-contained | Pass. Nothing external. |
| IV. Portability | Pass. Nothing platform-specific. |
| V. Errors and logging | Pass. `VizierError`, `tracing`. |
| Design before UI code | Pass. [mockup.html](mockup.html) shown on 2026-12-26; built in `design/` with stories before `webui/`. |
| API change carries its proto | Applies. Field descriptions change: regenerate and commit. No new operation. |
| End-to-end with dummyplug | Applies. Quickstart 1 to 7 and new automated tests. |
| Compatibility tracked | Applies. `idle_stop_seconds` goes on #82. |
| Matching submodule branches | Open. Neither submodule changes. `just checkout` would run `submodule update` and move `dummyplug` off the commit it is on, so it waits for the user's word. |

Checked again after design: no violations.

## Project Structure

### Documentation (this feature)

```text
specs/097-live-voice-controls/
├── spec.md
├── mockup.html
├── plan.md
├── research.md
├── data-model.md
├── contracts/live-voice-frames.md
├── quickstart.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── agents/steer.rs                  # a voice message with its words steers
├── live_voice/session.rs            # followers, silence_reply, delivery, the closed-lane sweep
├── live_voice/engines.rs            # can_speak, optional voice
├── live_voice/frame.rs              # live_voice_replies, spoken_replies, the replies control
├── live_voice/mod.rs                # the sweep's constants
├── schema/agent.rs                  # idle_stop_seconds: kept, not read
└── service/agents.rs                # live_voice_available, live_voice_missing
crates/vizier-core/tests/dummyplug_e2e.rs
crates/vizier-http/
├── src/topic.rs                     # the new frame; send, then follow
└── tests/live_voice_{barge_in,session,frames}.rs
crates/vizier-schema/proto/          # regenerated

design/src/
├── icons/map.ts                     # mic-off
└── components/CallRow/              # the two controls, "Muted", stories

webui/app/
├── lib/liveVoice/{session,capture,frames,words}.ts
├── lib/{trail,companion,remember}.ts
├── api/{frames.ts,schema.d.ts}
└── screens/
    ├── chat/{useLiveVoice.ts,ChatView.tsx,MessageList.tsx}
    └── companion/Talk.tsx

docs/src/configuration/live-voice.md
docs/architecture/{live-voice,agents}.md
DESIGN.md                            # the call row's controls
```

**Structure Decision**: every change goes where live voice already lives; no new module.

## Order of work

1. **Session groundwork**: split the counters, count followers, lock speaking, send before following. Behaviour is unchanged, and the current tests stay green.
2. **Steering** (story 1): `steer::mode`, stop aborting on a sentence, follow after `Steered`, claim the reply, draw the voice message inside its turn.
3. **Mute** (story 2) and the call row in `design/`.
4. **Spoken replies** (story 3): the frame, the control, the remembered choice, the note.
5. **Length** (story 4): replace the idle sweep.
6. **No voice** (story 5): needs step 4.
7. Docs, proto, #82, quickstart.

Steps 2, 3 and 5 don't depend on each other.

## Risks

| Risk | Guard |
|---|---|
| A sentence arrives as the task ends | Both outcomes come from the queue's own lock, so it is read or it runs, never both or neither. Tests pin each side. |
| A reply spoken twice, or the wrong turn's reply spoken | The claim by `history_uid`, and skipping events older than `Steered` (R4). |
| The reply to a steered task is refused by the client as stale | The generation moves on the server for every finished sentence (R2). A client test plays a reply after steering. |
| A follower that never ends keeps the row on "Waiting" | It ends on any frame that ends a turn, on a cancel, and when the call ends. |
| Tests that pin the old behaviour | `live_voice_barge_in.rs`, the idle tests in `session.rs`, `a_spoken_message_waits_for_its_own_turn`, and the availability test in `service/agents.rs` are rewritten to the new rule, not deleted. |

## Complexity Tracking

No violations to justify.
