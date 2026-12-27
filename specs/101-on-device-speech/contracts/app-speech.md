# Contract: the desktop app's speech commands

`app/src-tauri/src/speech/`, reached only through `webui/app/api/transport/`. The main window and the companion may call them; agents' browser windows can't (existing rule).

| Command | Takes | Returns |
|---|---|---|
| `speech_models` | – | every supported model, each a status |
| `speech_status` | `kind, name, voice?` | its status |
| `speech_download` | `kind, name, voice?` | its status, when ready |
| `speech_cancel` | `kind, name` | – |
| `speech_delete` | `kind, name` | – ; refused with `in_use` while something uses it |
| `speech_keep` | `kind, name, on` | – ; marks a model as used by a call for 45 s, repeated while the call lasts |
| `speech_transcribe` | the recording as the raw body; headers `x-speech-model`, `x-speech-file?`, `x-speech-language?` | text |
| `speech_say` | `name, text, voice, speed` | PCM16 mono 16 kHz bytes |

A status is `{ kind, name, state, bytes, done, in_use, error? }`; `kind` is `stt` or `tts`.

An error is `{ code, … }`: `no_space { needed, free }`, `unsupported_model`, `not_ready`, `in_use`, `cancelled`, `offline`, `failed { message }`.

Event `desktop://speech` carries one model's status on every change.

1. `state` is `missing`, `downloading`, `ready` or `failed`.
2. **Supported models are a list in the app.** A name from a server is looked up in it, never put into an address or a path. Whisper: the published `ggml-*` files. Kokoro: `hexgrad/Kokoro-82M`. Anything else is `unsupported_model`. The older names saved agents use map to the same models, as on the server.
3. A download is checked against its published size and SHA-256 before it becomes `ready`.
4. `speech_transcribe` and `speech_say` never download: with a model that isn't ready they answer `not_ready`.
5. For *This computer*, the page never calls these; the engine does its own speech.
