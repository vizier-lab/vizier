# Data Model: Live Voice Controls

No table, migration or stored format changes.

## `LiveVoiceSession` (in memory, server)

| Field | Change | Meaning |
|---|---|---|
| `generation` | narrowed | Audio only. Moves on every finished sentence, on turning replies off, and on a cancel. |
| `cancelled` | new counter | Moves when the call cancels its work (`abort_turn`). A follower that began under an older value stops. |
| `following` | replaces `busy: bool` | How many sentences are being followed, held by a drop guard. |
| `voice` | new async lock | Held while one reply is spoken. Guards the per-reply counters and recording. |
| `delivered` | new | The `history_uid`s already delivered, so a reply reached by several followers is spoken once. |
| `spoken_replies` | new, default `true` | The person's choice. |
| `lane_lost_at` | replaces `last_activity` | When the sweeper first saw the client's lane closed. Cleared by a rebind. |

**Derived**: replies are spoken when `spoken_replies && engines.can_speak()`.

## States

The states and their words on the wire are unchanged.

| From | On | To | Also |
|---|---|---|---|
| Listening | sentence sent | Waiting | |
| Waiting | sentence finished | Waiting | generation moves; the task goes on |
| Waiting | reply, spoken | Speaking | |
| Waiting | reply, not spoken | Listening, or Waiting while others are followed | |
| Speaking | sentence finished | Listening, then Waiting when it is sent | generation moves |
| Speaking | replies turned off | Listening, or Waiting while others are followed | generation moves |
| any running | lane closed for 30 s | Ended (`connection_lost`) | the task is not cancelled |

"Muted" is not a state: it is drawn by the client over `listening` and `waiting`.

## `LiveVoiceSettings` (stored with the agent)

`idle_stop_seconds` loads and saves as before and is not read (#82).

## Client

| Item | Where | Default |
|---|---|---|
| `muted` | the call's view; not kept | `false` on every start |
| `spokenReplies` | `localStorage`, `vizier.live-voice.spoken-replies` | `true` |
| `canSpeak` | the call's view, from the server's `replies` | the agent detail's `tts` until the first one |
