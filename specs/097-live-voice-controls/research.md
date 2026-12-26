# Research: Live Voice Controls

Read from the code on 2026-12-26 (`f98a59fd`). File references are to that commit.

## R1. Why speaking cancels a task

`LiveVoiceSession::close_utterance` calls `abort_turn(BargeIn)` for every sentence long enough to be one, before recognition runs. `abort_turn` moves the audio generation, sends `Command("abort")` when `busy`, and sets `Listening`. So a noise that recognition later rejects has already cancelled the task.

**Decision**: a finished sentence never sends an abort. It only silences the reply being heard, by moving the generation (`silence_reply`). `abort_turn` stays for what really cancels: the `live_voice_interrupt` frame and forced endings (`end_one`, `move_owned_elsewhere`).

**Rationale**: when a reply is being spoken, its turn is already over in the agent (the final `Message` is what gets spoken), so the abort did nothing useful there. When the agent is working, cancelling is exactly what must stop.

**Alternatives**: abort only when `Speaking` (needs a state check that races with the turn's end, and gains nothing); decide after recognition (the reply would play on for the seconds recognition takes).

## R2. The audio generation must stop meaning "the turn"

`run_turn_with` leaves its loop when the generation moved. With R1 every sentence moves the generation, so the running task's follower would leave and its reply would never be spoken.

**Decision**: split the two meanings. The generation covers audio only, and `speak_reply` reads it when it starts to speak. Whether a turn is still followed is a second counter, `cancelled`, moved only by `abort_turn`.

**Consequence for the client**: none of its rules change. It silences itself at the end of a sentence and refuses audio at or below that generation; the server's bump is what lets the next reply through. Moving the generation on *every* sentence, also while nothing is heard, is therefore required, not a side effect: without it the task's reply would be refused.

## R3. Giving the sentence to the running turn

The agent already has steering (`agents/steer.rs`): a waiting `Mode::Steer` request is read by the running turn at its next round boundary, saved in the turn (`steer_turns`, fenced), and its sender gets `VizierResponseContent::Steered`. If the turn ends first, the same request runs as a turn of its own and its sender gets that turn's frames. That is FR-001 and FR-003 with no new engine path. Spoken requests are kept out by two rules in `steer::mode`: only `Chat` content steers, and `spoken` never does.

**Decision**: `mode` treats `AudioChat(_, Some(words))` as those words, and drops the `spoken` rule. `AudioChat(_, None)` (a recorded voice message, not yet recognised) still queues.

**Rationale**: the only reason for the `spoken` rule was that a steered message's sender gets no reply to speak; R4 removes it. `read_steered` builds the text with `to_prompt`, which already renders a voice message with its transcript.

**Alternatives**: a second message injected as plain `Chat` (loses the recording in the thread, FR-007); a new request kind (more surface, same result).

## R4. One reply, spoken once, whoever started the turn

Each sentence has a follower: it owns the reply channel of the request it sent. Its possible outcomes:

| The follower sees | It means | It does |
|---|---|---|
| `Message` | the sentence ran as a turn | delivers the reply |
| `Steered` | a running turn read it | waits for that turn's answer in the conversation's events, and delivers it |
| `Abort`, `Error`, `Empty`, channel closed | cancelled or failed | ends |

The turn that read it may be one of the call's own, or one the call did not start: a typed message, or background work that woke the agent. All of them publish their frames as `SessionFrame::Response` (`topic.rs`, `broadcast_sender`, `publish_reply`).

**Decision**: after `Steered`, follow `subscribe_session_events()` for this conversation until a frame that `ends_turn()`. The subscription is opened before the request is sent. Events stamped earlier than the `Steered` frame are skipped, so the reply of a turn that ended in between is not taken for the answer. Before speaking, a follower claims the reply's `history_uid` on the session; only the first claim delivers. A lagged subscription goes on reading.

**Rationale**: no question of "is one of my turns running", which would race. A task's own follower and any number of sentences that steered it all reach the same reply, and it is spoken once. This changes a documented rule ("your words wait for their own turn" behind a typed message) in the way FR-001 and FR-002 ask.

**Alternatives**: have the engine send the final reply to every steered sender (changes a contract that Discord, Telegram and REST rely on to end quietly); keep typed turns unsteerable by voice (breaks FR-001 for exactly the case of a long typed task).

## R5. Several followers at once

`busy` is a bool and `turn_seq`, `reply_segments`, `reply_pcm` belong to "the" turn.

**Decision**: `busy` becomes a count held by a guard that decrements on drop. Speaking takes an async lock, so two replies are never interleaved, and the per-reply counters are reset inside it. When a follower ends, the state is `Waiting` while others remain and `Listening` otherwise.

**Ordering**: today `run_turn_with` is spawned before it sends, so two sentences could swap. The send is moved out of the spawned part and awaited by the socket; only following is spawned.

## R6. Turning spoken replies off

**Decision**: the session holds `spoken_replies` (the person's choice) and asks its engines `can_speak()`. Replies are spoken when both hold, read at the moment a reply is delivered. The request's `spoken` flag, which adds `SPOKEN_TURN_NOTE`, is set from the same answer when the sentence is sent. Turning off calls `silence_reply()`: the segment loop sees the generation moved and drops the synthesis in flight; the turn is untouched.

**Rationale**: silencing by generation also gives "off and on within one reply stays silent" for free. No synthesis means no media usage row (SC-004).

**Limit**: a task told at its start that its answer is read aloud keeps that note if the choice changes while it works. The reply is delivered by the choice in force at its end.

## R7. Where the choice lives

**Decision**: the client remembers it (`lib/remember.ts`, one key per browser), sends it in `live_voice_start` (also on every reconnect, which re-sends start) and in a new `live_voice_replies` frame when it changes. Absent means spoken, so older clients are unchanged. The server answers with a `replies` control saying whether the agent can speak and whether it will; sent at start, on a change, and when the agent's speech settings change, which is how the speaker button appears and goes during a call.

**Alternatives**: a per-user server setting (the choice is about where the person is, not who they are); reading the agent's `tts` flag in the page (stale during a call).

## R8. Calls without a voice

**Decision**: `live_voice_available` asks only for a recogniser, and `live_voice_missing` can only name the recogniser. `CascadeEngines` holds `Option<VizierTts>` and `LiveVoiceEngines` gains `can_speak()`, `true` by default. `follow_agent` keeps the call when the voice is removed. A voice that is set up but cannot start fails the call's start as today: it is a fault to report, not a choice.

A turn delivers through the session's current engines rather than those it began with, so removing the voice while the agent works takes effect on that reply.

## R9. No timeout, but no leaked calls

The idle sweeper is today the only thing that removes a call whose client vanished: closing the socket marks the lane closed (`ClientConnection::is_open`), and nothing ends the call until audio is sent to it.

**Decision**: the sweeper stays with a different rule: a call whose lane has been closed for 30 seconds without a rebind ends with `connection_lost`. `last_activity`, `touch` and `idle_limit` go. The ending does not cancel a running task: the person asked for it, and its text is still saved. `idle_stop_seconds` stays in `LiveVoiceSettings`, unread, and joins the `enabled` flag in #82. The `idle` reason stays on the wire for older servers.

**Half-open connections**: the socket pings every 30 s and closes after `ws_idle_timeout_secs` without a pong, so a machine that loses power is noticed by that and then released. SC-006 says so.

## R10. Mute

**Decision**: mute is the client's alone; no frame. Muting (1) ends the open sentence through the same code as a natural end, (2) disables the audio track, (3) stops feeding both the chunk sender and the voice gate, and (4) clears the pre-roll. Unmuting reverses 2 and 3.

**Rationale for 3**: `EnergyVad` lets its floor follow quiet audio. Fed zeros, the floor falls to 0 and the gate drops to its absolute minimum (0.008 RMS), so room noise would open a sentence after unmuting (FR-011).

The device stays open: closing it would bring the permission path back and make unmuting slow. `track.enabled = false` is not a `track.onended`, so the lost-microphone path is not triggered.

## R11. The thread

A steering message is drawn by `trail.ts` as a `steer` block only when its content is `chat`; a voice one read mid-turn would start a new turn and split the answer. It must accept `audio_chat`, and `MessageList` must draw the voice message there. `PendingAudio` (a player waiting for the reply's recording) must not show when replies are not spoken, or it waits for a recording that never comes.

## R12. Testing

Dummyplug's recogniser always hears `"dummyplug transcript"`, so a spoken sentence cannot drive a dummyplug tool call.

**Decision**: automated end-to-end tests run the real engine with a dummyplug agent and a `LiveVoiceSession` over scripted engines (the `LiveVoiceEngines` seam the unit tests already use), in `crates/vizier-core/tests/dummyplug_e2e.rs`. By hand, a long task is started by typing and steered by voice, which needs no particular words.

**Alternative**: teach dummyplug's recogniser to read words out of the WAV. Not needed, so not added.
