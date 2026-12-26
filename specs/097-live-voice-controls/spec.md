# Feature Specification: Live Voice Controls

**Feature Branch**: `097-live-voice-controls`

**Created**: 2026-12-26

**Status**: Draft

**Input**: User description: refine live voice. Let people mute their microphone and turn spoken replies on or off during a call. Let agents that have no voice take calls. Remove the silence timeout, because a person may wait for a long task and steer it in the middle, and make speaking during a task steer it instead of cancelling it.

**Mockup**: [mockup.html](mockup.html)

**Changes**: [055-live-voice](../055-live-voice/spec.md), where a call needed both speech recognition and a voice, ended after a time of silence, and was interrupted by every finished sentence.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Steer a running task by voice (Priority: P1)

A person on a call asks for something that takes several minutes. While the agent works, they think of a correction and say it. The agent takes it into the work it is doing and gives one answer at the end.

**Why this priority**: Today, saying anything during a task cancels it. The person loses the work, and nothing warns them.

**Independent Test**: Start a task with several steps, say a correction between two of them, and check the task finishes with the correction taken into account and one reply.

**Acceptance Scenarios**:

1. **Given** the agent is working and has not begun its spoken reply, **When** the person finishes a sentence, **Then** the task goes on and the agent receives the sentence at its next step.
2. **Given** a sentence that steered a task, **When** the task ends, **Then** there is one reply, delivered as the call's replies are (spoken, or text only).
3. **Given** a sentence that arrives too late for the running task to take in, **When** the task ends, **Then** the sentence is answered as a turn of its own, and that reply is delivered the same way.
4. **Given** the agent is working, **When** a sentence can't be understood or a noise is too short to be one, **Then** the task goes on as if nothing was said.
5. **Given** the agent is speaking its reply, **When** the person finishes a sentence, **Then** the reply stops and the sentence starts a new turn, as today.
6. **Given** the agent is working, **When** the person presses Stop, **Then** the task is cancelled and the call goes on.

---

### User Story 2 - Mute the microphone (Priority: P1)

Someone walks into the room during a call. The person presses the mic button, talks to them, and presses it again to continue. The agent heard nothing in between.

**Why this priority**: Without it the only way to stop being heard is to end the call.

**Independent Test**: Mute, speak, unmute, and check that nothing said while muted was sent, drawn or answered, and that the next sentence works.

**Acceptance Scenarios**:

1. **Given** a running call, **When** the person mutes, **Then** the row says "Muted" with a grey dot and a flat waveform, and no sound leaves their device.
2. **Given** the person is in the middle of a sentence, **When** they mute, **Then** what they said up to then is sent as a finished sentence.
3. **Given** a muted call, **When** the agent speaks, **Then** it finishes whatever the sound in the room, and the row says "Speaking" while the mic button still shows the person is muted.
4. **Given** a call muted for several minutes, **When** the person unmutes, **Then** ordinary room noise does not start a sentence and their next sentence is heard whole.
5. **Given** a call that ended while muted, **When** a new call starts, **Then** it starts unmuted.

---

### User Story 3 - Turn spoken replies off and on (Priority: P1)

A person wants to talk to the agent but read its answers, because they are in a shared room or the answer is long. They press the speaker button. Answers now arrive as text in the conversation, and the call goes on.

**Why this priority**: Today the only way to quiet the agent is to talk over it.

**Independent Test**: Turn spoken replies off, ask something, and check the answer appears in the conversation, nothing is heard, and no speech is produced or charged for.

**Acceptance Scenarios**:

1. **Given** spoken replies are off, **When** the agent answers, **Then** the reply appears as text, no sound plays, no speech is generated, and the row goes on listening.
2. **Given** spoken replies are off, **When** the agent writes its answer, **Then** it is not told that the answer will be read aloud, so it answers as it would in writing.
3. **Given** the agent is speaking, **When** the person turns spoken replies off, **Then** the sound stops at once, the task is not cancelled, and the whole reply is in the conversation.
4. **Given** spoken replies are off, **When** the person turns them on, **Then** the next reply is spoken and the one already given is not.
5. **Given** the person turned spoken replies off, **When** they start another call on the same device, **Then** they are still off.
6. **Given** the connection drops and returns during a call, **When** the call goes on, **Then** the choice still holds.

---

### User Story 4 - Stay on a call as long as you like (Priority: P2)

A person asks for something, reads the answer for ten minutes, and speaks again. The call is still there.

**Why this priority**: A call that ends by itself while the person is reading, waiting or muted has to be noticed and started again.

**Independent Test**: Leave a call silent, muted and unmuted, for longer than the old limit and check it still hears the next sentence.

**Acceptance Scenarios**:

1. **Given** a running call, **When** nobody says anything for any length of time, **Then** the call goes on.
2. **Given** an agent saved with a silence limit by an earlier version, **When** a call is silent past it, **Then** the call goes on, and the agent's saved settings still load.
3. **Given** a call whose tab, window or device is gone, **When** it has not come back within the time a dropped call has to reconnect, **Then** the call ends by itself and the person can start another.

---

### User Story 5 - Call an agent that has no voice (Priority: P2)

A person has set up speech recognition for an agent but no voice. The talk button is there. They speak and the answers come as text.

**Why this priority**: It opens calls to more agents, and text-only calls make it possible. It depends on User Story 3.

**Independent Test**: With recognition on and no voice, start a call, say something, and check the text answer arrives with no error about a voice.

**Acceptance Scenarios**:

1. **Given** an agent with recognition and no voice, **When** the person opens a conversation with it, **Then** a call is offered, and it has a mic button and no speaker button.
2. **Given** an agent without recognition, **When** the person opens a conversation with it, **Then** no call is offered, with or without a voice.
3. **Given** a running call, **When** the agent's voice is removed, **Then** the call goes on in text and the speaker button goes away.
4. **Given** a running call in text, **When** the agent is given a voice, **Then** the speaker button appears and the person's own choice applies.
5. **Given** a running call, **When** the agent's recognition is removed, **Then** the call ends and says why, as today.

### Edge Cases

- Several sentences during one task: each reaches the task in the order it was said.
- A sentence said before the task ended but recognised after it: it is a turn of its own, never lost.
- Muting so soon after a sound begins that there is no sentence in it: nothing is sent.
- Muting while the connection is being restored, or before the microphone has opened: it applies as soon as the call listens.
- Turning spoken replies off and on again within one reply: that reply stays silent.
- The person types during a call: typed messages steer and are answered as text, as today.
- The voice fails during a reply: the text stands and the call listens again, as today.
- A client written before this feature: its calls are spoken, as today, where the agent has a voice.
- The microphone is taken away while muted: the call ends and says why, as today.

## Requirements *(mandatory)*

### Functional Requirements

**Steering**

- **FR-001**: A sentence finished while the agent works, before it speaks its reply, MUST be given to the running task and MUST NOT cancel it.
- **FR-002**: A task steered by voice MUST give one final reply, delivered as the call's replies are.
- **FR-003**: A sentence the running task did not take in MUST become a turn of its own, with its reply delivered the same way. No recognised sentence may be lost.
- **FR-004**: A sound that is too short or not understood MUST NOT affect a running task.
- **FR-005**: A sentence finished while a reply is being spoken MUST stop that reply and start a new turn.
- **FR-006**: The conversation's Stop control MUST cancel the running task during a call and leave the call open.
- **FR-007**: A sentence that steers MUST be kept in the conversation as a voice message with its transcript, like any other sentence of a call.

**Microphone**

- **FR-008**: People MUST be able to mute and unmute their microphone at any moment of a running call.
- **FR-009**: While muted, no sound from the microphone may leave the person's device, start a sentence or interrupt a reply.
- **FR-010**: Muting in the middle of a sentence MUST send what was said up to then.
- **FR-011**: Unmuting MUST take effect at once, without asking for the microphone again, and time spent muted MUST NOT change how easily speech is detected.
- **FR-012**: Every call MUST start unmuted.

**Spoken replies**

- **FR-013**: People MUST be able to turn spoken replies off and on at any moment of a running call with an agent that has a voice.
- **FR-014**: While spoken replies are off, the system MUST NOT generate speech for replies, and the agent MUST NOT be told that its answer will be read aloud.
- **FR-015**: Turning spoken replies off during a reply MUST silence it at once without cancelling the task or shortening the text.
- **FR-016**: Turning spoken replies on MUST apply from the next reply.
- **FR-017**: The choice MUST be remembered on the device and MUST survive a reconnection.

**Length of a call**

- **FR-018**: Silence MUST NOT end a call, muted or not.
- **FR-019**: Settings saved with a silence limit MUST still load, and the limit MUST have no effect.
- **FR-020**: A call whose client is gone for longer than a dropped call has to reconnect MUST be ended and released.
- **FR-021**: Every other ending of a call (by the person, a deleted conversation or agent, a revoked key, a lost microphone, a call started elsewhere) MUST work as today.

**Agents without a voice**

- **FR-022**: A call MUST be offered when the agent has speech recognition, whether or not it has a voice.
- **FR-023**: A call with an agent that has no voice MUST answer in text and MUST NOT show the spoken replies control.
- **FR-024**: Adding or removing an agent's voice during a call MUST keep the call open and change how it answers.

**Appearance**

- **FR-025**: Both controls MUST be in the call's row, in the conversation and in the companion island, as the mockup shows, in both themes.
- **FR-026**: An off control MUST be told apart by its shape as well as its color, and both MUST work by keyboard and state to assistive technology what they do and whether they are on.
- **FR-027**: On a phone both controls MUST be at least 44 by 44 pixels, and the row MUST stay on one line at 375 pixels wide.
- **FR-028**: The user documentation of live voice MUST describe the controls, steering, calls without a voice, and that silence no longer ends a call.

### Key Entities

- **Call**: a live voice conversation between one person and one agent. It has a state, whether the person is muted, and whether replies are spoken.
- **Spoken replies choice**: the person's preference on a device. It applies to calls with any agent that has a voice.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a test of 20 sentences spoken during running tasks, none cancels its task and every one is answered or taken into account.
- **SC-002**: While muted, no sound is sent, over a test of at least 5 minutes with speech in the room.
- **SC-003**: Sound stops within 200 milliseconds of turning spoken replies off.
- **SC-004**: A call with spoken replies off adds no speech generation to the usage record.
- **SC-005**: A call left silent for 30 minutes answers the next sentence without being started again.
- **SC-006**: A call whose tab or app is closed or crashes is released within 60 seconds. When the device loses power or its network without a word, it is released once the lost connection is noticed, plus 30 seconds.
- **SC-007**: A person can start a call and get a text answer from an agent with recognition and no voice, with no change to its settings.

## Assumptions

- Saying "stop" steers like any other sentence and the agent reads it at its next step. Cancelling at once is what the Stop control is for.
- The system's own microphone indicator may stay lit while muted, because the microphone is kept open to make unmuting immediate.
- A forgotten call that is not muted goes on listening and may send speech from the room. This is accepted; the call stays visible in its row.
- The time a dropped call has to reconnect stays at 30 seconds.
- Whether the person is muted is not told to the agent.
- Keyboard shortcuts for the two controls, push to talk, and spoken replies to typed messages are out of scope.
- The silence limit is kept in saved settings only for compatibility, and its removal is tracked in #82.
