# Contract: what a spoken sentence carries

Adds to `specs/055-live-voice/contracts/live-voice-frames.md` and `specs/097-live-voice-controls/contracts/`. Everything is optional, so older clients and servers are unaffected.

## Client to server

```json
{ "live_voice_utterance_end": {
    "utterance_id": "u-3",
    "client_tools": [], "client_categories": [], "client_context": [],
    "model_override": { "provider": "anthropic", "model": "…" },
    "effort_override": "high",
    "attachments": [ { "filename": "plan.pdf", "content": { "local": "…" } } ],
    "metadata": { "replying_to": [ { "file": "plan.pdf" } ] }
} }
```

- The fields have the shape and the checks they have on a typed message.
- They apply to this sentence only. Without tools and notes, the newest ones of the call are used.
- `live_voice_start` still takes the tools and notes, and nothing more.

## Server to client

```json
{ "transcript": { "utterance_id": "u-3", "text": "…", "submitted": true, "carried": true } }
```

`carried`: the sentence was submitted with the extras of its end frame. Missing or `false`: files and references were not used, and the client keeps them.

## Refusals

A sentence that a typed message's checks would refuse is not submitted. The client gets `transcript` with `submitted: false`, then an `error` control of kind `refused` with the same words, and **the call goes on**. No model is chosen in place of the refused one.

| Case | Typed | Spoken |
|---|---|---|
| may not choose a model | `model_override_forbidden` | the same message |
| the model is gone | `model_override_unavailable` | the same message |
| a malformed tool or note | its code | the same message |
| an attachment that is not an upload | `invalid_attachment` | the same message |

The checks run before recognition, so nothing is transcribed for a sentence that can't be sent.

## Parity test

One test sends the same extras typed and spoken, and compares the two requests as the agent receives them. It takes `VizierRequest` apart field by field, without `..`, so a new field does not compile until someone decides whether speech carries it. The fields that may differ: `timestamp`, `client_timestamp`, `content` (words, or a recording with its words), `spoken`, `expect_audio_reply`, `queue`, and the in-process ones (`trace`).
