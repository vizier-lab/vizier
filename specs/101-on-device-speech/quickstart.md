# Quickstart: checking On-Device Speech

`dummyplug` steps are offline. Steps marked **models** need the real local models.

## 1. Speech on the worker (step 1)

1. Start `examples/fleet/single-master` with an agent on `dummyplug` whose speech providers are also `dummyplug`.
2. Open its chat, start a call and say something. Expect: a voice message with its transcript, and a spoken reply.
3. On the gateway's log, expect no speech provider line; on the worker's, one per sentence.
4. Send `tools`, then a tool that takes a minute, and speak meanwhile. Expect the transcript within a second or two, and the sentence read by the running turn.
5. Stop the worker and speak. Expect an error for that sentence and the call still open. Start it again and speak: it works.
6. Save a different voice while the call runs, through another gateway. Expect the next reply in the new voice.
7. **models**: use `whisper` and `kokoro`. Expect `.runtime/stt` and `.runtime/tts` only on the worker, and the gateway's memory flat.

## 2. Device mode, recognition (step 2)

1. Set `local_speech: device`, restart on an empty data folder, and create an agent with `whisper` and `kokoro` on the `dummyplug` provider. Expect it ready at once, with no download.
2. In a browser: the microphone and call button are disabled and say why.
3. Send `tools`. Expect no `stt_transcribe` and no `tts_generate`.
4. Over a raw socket send `{"content":{"audio_chat":[…,null]}}`. Expect `client_error` `speech_on_device` and no turn. Send `live_voice_start` without `device`: expect `on_device_only`.
5. **models**: from the desktop app, press the microphone. Expect the size and a question, then progress, then recording. Cancel once and start again.
6. **models**: send a voice message and hold a call. Open the same conversation in a browser: recordings play, transcripts show.
7. `find <data> -path '*.runtime/stt*' -o -path '*.runtime/tts*'` on every node: nothing.
8. Set `local_speech: phone`. Expect the server to refuse to start and name `server` and `device`.

## 3. Device mode, voice (step 3)

1. **models**: on a call from the app, ask something. Expect a spoken reply, then its player in the thread, and the same player in a browser.
2. Interrupt a reply. Expect it to stop at once, and the player to hold only what was spoken.
3. Delete the voice in Settings › On-device speech and ask again. Expect the answer in text, with the reason.
4. Send a voice message. Expect the reply with its audio attached.

## Measuring

`measure_agents_on_one_model` in `crates/vizier-core/src/local_models.rs` (its comment says how) for the models. For the hop, compare `live voice segment synthesis started` with `segment sent`, on `dummyplug`, with one process and with the cluster.
