# Quickstart: Live Voice Controls

## Automated

```sh
cargo test -p vizier-core live_voice
cargo test -p vizier-core steer
cargo test -p vizier-core --test dummyplug_e2e live_voice
cargo test -p vizier-http --test live_voice_barge_in --test live_voice_session --test live_voice_frames
cargo test -p vizier-grpc --test proto_in_sync
just web-check
```

## By hand, offline

`just run`, then create an agent on the `dummyplug` provider with Speech-to-Text on dummyplug and Text-to-Speech on dummyplug. Dummyplug always hears "dummyplug transcript" and its voice is silence, so watch the row and the thread. Use a build with the shell tool allowed for the agent.

### 1. Steer a task by voice

1. Send `tools`, then the shell tool's name, then a JSON request that runs `sleep 20`.
2. While it runs, press the voice icon and say anything.
   - The task goes on: its step stays running, and there is no "stopped" line.
3. When the step ends:
   - your voice message is inside the same turn, between the step and the answer;
   - there is one reply, and the row says "Speaking" for it.
4. Repeat, and press Stop instead of speaking: the task is cancelled and the row still says "Listening".

### 2. Too late to steer

Repeat step 1 and speak just as the step ends. Whichever way it falls, "dummyplug transcript" is in the conversation once and has been answered.

### 3. Noise

Repeat step 1 and clap once: the task goes on and no message appears.

### 4. Mute

1. Mute and talk for a minute: "Muted", a grey dot, a flat waveform. In the browser's network panel no `live_voice_audio` frame is sent.
2. Unmute and stay quiet for ten seconds: no message appears.
3. Speak: one message appears.
4. Start speaking and mute in the middle: the message appears at once.
5. End the call muted and start again: it is unmuted.

### 5. Spoken replies

1. Turn them off and speak. The answer is text at once, with no player waiting, and the row stays on "Listening".
2. Open Usage: no new speech row.
3. Reload and start a call: still off.
4. Turn them on and speak: the row says "Speaking" and the reply has a player.
5. Drop the network for ten seconds with replies off: they are still off after "Reconnecting".

### 6. No voice

1. With a call running, turn Text-to-Speech off in another tab and save: the call goes on and the speaker button goes.
2. End it and reload: the voice icon is still in the composer. Speak: the answer is text.
3. Turn Text-to-Speech on: the speaker button is back.
4. Turn Speech-to-Text off: the call ends with "agent was changed" and the voice icon goes.

### 7. Length

1. Leave a call silent for more than three minutes, then speak: it answers.
2. Give an agent `"live_voice": { "settings": { "idle_stop_seconds": 5 } }` through the API: a silent call goes on past five seconds.
3. Kill the browser process during a call. Within about 30 seconds the server logs that the call ended, and a new one can be started from another browser.

### 8. Look

Compare the row with `mockup.html`: both themes, the companion island, and 375 px wide with both buttons shown. Tab to each button and toggle it with Space.

## With a real provider

Dummyplug can't show these: with a real model, recogniser and voice,

1. ask for a task of several steps and correct it by voice: the result follows the correction;
2. turn spoken replies off in the middle of a long answer: silence at once, and the whole text in the thread;
3. ask the same question with replies on and off: the written answer is not held to a sentence or two.
