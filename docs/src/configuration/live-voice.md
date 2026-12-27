# Live Voice

Live voice is a spoken conversation with an agent, held open: you talk, the agent answers aloud, you
can talk over it to cut it short, and what you say while it works steers that work. It is a capability of its own, separate from the `stt` and `tts`
tools — those transcribe a file and synthesise a file; live voice runs the whole loop.

There is no switch for it. An agent offers live voice whenever it can hear: its **Speech-to-Text** is
turned on (the agent's Models page). Turn it off and the voice icon goes from the composer.

**Text-to-Speech** is optional. With it, replies are read aloud; without it, you talk and the answers
come as text.

## Using it

The call uses the agent's own Speech-to-Text and Text-to-Speech providers — see
[Voice, Images & Embeddings](./tools-embedding.md) for the provider tables. Credentials are the ones already
saved for those providers; live voice asks for none of its own.

Through `/api/v1/agents` an agent may also carry a `tools.live_voice` block, for the call's timings and,
optionally, a recogniser or voice that differs from the tools'. Its `enabled` flag is no longer read.

```json
{
  "tools": {
    "live_voice": {
      "settings": {
        "end_of_utterance_ms": 1400,
        "stt": { "provider": "whisper", "model": "ggml-large-v3", "language": "en" },
        "tts": { "provider": "openai", "voice": "nova" }
      }
    }
  }
}
```

| Setting | Default | What it does |
|---|---:|---|
| `max_utterance_seconds` | `60` | One utterance is capped here; the server enforces it |
| `end_of_utterance_ms` | `1400` | How long a silence closes what you were saying (100–2000) |

`idle_stop_seconds`, from older versions, is accepted and not read: silence does not end a call.

## On-device speech

`whisper` and `kokoro` are Vizier's own speech models, and normally the server runs them. With
[`local_speech: device`](./main-config.md#local_speech) the desktop app runs them instead, on the
computer of whoever is talking. The server then downloads and loads neither. Hosted providers
(OpenAI, ElevenLabs and so on) are not affected: they work everywhere, as before.

The first time you press the microphone or the voice icon, the app names the model and its size and
asks before it downloads anything. `ggml-small`, the default, is 488 MB; the Kokoro voice is 328 MB.
You can go on typing while it downloads, and cancel at any time. Models are kept once per computer,
for every server you sign in to. **Settings → Desktop → On-device speech** lists them with their
sizes, and deletes them.

If the voice can't be used on your computer, the answer stays in text and the call says why.

What the server can't do in this mode, for an agent on `whisper` or `kokoro`:

| Where | What happens | What to use instead |
|---|---|---|
| A browser | The microphone and the call are off, and say why | The desktop app, or a hosted provider |
| Discord, WhatsApp | The agent is told it can't listen to the voice message, and asks for text | A hosted provider |
| API keys and your own clients | A recording without its text is refused, and so is a call that can't do its own speech | Send the text too, or a hosted provider |
| Tasks and other work with nobody there | The agent has no `stt_transcribe` and no `tts_generate` | A hosted provider |

The app hears with the published Whisper models and speaks with `Kokoro-82M`. A model it doesn't
have is refused, not downloaded from somewhere else. Recordings, transcripts and spoken replies are
kept in the conversation as always, so they play in a browser too. On-device speech appears in Usage
as `on_device`, at no cost.

*This computer*, the agents that live in the app itself, always does its own speech and has no such
setting.

## The call

With the message box empty, the composer's Send button shows a **voice icon**: press it to start a
call (typing anything turns it back into Send). The call is a **row inside the composer**:

| The row shows | What is happening |
|---|---|
| `Connecting` | The microphone is being opened; the browser may ask for permission now |
| A waveform | Listening: open and waiting for you — also while the agent works on what you said; the conversation's activity trail shows that work, as for any message |
| A still row of dots, and a grey dot | Muted: your microphone is off. The call goes on, and replies are still read aloud |
| A green waveform | Speaking: the reply is being read aloud; speak to cut it short |
| `Reconnecting` | The connection dropped; it stays open for 30 s before giving up |
| `Call ended` / `Call failed` | Over without you ending it, with a short reason, **Start again** and a close. A call you end yourself just goes away |

The waveform is a faint line until there is sound. The dot before it is red while your microphone is
open and grey while it is not. After the waveform come the time (`0:42`), two buttons and End.

- **Mute microphone** — nothing you say leaves your device until you unmute. Mute in the middle of a
  sentence and what you had said so far is sent. Every call starts unmuted.
- **Turn off spoken replies** — answers come as text only, and the agent writes them as it would write
  any answer instead of keeping them short to be heard. Turn it off during a reply and the sound stops
  at once; the agent's work goes on, and the whole text is in the conversation. Turn it on again and the
  next reply is spoken. Your browser remembers the choice for every agent. While it is off no speech is
  made, so none is billed. An agent without Text-to-Speech has no such button.

## How speech is heard

The browser listens with a loudness gate over a slowly learned room level, every 20 ms. About a
quarter of a second of voice opens what you are saying, so a click, a cough or a chair does not;
the moments before it are kept and sent with it. A pause of `end_of_utterance_ms` (1.4 s) ends it.
While the agent is speaking you interrupt it by talking over it for about half a second; anything
shorter is ignored and the reply keeps playing. It cannot tell voices apart: a second person in the
room is heard like you.

## Starting, moving and ending

- **Start** — press the voice icon in the composer (the message box must be empty). The pill appears and the call begins.
- **Move** — starting a call in another conversation, or with another agent, does not fail and does not
  open a second one: the call **moves** there, and the conversation it left says why.
- **End** — the stop button in the pill, or closing the tab. Both release the microphone.
- **End by itself** — the agent or conversation being deleted, the agent's Speech-to-Text being turned
  off, the microphone taken away by the browser or the operating system, or the connection staying down
  past 30 s. Every one of those leaves a readable reason in the pill.

Silence never ends a call: start a long task, wait as long as it takes, and speak when you want to. A
task that is running when the connection is lost goes on, and its answer is in the conversation.

There is **at most one live session per person**, across every conversation and every agent.

## Speaking while the agent works

What you say while the agent works **joins the work**, like a message typed meanwhile: the agent reads
it when the step it is on ends, and goes on with it. Nothing is cancelled, and there is one answer at
the end, spoken once. It makes no difference whether the task was started by voice or typed. If you
speak just as the agent finishes, your words start a turn of their own.

**To cut a reply short**, talk over it. The reply keeps playing while you speak and stops once you have
finished; cutting the agent off at your first syllable would make a cough stop an answer.

**To stop the work**, press **Stop** in the message box. The call goes on listening.

A noise, or a sentence that could not be understood, never affects the work.

## What goes with what you say

A sentence you say is a message like any other, so it carries what the same message would if you typed
it: the model and effort chosen for the chat, the files and quotes waiting in the message box, and, in
the desktop app, the agent's use of the browser and of windows you share. All of it is read when you
finish the sentence, so a change made during the call counts from the next one.

- **Files** upload as soon as you attach them during a call. One that is still uploading goes with a
  later sentence, so you never wait for it. Files and quotes leave the message box once your words were
  understood; text you typed there stays.
- **If you have taken over the browser**, what you say hands it back to the agent. A noise does not.
- **A message that would be refused** when typed, such as for a model you may not use, is refused when
  spoken too: you see why, nothing is sent, and the call goes on.

Commands such as `/checkpoint` are typed: said aloud, they are words.

When the agent needs you for something, such as signing in to a site, it is told to say so aloud.

## What audio goes where

| Leg | Where it goes |
|---|---|
| Your microphone | The recogniser configured on the agent (`stt_settings`) |
| The reply's text | The voice configured on the agent (`tts_settings`) |
| The audio itself | The conversation's own WebSocket, as base64 PCM16 — 16 kHz, mono, 100 ms per chunk |

The sound travels on the connection the conversation already has: no second connection, no relay
server to run, no separate media port to open. Nothing is sent anywhere the agent's providers were not
already sending. Echo cancellation, noise suppression and automatic gain control are asked of the
browser's microphone, so a reply heard through speakers does not come back as a new utterance.

## From another client

Live voice is not tied to this WebUI. A system of your own can hold a session against the same server,
with a key that can do **only** this:

```http
POST /api/v1/auth/api-keys
Authorization: Bearer <jwt>
Content-Type: application/json

{ "name": "call-centre", "capabilities": ["live_voice"] }
```

A key made with `capabilities: ["live_voice"]` acts as its owner, but it reaches **one place**: the
conversation socket, `/api/v1/agents/{agent}/channel/{channel}/topic/{topic}/chat`, and there it may
send live voice frames only. Every other route answers `403`, and a typed message on the socket is
refused with `live_voice_only`, so it cannot read settings, memory or files, or type to the agent. It
reaches the agents its owner can reach, in conversations of its own: it cannot open its owner's other
chats, and the owner sees its calls as theirs. A key made **without** `capabilities` is what the API keys page
has always made: it reaches everything its owner can. An empty or unknown capability is refused when
the key is made. Hand the scoped one to an outside system; never the other.

The protocol a client implements — the frames, the lifecycle, the audio description and the reason
words — is [`specs/055-live-voice/contracts/live-voice-frames.md`](https://github.com/vizier-lab/vizier/blob/master/specs/055-live-voice/contracts/live-voice-frames.md),
with the newer frames in [`specs/097-live-voice-controls/contracts/live-voice-frames.md`](https://github.com/vizier-lab/vizier/blob/master/specs/097-live-voice-controls/contracts/live-voice-frames.md)
and what a sentence may carry in [`specs/099-desktop-agent-access/contracts/live-voice-sentence.md`](https://github.com/vizier-lab/vizier/blob/master/specs/099-desktop-agent-access/contracts/live-voice-sentence.md). The audio is base64 PCM16, 16 kHz,
mono, in 100 ms chunks; a client that declares anything else is refused rather than converted.

## What is stored

- **Your words** become a voice message in the conversation, as one recorded with the mic would:
  the recording appears as soon as you stop speaking, with *Transcribing* where *Show transcript*
  will be, and the transcript fills in when recognition finishes. An utterance that was too short or
  could not be understood is never sent, and its bubble goes.
- **The reply** is stored as an ordinary agent message, and reads like a spoken reply: while it is
  being said it is already a player waiting for its recording, with the text behind *Show transcript*;
  once spoken the player plays what you heard (up to where you cut in, if you interrupted).
- Nothing is said that the thread does not show: there are no filler words while the agent thinks.
- **Audio is stored.** Each utterance and each reply heard in full is saved with the conversation, like
  any voice message, and goes when the conversation is deleted.
- Ending a session for any reason never deletes, rewrites or reorders the conversation's text. A reply
  still being written when you end finishes as **text** and is not spoken.

## Limits

| Limit | Value |
|---|---|
| One utterance | `max_utterance_seconds`, default 60 s |
| Silence that closes an utterance | `end_of_utterance_ms`, default 1.4 s |
| A dropped connection may stay open | 30 s |
| Sessions at once | One per person, across every conversation and agent |
| Total session length | No cap, silent or not |

## When it will not start

| Reason in the pill | What to fix |
|---|---|
| `no recogniser set up` | Turn on Speech-to-Text |
| `microphone is blocked` | The browser refused the microphone; allow it and press *Start again* |
| `no microphone found` | No input device, or the browser has none to offer |
| `microphone was taken away` | Permission withdrawn mid-call; grant it and press *Start again* |
| `needs 16 kHz mono audio` | A client sent audio in a format this build does not carry |

## In the composer

While the message box is empty, Send shows the voice icon: press it to start a call. Typing anything
turns it back into Send. A call is a row inside the composer (state, time, level, mute, spoken replies, stop);
what the agent is doing meanwhile shows in the conversation's activity trail like any turn. The
dictation mic and the spoken-reply toggle stay as they were.
