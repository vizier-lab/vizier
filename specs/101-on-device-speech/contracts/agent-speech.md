# Contract: speech through the agent's worker

Two operations are added to `AgentsClient` (`crates/vizier-core/src/agents_client.rs`), beside the ten in `specs/048-agent-service-seam/contracts/agents-client.md`. Both travel on `agent.{id}.cmd` and address the agent only.

| Operation | Takes | Returns |
|---|---|---|
| `transcribe` | conversation, recording (`VizierAttachment`, already stored) | text; empty means nothing intelligible |
| `speak` | conversation, text of one segment | PCM16 mono 16 kHz bytes |

## Rules

1. **The worker decides how.** It uses the running agent's own `VizierStt`/`VizierTts`, language, voice and speed. The caller sends none of them, so a saved change applies from the next sentence, on every gateway.
2. **Off the command loop.** Each request runs in its own task, like `RunCheck`. It never waits for a turn, and a turn never waits for it.
3. **A recording travels by reference.** A sentence may be 60 s (1.9 MB), over the bus's 1 MiB limit.
4. **Speech comes back as raw bytes**, not inside JSON: the reply envelope has kind `agent_audio_reply` and the PCM as its payload. JSON would inflate it past the limit.
5. **Audio over the limit goes through the blob store.** When a segment's PCM is over `MAX_PAYLOAD`, the reply is the JSON reply `AudioStored { key }`; the caller reads the blob and deletes it. Keys are `speech/{uuid}`; the cleanup sweep removes any older than a day.
6. **Only the caller gets the audio.** It is a direct reply, never a session event. "Audio never rides the bus" becomes "audio never rides the session broadcast".
7. **Usage is recorded on the worker**, in the conversation the request names.

## Failures

| Case | Caller sees | The call |
|---|---|---|
| Nobody holds the agent | `AgentUnavailable(NoOwner)`, at once | stays open, sentence reported as failed |
| Worker lost, or too old to know the operation | `AgentUnavailable(OwnerLost)`, after `SPEECH_TIMEOUT` (120 s: a long sentence on a slow worker takes over a minute) | same |
| Agent has no recogniser any more | refusal `no_recognizer` | ends with `agent_changed` |
| Agent has no voice any more | refusal `no_voice` | goes on in text; `replies` control sent |
| Model or provider failed | its message | stays open, shown as today |

An older worker drops a command it can't decode and doesn't answer, so the timeout is the signal. The vizier bus already refuses mixed builds; only a NATS cluster can meet this, during an upgrade.
