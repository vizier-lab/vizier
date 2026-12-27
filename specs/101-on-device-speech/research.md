# Research: On-Device Speech

## R1. How the gateway asks the worker

**Decision**: two operations on `AgentsClient`, `transcribe` and `speak`, sent on `agent.{id}.cmd`. A new `LiveVoiceEngines` implementation, `AgentSpeech`, calls them and replaces `CascadeEngines`.

**Rationale**: `AgentsClient` is the only way the gateway may reach an agent, and `LiveVoiceEngines` is the only way a call reaches speech, so no caller changes. `RunCheck` already shows the pattern for slow work: it is spawned off the command loop. A single process takes the same path over the in-process bus.

**Alternatives**: a subject of its own (a second subscription per agent, for nothing gained); letting the worker own the call session (it would need the socket, the client's tools and the registry moved); sending the recording as `AudioChat(…, None)` and letting the turn recognise it (the words are needed before the turn, to steer and to refuse an unintelligible sentence).

## R2. Moving audio within the 1 MiB limit

**Decision**: recordings go by reference, since they are stored before recognition anyway. Speech comes back as 16 kHz PCM in a raw reply envelope, and through the blob store when it is larger.

**Rationale**: a sentence may be 60 s, or 1.9 MB. A segment is at most 400 characters. At 32 KB/s the limit is 32 s of speech, which a segment reaches only at a slow speed. JSON would add a third or more. Converting to 16 kHz on the worker also sends less than the voice's own 24 kHz.

**Consequence**: today a sentence whose upload fails is still recognised. It now fails with a message, because the worker has nothing to read. A blob store that is down already breaks the rest of the chat.

**Alternatives**: raising the limit (every bus and NATS deployment is affected); Opus (a new encoder to save bandwidth inside one data centre).

## R3. Following saved settings

**Finding**: `follow_agent` runs only in the process that served the save, so with several gateways a call held by another one keeps the old speech settings until it ends.

**Decision**: the worker always answers with the agent's current settings. The gateway's knowledge of whether there is a voice is a hint, corrected by the worker's `no_voice` and `no_recognizer` refusals.

## R4. Where the setting lives

**Decision**: `local_speech` in `vizier.yaml`, with `server` as the default.

**Rationale**: it is about the deployment's hardware, set by the operator, and every node reads that file. Serde's own error names the accepted values.

**Alternatives**: a stored setting changed in the WebUI (agents must be rebuilt on every worker when it changes); per agent (the spec rejects it).

## R5. Device recognition in a call

**Decision**: audio still streams to the server, which keeps the recording and closes the sentence. The app recognises its own copy and sends the words in `live_voice_utterance_text`.

**Rationale**: silencing the reply, the recording, the drawn voice message and the length limit all work as they are. The audio is 32 KB/s, small beside recognising it. The text must be a separate frame, because the sentence's end stops the reply at once and must not wait for recognition.

**Watch**: `drive_utterance` waits for recognition inside the socket's reading loop today. Waiting there for a frame from the same socket would never end, so closed sentences wait in the session.

**Alternatives**: uploading each recording from the app after recognition (fewer bytes on the socket, but the voice message appears late and the client repeats the server's rules).

## R6. Device speech in a call

**Decision**: the server segments the reply as today and sends the text (`live_voice_say`) to the call's socket. The app speaks it, then uploads what was heard and names it in `reply_audio`.

**Rationale**: the segmenter's rules (no code, tables or links) stay in one place, and the generation counter already drops stale segments. A socket frame, like `ui_page_state`, needs no new REST operation. The upload uses the existing route and limits.

## R7. Which half runs where

**Decision**: a derived `SpeechPlace` for hearing and one for speaking, from one function. An agent builds a server model only for `Server`. That alone keeps the models off, leaves the tools unregistered and lets the agent start.

**Rationale**: a provider is either Vizier's own model or not, which is one method on the provider enums beside `credentials()`. `dummyplug` counts as hosted, so device mode can be tested offline.

## R8. The app's models

**Decision**: a small public module in `vizier-core`, `local_speech`, over the existing Whisper and Kokoro code: list, status, download, delete, transcribe, speak, rooted at a folder the caller names. The app wraps it in commands.

**Rationale**: the app already links `vizier-core/full`, so there is no new dependency. The code stays in the engine because the engine uses it too.

**Safety**: the name comes from a server the person signed in to. Today `resolve_repo` accepts any `owner/repo`, and Kokoro's weights are a `.pth` file. The app therefore looks names up in a fixed list. Downloads are checked by size today; the SHA-256 that Hugging Face publishes is added.

**Retries**: the downloader tries up to 100 times with growing waits. The app needs fewer, and to stop when cancelled, so both become parameters.

**One copy per computer**: models go in `<app data>/speech`. One already in the *This computer* workspace is hard-linked. Using that workspace directly was rejected: it can move, be locked, or not exist.

## R9. Voice messages from chat platforms

**Finding**: they are not transcribed automatically anywhere today. WhatsApp and Discord hand the file to the agent, which may call `stt_transcribe`. Telegram voice notes are not fetched at all.

**Decision**: in device mode the tool is gone, and the message's notes tell the agent it can't listen here and should ask the person to type. The message still reaches the agent, because a model that takes audio can hear it. FR-021 is reworded to match. Fetching Telegram voice notes is a gap of its own and stays out.

## R10. Measurements

Taken on 2026-12-27 on one Apple M5 with 16 GB, idle and on mains power. **No older, Intel, Windows or Linux computer has been measured.**

**Whisper `ggml-small`**, a 7.5 s clip, dev build (`measure_agents_on_one_model`): 0.95 to 1.06 s once loaded, 1.5 s the first time, 1.4 to 1.5 s with two at once. About 0.6 GB of memory. The file is 488 MB.

**Kokoro**, release builds of a small program over `any-tts` 0.2.0, three runs each:

| Text | Sound | Today (CPU) | `accelerate` | `metal` |
|---|---|---|---|---|
| 20 characters | 1.8 s | 1.0 s | 0.6 s | 0.4 s |
| 71 characters | 4.6 s | 2.6 s | 1.5 s | 1.0 s |
| 294 characters | 18.3 s | 10.4 s | 6.3 s | 4.2 s |
| Time per second of sound | | 0.57 s | 0.34 s | 0.23 s |
| Loading | | 0.4 s | 0.3 s | 9.6 s, and 8.6 s for the first sentence |

About 1.8 GB of memory (dev build, CPU). The file is 327 MB. The same 71 characters take 6.5 to 8 s in Vizier's dev build, so speed is judged on release builds only.

**What this decides**

- *Recognition* meets SC-003 here with room to spare.
- *Voice* meets SC-004 here, since a reply's first segment is one sentence of 40 characters or more. The margin is thin without `accelerate`: a computer half as fast would speak slower than real time, with gaps between sentences.
- Turn on `any-tts/accelerate` for macOS, in step 3. It needs no download and uses a system library. `metal` is faster, but its first use takes 18 s, so it waits for a way to warm it up.
- Linux and Windows get no such help, so **step 3 starts by measuring an ordinary laptop on each**. If they can't keep up, the app says the computer is too slow for the voice and answers in text.
- A 400-character segment is about 25 s, or 0.8 MB at 16 kHz, so R2's blob path is rare.

**The trip to the worker (SC-009)**, `measure_the_trip_to_the_worker` in `crates/vizier-fleet/tests/vizier_bus.rs`: a gateway asks a worker that joined Vizier's bus over TCP, 500 sentences, twice. Dev build, same computer, other builds running: median 0.3 to 0.4 ms, 95% within 0.5 to 0.9 ms, worst 8.4 ms. The reply is 0.1 s of sound (3 KB), and both ends share one computer, so a data centre's network and a full-size reply (up to 1 MB) come on top. The limit is 150 ms.

**The app's model library with the published files**, `the_published_models_download_speak_and_listen` in `app/src-tauri/src/speech/mod.rs` (dev build): Kokoro with one voice and `ggml-tiny` download, match their checksums, and Whisper writes down word for word what Kokoro said. This checks that it works, not how fast it is.

**Not measured**: a Windows, Linux or older Mac laptop; SC-003 and SC-004 in the app itself; the trip on a cluster of several machines, or over NATS.
