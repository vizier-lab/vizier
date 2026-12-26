# Contract: Live Voice Frames, changes

Additions to [055's contract](../../055-live-voice/contracts/live-voice-frames.md). Everything not named here is unchanged. Both sides ignore keys and types they do not know, so either end may be older.

## Client to server

### `live_voice_start`

```json
{ "live_voice_start": { "language": "en", "spoken_replies": false } }
```

`spoken_replies` is optional. Absent means `true`. On a reconnect it replaces the call's current choice.

### `live_voice_replies` (new)

```json
{ "live_voice_replies": { "spoken": false } }
```

- Applies to a running call of the same owner; otherwise ignored.
- `false` stops the reply being spoken, without cancelling anything.
- `true` applies from the next reply.
- A scoped `live_voice` key may send it.

### `live_voice_utterance_end`

The frame is unchanged; what it does is not:

| Then | Before | Now |
|---|---|---|
| The agent works | cancelled the turn | the words steer the running turn |
| A reply is spoken | stopped it, new turn | the same |
| Too short, or not understood | cancelled the turn if long enough | nothing is cancelled; a reply being spoken stops only when the sound was long enough to be a sentence |

`live_voice_interrupt` still stops the audio and cancels the turn.

## Server to client

### `live_voice` / `replies` (new control)

```json
{ "live_voice": { "type": "replies", "available": true, "spoken": false } }
```

| Field | Meaning |
|---|---|
| `available` | The agent has a voice. `false`: hide the control; answers come as text. |
| `spoken` | The person's choice as the server holds it, whether or not a voice is available. |

Sent after `live_voice_start` (first and repeated), after `live_voice_replies`, and when the agent's speech settings change during a call.

### `live_voice` / `state`

- `generation` moves on every finished sentence and when replies are turned off, not only on an interruption. A client goes on dropping audio below the newest generation it has seen.
- `waiting` may follow a finished sentence directly: the task goes on.
- `idle` is no longer sent as a reason. `connection_lost` now also ends a call whose client did not come back within 30 seconds.

## Agent detail (REST and gRPC)

No field is added or removed.

| Field | Now |
|---|---|
| `live_voice` | `true` when the agent has a recogniser, with or without a voice |
| `live_voice_missing` | only ever `recognizer` or absent |

Their descriptions change, so the OpenAPI document, `webui/app/api/schema.d.ts` and the generated proto are regenerated.

## `CallRow` (design)

| Prop | Type | Meaning |
|---|---|---|
| `muted` | `boolean` | Draws "Muted", a grey dot and a flat waveform while `listening`; the button alone while `speaking` |
| `onMutedChange` | `(muted: boolean) => void` | Absent: no mic button |
| `spokenReplies` | `boolean` | The speaker button's state |
| `onSpokenRepliesChange` | `(on: boolean) => void` | Absent: no speaker button (no voice) |

The buttons are `aria-pressed` toggles with fixed names, "Mute microphone" and "Turn off spoken replies"; pressed means off. They show while the call runs, in every state but `ended` and `failed`.
