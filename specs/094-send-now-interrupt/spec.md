# Feature Specification: Send Now Interrupts the Running Step

**Feature Branch**: `094-send-now-interrupt`

**Created**: 2026-12-25

**Status**: Draft

**Input**: User description: every waiting message offers the same "Send now" button, which replaces the "Waiting for the agent" note; pressing it makes the agent read the message at once, cutting off the step it is on.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Cut off a long step to be read now (Priority: P1)

A person sends a message while the agent is busy on a long step (for example a slow script). The waiting message shows "Send now". Pressing it stops that step only, and the agent reads the message and carries on in the same turn.

**Why this priority**: Today the person either waits for the step to end or stops the whole turn and loses its progress.

**Independent Test**: Start a turn with a step that takes a minute, send a message, press "Send now", and check the message is read well before the step would have ended.

**Acceptance Scenarios**:

1. **Given** the agent is running a long step and a plain message is waiting, **When** the person presses "Send now", **Then** the step is cut off and the agent reads the message in the same turn.
2. **Given** a step was cut off, **When** the agent continues, **Then** it knows the step did not finish because the person sent a message, and may run it again.
3. **Given** a step was cut off, **When** the conversation is reloaded, **Then** the record shows the step as interrupted, followed by the person's message.

---

### User Story 2 - One button for every waiting message (Priority: P2)

A message sent to run after the turn shows the same "Send now" button, and one press has the same result as in Story 1.

**Why this priority**: Two buttons, or one button that needs two presses, would confuse.

**Independent Test**: Queue a message behind a long step, press "Send now" once, and check it is read at once and no second button appears.

**Acceptance Scenarios**:

1. **Given** a message queued behind the turn, **When** the person presses "Send now" once, **Then** it joins the running turn and is read at once.
2. **Given** any waiting message, **When** it is shown, **Then** no "Waiting for the agent" note appears.

### Edge Cases

- The step ends just as the button is pressed: the message is read normally and nothing is cut off.
- The agent is thinking or composing when the button is pressed: that attempt is discarded (none of it was shown) and the agent starts it again with the message.
- Several messages are waiting: the pressed one and every plain message are read together, in the order sent. Messages still queued behind the turn stay queued.
- The cut-off step had just asked the person a question: the question is withdrawn.
- A step running outside this machine's reach (a container, a connected server) may finish on its own; the agent stops waiting for it.
- A step that already changed something (a half-written file, a sent message) is not undone.
- The connection is down or the request is refused: the message stays waiting, an error says it could not be sent now, and the button can be pressed again.
- The turn ends before the request arrives: the message runs as its own turn.
- The person presses twice: the second press does nothing.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every waiting typed message that can join a turn MUST offer "Send now", whether it was sent plain or queued.
- **FR-002**: The "Waiting for the agent" note MUST be removed. A waiting message that cannot join a turn (spoken, skill invocation, command) shows only its waiting outline.
- **FR-003**: Pressing "Send now" MUST stop the running step of that conversation's turn and have the agent read the message next, without ending the turn.
- **FR-004**: After the press and until the message is read, the button MUST give way to "Sending…".
- **FR-005**: An interrupted step MUST be recorded as interrupted, and the agent MUST be told why.
- **FR-006**: Work the agent started in the background (detached scripts, workers) MUST keep running.
- **FR-007**: Each message MUST still be delivered exactly once.
- **FR-008**: Stop and abort MUST behave as today.
- **FR-009**: A message sent without pressing the button MUST behave as today: it is read when the current step ends.
- **FR-010**: The button MUST behave the same in the main chat and in companion mode.
- **FR-011**: A failed request MUST leave the message waiting and say so, with the button available again.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After "Send now", the agent starts reading the message within 3 seconds, however long the interrupted step would have run.
- **SC-002**: In 100% of presses, the turn continues and the earlier work of that turn is kept.
- **SC-003**: No message is lost or delivered twice.
- **SC-004**: One press is always enough.

## Assumptions

- Moving a running step to the background by hand is out of scope: it gets its own spec.
- Discord and Telegram have no waiting-message button and are out of scope.
- Whoever may send in the conversation may press "Send now" on their own waiting message.
- Cutting off a step is accepted to leave partial effects; no undo and no confirmation dialog.
- Builds on message steering (spec 062) and the existing "Send now" for queued messages.
- The mockup was reviewed in conversation on 2026-12-25.
