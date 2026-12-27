# Contract: topic socket and API additions

All additive: `API_VERSION` 1.9 → 1.10, with `api.lock.json`, `webui/app/api/schema.d.ts` and the proto regenerated. A client that knows none of this works as before in server mode.

## REST

**`GET /utils/capabilities`** gains `local_speech: "server" | "device"`.

**Agent detail** gains `speech`:

```json
{
  "hears":  { "runs": "server" },
  "speaks": { "runs": "device", "model": "Kokoro-82M", "voice": "af_heart", "speed": 1.0 }
}
```

- `runs` is `off`, `server` or `device`. `model` and its settings are present only for `device`; `hears` carries `language`.
- `live_voice` stays, and means "a call works from any client". It is `false` when `hears.runs` is `device`, so an older client hides the call button instead of failing.

## Voice message from a device

The existing request, with its transcript: `{"content": {"audio_chat": [attachment, "the words"]}, "expect_audio_reply": true}`.

In device mode `audio_chat: [attachment, null]` for an agent with a local recogniser is refused before a turn starts: `client_error` code `speech_on_device`.

## Live call

| Frame | Direction | Change |
|---|---|---|
| `live_voice_start` | client | gains `device: { "hears": bool, "speaks": bool }`, default both false |
| `live_voice_utterance_text` | client | new: `{ utterance_id, text }`, or `{ utterance_id, error }` when recognition failed |
| `live_voice_say` | server | new, to the call's own socket only: `{ generation, seq, text, final, history_uid }` |
| `reply_audio` | client | new: `{ history_uid, filename, url }`, an uploaded recording of a spoken reply |

1. A start without `device.hears` for an agent whose `hears.runs` is `device` is refused: `error` with the new reason `on_device_only`, whose message says to use the desktop app. Nothing is left behind.
2. Audio frames and `live_voice_utterance_end` are sent as today: they keep the recording and stop the reply being spoken at once. The server stores the WAV, sends `heard`, and then waits for the text instead of recognising.
3. Waiting must not block the socket's reading loop: the text arrives on the same socket. Closed sentences wait in the session, in order; a text for an unknown one is ignored.
4. The server may close a sentence itself at its length limit. `heard` for a sentence the client has not ended tells it to start recognising.
5. Empty text is `unintelligible`, and `error` is `provider_failed`; both as in server mode.
6. `live_voice_say` is never dropped for a slow socket (only `live_voice_speech` is). The client speaks segments in order, drops any whose `generation` is stale, and owns the `speaking` state while it has some.
7. If the device can't speak (`device.speaks` false), the call answers in text: `replies.available` is false.

## `reply_audio`

Accepted for an entry of this socket's own conversation that is an agent's message with no recording yet, when that agent's voice runs on the device. The file must be a stored audio upload under the usual limits. Otherwise `client_error` code `reply_audio_refused`. The entry is published again, so every tab draws its player. Scoped keys can't send it (existing rule).

## Unavailable

| Where | What it says |
|---|---|
| WebUI in a browser | microphone and call button disabled, with the reason and what would work |
| Scoped key | `on_device_only` |
| Chat platforms | the agent is told in the message's notes that it can't listen to voice messages here, so it asks the person to type |
| Tools | `stt_transcribe` and `tts_generate` are not registered |
