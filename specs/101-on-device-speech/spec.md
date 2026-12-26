# Feature Specification: On-Device Speech

**Feature Branch**: `101-on-device-speech`

**Created**: 2026-12-27

**Status**: Draft

**Input**: User description: have a setting that decides where local speech models run. When it is set to the device, local speech recognition and local voices are downloaded and run in the person's desktop app, not on the server, because running them on the server may not suit a cluster's performance and traffic. When speech does run on the server, calls use the worker that runs the agent, not the gateway that holds the connection. Where there is no desktop app, local speech is unavailable; the server never steps in.

**Changes**: [055-live-voice](../055-live-voice/spec.md) and [097-live-voice-controls](../097-live-voice-controls/spec.md), where the server always recognises and speaks, and a call does so in the process that holds its connection.

**Terms**: a *local speech model* is one Vizier runs itself (today Whisper for recognition and Kokoro for voices). A *hosted* one is reached with a provider's key. *Server mode* and *device mode* are the two values of the setting. The *server* is every process of a deployment, whatever its role. A *gateway* holds people's connections; a *worker* runs agents.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Calls use the agent's worker for speech (Priority: P1)

An operator runs gateways and workers on separate nodes, with gateways sized small because they only hold connections. A person calls an agent. The worker that runs the agent recognises and speaks, with the models it already has. The gateway only carries the call.

**Why this priority**: Today a gateway loads its own copy of the speech models for calls, though it is sized for a fraction of their memory. This helps every split cluster, whatever the setting, and leaves one place where speech runs before that place becomes a choice. It is the first delivery step.

**Independent Test**: In server mode, on a cluster with a separate gateway and worker, hold a call with an agent that uses the local models. Check that the gateway never has a speech model on disk or in memory, and that the call behaves as before.

**Acceptance Scenarios**:

1. **Given** separate gateways and workers, **When** a person holds a call, **Then** the agent's worker does all recognition and speech, local or hosted, and the gateway does none.
2. **Given** a worker that already has the agent's models loaded, **When** a call starts, **Then** no second copy is loaded anywhere.
3. **Given** the agent is working on a long task, **When** the person says something, **Then** it is recognised at once and steers the task; it does not wait for the task to end.
4. **Given** the agent's worker goes away during a call, **When** the person speaks, **Then** they are told that sentence failed, the call stays open, and it works again once the agent runs on another worker.
5. **Given** a single-process install, **When** a person holds a call, **Then** it works as it did before.

---

### User Story 2 - Keep speech models off the servers (Priority: P1)

An operator runs a cluster for many people. Agents use the free local speech models, and every node that touches speech downloads and loads them. The operator sets local speech to run on the device. The servers no longer download or load a speech model, and the agents keep working.

**Why this priority**: This is the main reason for the feature. It has value even for deployments where few people speak to agents.

**Independent Test**: In device mode, start agents that use the local models on a fresh deployment, chat, and try every way to use speech. Check that no server process has a speech model on disk or in memory.

**Acceptance Scenarios**:

1. **Given** device mode and a fresh deployment, **When** an agent set to local speech models starts, **Then** it starts normally, without waiting for a model, and answers typed messages.
2. **Given** device mode, **When** a live call runs, **Then** neither the process holding the connection nor the one running the agent downloads or loads a speech model.
3. **Given** a deployment that has not set this, **When** it is upgraded, **Then** speech works as it did before.
4. **Given** device mode and an agent with hosted speech, **When** a person speaks to it from any client, **Then** it works as in server mode.
5. **Given** an unknown value for the setting, **When** the server starts, **Then** it refuses to start and names the accepted values.

---

### User Story 3 - Speak to an agent from the desktop app (Priority: P1)

A person signed in to that cluster from the desktop app records a voice message or starts a call. Their computer turns the speech into text, and the agent answers as it always did.

**Why this priority**: Without it, device mode only takes speech away. This is the second delivery step.

**Independent Test**: In device mode, with the recognition model on the computer, send a voice message and hold a call. Check that the recordings and transcripts appear in the conversation, and the agent answers them.

**Acceptance Scenarios**:

1. **Given** the model is ready, **When** the person sends a voice message, **Then** the conversation shows the recording with its transcript, and the agent answers it.
2. **Given** the model is ready, **When** the person finishes a sentence in a call, **Then** it is drawn, transcribed, answered or used to steer a running task as in server mode.
3. **Given** a recording made this way, **When** the person opens the conversation on another device, **Then** the recording plays and its transcript is shown.
4. **Given** a sentence with nothing intelligible in it, **When** it is recognised, **Then** nothing is sent to the agent, as in server mode.
5. **Given** recognition fails on the computer, **When** the person sent a voice message, **Then** they are told, the recording is not lost, and they can try again.

---

### User Story 4 - Get the model onto the computer (Priority: P1)

A person uses speech for the first time with an agent whose model isn't on their computer. The app says what it needs to download and how large it is. They agree, see the progress, and speak when it is done.

**Why this priority**: The models are hundreds of megabytes. An unexplained wait looks like a broken call.

**Independent Test**: On a computer without the model, press the microphone, follow the download, cancel it, start it again, and speak.

**Acceptance Scenarios**:

1. **Given** the model is missing, **When** the person starts a call or a recording, **Then** the app names the download and its size and asks before starting it.
2. **Given** a download is running, **When** the person looks at the chat, **Then** they see its progress, can cancel it, and can keep typing to the agent.
3. **Given** a download fails or is cancelled, **When** the person tries again, **Then** it can be restarted, and an incomplete model is never used.
4. **Given** two agents use the same model, **When** the person speaks to the second, **Then** nothing is downloaded again.
5. **Given** models on the computer, **When** the person opens the app's settings, **Then** under "On-device speech" they see each model and its size, and can delete it.

---

### User Story 5 - Know why speech is unavailable (Priority: P2)

A person opens the same agent in a browser, or sends it a voice message from Telegram. Speech can't work there. They are told so, and what would work.

**Why this priority**: This is the accepted cost of device mode. It must not look like a fault.

**Independent Test**: In device mode, try speech with a local-model agent from a browser, a chat platform, a scoped API key and a scheduled task, and read what each one says.

**Acceptance Scenarios**:

1. **Given** a browser, **When** the person looks for the microphone or the call button, **Then** speech is shown as unavailable, with the advice to use the desktop app or a hosted speech provider.
2. **Given** a chat platform, **When** a person sends a voice message the agent receives, **Then** the agent knows it can't listen to it here and asks them to type. It never receives an invented or empty transcript.
3. **Given** a scoped API key, **When** it starts a call, **Then** the call is refused with a reason a program can recognise.
4. **Given** any turn, **When** the agent's tools are offered, **Then** tools that need a local speech model on the server are not among them.
5. **Given** an administrator or owner is choosing an agent's speech model in device mode, **When** they look at the local models, **Then** the settings say these run in the desktop app only.

---

### User Story 6 - Hear the agent from the computer's own voice (Priority: P2)

On a call, the agent's answer arrives and the person's computer speaks it, in the voice chosen for the agent. Later the person plays the same answer again on another device.

**Why this priority**: This is the third delivery step. Until it lands, calls still work with answers in text.

**Independent Test**: In device mode with both models ready, hold a call, interrupt one reply, hear another in full, then replay both from a browser.

**Acceptance Scenarios**:

1. **Given** the voice is ready, **When** the agent replies in a call, **Then** the computer speaks it in the agent's voice and speed, starting before the whole reply has been turned into sound.
2. **Given** a reply is being spoken, **When** the person finishes a sentence, turns replies off or ends the call, **Then** it stops as in server mode.
3. **Given** a reply that was heard in full or in part, **When** the conversation is opened on any device, **Then** what was spoken can be replayed there.
4. **Given** the person asked for a spoken reply to a typed or recorded message, **When** the answer arrives, **Then** the app makes the audio and it is attached to the answer.
5. **Given** the voice is not ready or fails, **When** the agent replies, **Then** the reply is shown as text, the person is told why there is no sound, and the call goes on.

### Edge Cases

- The app is closed or loses its connection while speaking a reply: the text is already in the conversation, and whatever audio was not uploaded is not kept.
- An older app that can't run speech for a server connects in device mode: it is treated like a browser.
- The agent's speech model or voice is changed during a call: the call moves to the new one if it is ready, otherwise it says what is missing. It never uses another model unasked.
- The person has two conversations open, or two computers: only the device that made the call or the request speaks.
- The computer has too little free disk space: the app says so before downloading.
- The computer is too slow to keep up: sentences are handled in order and none is lost. If it can't speak in real time, replies are shown as text and the person is told why.
- An agent moves to another worker during a call: the next sentence goes to the new worker, which may first have to load the models.
- During an upgrade, gateways and workers run different versions: a call that can't do speech says so instead of hanging.
- An agent mixes the two (hosted recognition with a local voice, or the reverse): each half follows its own rule.
- The deployment is switched from server to device mode with models already on its disks: they are no longer loaded. They are not deleted automatically.

## Requirements *(mandatory)*

### Functional Requirements

**Where the server does speech**

- **FR-027**: Recognition and speech for a call MUST be done by the worker that runs the agent, for local and hosted providers alike, with the models that agent already uses. A process that only holds connections MUST NOT download or load a speech model, or need a speech provider's key.
- **FR-028**: Speech for a call MUST NOT wait for the agent's running turn.
- **FR-029**: When the worker can't be reached, or is too old to do speech for calls, the person MUST be told, and the call MUST stay open and recover when a capable worker runs the agent.
- **FR-030**: A sentence or reply of any length a call allows today MUST still work, whatever the size limits between nodes.
- **FR-031**: Call audio MUST reach only the process holding that call's connection, never everyone following the conversation.

**The setting**

- **FR-001**: A deployment MUST have one setting for where local speech models run, with the values server and device. Server is the default and keeps today's behaviour.
- **FR-002**: The setting MUST belong to the operator and apply to every agent and every process of the deployment. It is not a choice per agent or per person.
- **FR-003**: An unknown value MUST stop the server from starting, with a message naming the accepted values.
- **FR-004**: Clients MUST be able to tell, for each agent, whether recognition and voice each run on the server, run on the device, or are off.

**The server in device mode**

- **FR-005**: No server process may download or load a local speech model, for any request.
- **FR-006**: The server MUST NOT fall back to running a local speech model, and MUST NOT switch to a hosted provider by itself.
- **FR-007**: An agent set to local speech models MUST start and work without them.
- **FR-008**: Hosted speech MUST work as in server mode, from every client, with its keys never leaving the server.

**Speech in the app**

- **FR-009**: The app MUST recognise voice messages and call sentences on the computer, with the agent's own model and language.
- **FR-010**: The recording and its transcript MUST both be kept in the conversation, as in server mode.
- **FR-011**: The app MUST speak replies on the computer, with the agent's own model, voice and speed.
- **FR-012**: Audio spoken by the app MUST be kept with the reply, so it can be replayed on any device.
- **FR-013**: Steering, interrupting, muting and turning replies off MUST behave as in [097](../097-live-voice-controls/spec.md).
- **FR-014**: A transcript or audio sent by a client MUST be accepted only from a person who may chat with that agent, for their own message or for a reply their own device was asked to speak, and MUST fall under the same size limits as other uploads.

**Models on the computer**

- **FR-015**: The app MUST ask before a model's first download, giving its size, and MUST show progress and allow cancelling.
- **FR-016**: An incomplete or damaged model MUST never be used.
- **FR-017**: A model MUST be stored once per computer and shared by all agents and server accounts that use it.
- **FR-018**: People MUST be able to see and delete downloaded models under "On-device speech" in the app's settings.
- **FR-019**: A server MUST NOT be able to make the app download from an address of the server's choosing; the app knows the sources of the models it supports.

**Where speech is unavailable**

- **FR-020**: Every client that can't run local speech MUST show it as unavailable, with the advice to use the desktop app or a hosted provider.
- **FR-021**: A voice message that reaches the agent from a chat platform MUST come with a note that it can't be listened to here and that the person should be asked to type. It MUST NOT carry an invented or empty transcript.
- **FR-022**: Speech tools that would need a local model on the server MUST NOT be offered to the agent.
- **FR-023**: The agent settings MUST say, beside local speech models, that they run in the desktop app only.

**Accounting and delivery**

- **FR-024**: Speech done on a device MUST appear in usage as local and free, told apart from speech done on the server.
- **FR-025**: The feature MUST be deliverable in three steps: calls on the worker (story 1), then device mode with recognition (stories 2 to 5), then voice (story 6). FR-005 holds from the second step; until the third, agents with a local voice answer in text in device mode.
- **FR-026**: User documentation MUST describe the setting, what stops working in device mode, and that in server mode workers carry the speech of live calls, so they are sized for it and gateways are not.

### Key Entities

- **Local speech placement**: the deployment's choice of server or device.
- **Speech availability**: for one agent and one client, whether recognition and voice each work, and the reason when they don't.
- **On-device model**: a speech model on a person's computer: its name, size, and state (missing, downloading, ready, failed).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In device mode, after every speech path has been tried, no server process has a local speech model on disk or in memory.
- **SC-002**: In device mode, 50 people speaking at once add no speech processing to the servers.
- **SC-003**: With the model ready, on a computer from the last four years, 90% of sentences up to 10 seconds long are transcribed within 2 seconds of the person finishing.
- **SC-004**: On the same computer, the first sound of a spoken reply is heard within 2 seconds of the reply's text arriving, in 90% of replies.
- **SC-005**: A person whose computer has no model gets from pressing the microphone to speaking with one confirmation and no visit to settings.
- **SC-006**: In every place where speech is unavailable, the person is told what would work, in the place where they tried.
- **SC-007**: Deployments that don't change the setting hear and are heard as before, with no feature lost.
- **SC-008**: In server mode, a gateway's memory does not grow by a speech model's size during calls, and each model is loaded at most once on the worker running the agent.
- **SC-009**: Doing speech on the worker adds no more than 150 milliseconds per sentence, in 95% of sentences, on nodes in the same data centre.

## Assumptions

- Losing local speech in browsers, on chat platforms, with API keys and in unattended work is accepted for device mode. Operators who need it there choose a hosted provider.
- The desktop app on macOS, Linux and Windows can run both local models; no other client does.
- The desktop app's own engine (*This computer*) already runs speech on the person's computer and is not affected by the setting.
- Changing the setting takes effect when the server restarts.
- The app gets the models from the same public sources the server uses today, so the computer needs internet access for the first download.
- The timings in SC-003, SC-004 and SC-009 are targets and are to be confirmed by measurement during planning.
- Workers do more in server mode than before, because calls now use their processors. Operators who find that too much choose device mode or a hosted provider.
- New interface states (download, unavailable, settings) are shown as a mockup before they are built.

## Out of Scope

- A fleet role dedicated to speech.
- Running speech models in a browser.
- Where local embedding models run.
- Deleting models already on a server's disk.
- Receiving Telegram voice notes, which Vizier does not fetch today in any mode.
