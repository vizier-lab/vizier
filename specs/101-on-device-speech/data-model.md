# Data Model: On-Device Speech

No table or column is added.

## Setting

`vizier.local_speech` in `vizier.yaml`: `server` (default) or `device`. An unknown value fails the config load, and serde's message names both. Every node of a cluster must have the same value, as for the rest of the file. A worker's own value decides whether it loads a model.

## Where one half of speech runs

`SpeechPlace`: `Off`, `Server` or `Device`, derived and never stored.

| Tool switched on | Provider | `local_speech` | Place |
|---|---|---|---|
| no | any | any | `Off` |
| yes | hosted, or `dummyplug` | any | `Server` |
| yes | `whisper` / `kokoro` | `server` | `Server` |
| yes | `whisper` / `kokoro` | `device` | `Device` |

One function computes it, for hearing and for speaking. Building an agent makes a `VizierStt`/`VizierTts` only for `Server`.

## Call session (in memory)

| Field | Meaning |
|---|---|
| `hears`, `speaks` | the place of each half, for this call |
| `awaiting_text` | closed sentences waiting for the device's text, oldest first: id, recording, when it was said |

A sentence: open → closed (`heard`) → text → sent. It leaves the queue on text or error, in order. An interruption, or an ending by force, drops it; hanging up does not, so what was just said is still sent, as before.

## On-device model (files in the app)

`<app data>/speech/{stt/whisper,tts/kokoro}/…`, in the same layout the engine uses. State is read from disk plus the running download:

```text
missing → downloading → ready
             ↓ ↑
           failed
downloading → missing   (cancelled)
ready → missing         (deleted)
```

A model already in the *This computer* workspace on the same disk is hard-linked instead of downloaded, so it takes no extra space.

## Usage

An existing `usage_event` row: `kind` transcription or speech, provider `whisper`/`kokoro`, `local: true`, `variant: "on_device"`. The variant is what tells it from the server's. The server writes the row when it accepts a transcript or a reply's recording, with the length it measures from the recording.
