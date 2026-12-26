# Contract: the desktop app's speech commands

`app/src-tauri/src/speech/`, reached only through `webui/app/api/transport/`. The main window and the companion may call them; agents' browser windows can't (existing rule).

| Command | Takes | Returns |
|---|---|---|
| `speech_models` | – | every supported model: `{ kind, name, bytes, state }` |
| `speech_status` | `{ kind, name, voice? }` | `{ state, bytes, done }` |
| `speech_download` | `{ kind, name, voice? }` | when ready; refused with `no_space` or `unsupported_model` |
| `speech_cancel` | `{ kind, name }` | – |
| `speech_delete` | `{ kind, name }` | – ; refused with `in_use` while a call uses it |
| `speech_transcribe` | WAV or recorder bytes, `name`, `language?` | text |
| `speech_say` | `text`, `name`, `voice`, `speed` | PCM16 mono 16 kHz bytes |

Event `desktop://speech` carries one model's `speech_status` on every change.

1. `state` is `missing`, `downloading`, `ready` or `failed`.
2. **Supported models are a list in the app.** A name from a server is looked up in it, never put into an address or a path. Whisper: the published `ggml-*` files. Kokoro: `hexgrad/Kokoro-82M`. Anything else is `unsupported_model`. The older names saved agents use map to the same models, as on the server.
3. A download is checked against its published size and SHA-256 before it becomes `ready`.
4. `speech_transcribe` and `speech_say` never download: with a model that isn't ready they answer `not_ready`.
5. For *This computer*, the page never calls these; the engine does its own speech.
