# Feature Specification: Send Now Moves the Running Step to the Background

**Feature Branch**: `100-send-now-background`

**Created**: 2026-12-26

**Status**: Draft

**Input**: User description: "When a person presses Send now, the running tool call is aborted. Can we instead move it to a background job, and also notify the agent along with the person's steering message?"

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Be read now without losing the work (Priority: P1)

The agent is busy on a long step, such as a slow script. A person sends a message and presses "Send now". The agent reads the message at once, and the step carries on in the background instead of being thrown away. When it ends, its result comes back to the conversation.

**Why this priority**: Today being read now costs the work in progress. Minutes of work are lost, and the agent often starts the same step again.

**Independent Test**: Start a turn with a step that takes a minute and leaves a mark at its start and its end. Send a message and press "Send now". Check that the message is read within seconds, that the step finishes having run once, and that its result arrives once.

**Acceptance Scenarios**:

1. **Given** the agent is running a long step and a message is waiting, **When** the person presses "Send now", **Then** the agent reads the message in the same turn while the step keeps running from where it was.
2. **Given** a step was moved to the background, **When** it ends, **Then** its result is delivered to the conversation exactly once, whether or not the agent is busy.
3. **Given** a step was moved to the background, **When** the person looks at the conversation, **Then** the step is shown as running in the background, in the same place as other background work, and still is after a reload.

---

### User Story 2 - The agent knows what happened (Priority: P1)

Together with the person's message, the agent is told that its step was moved to the background because of that message, that it is still running, and how to refer to it.

**Why this priority**: Without this the agent may run the step again, doing the work and its side effects twice, or may answer as if the step had finished.

**Independent Test**: Move a step to the background and check what the agent receives before its next step: the notice first, then the person's message.

**Acceptance Scenarios**:

1. **Given** a step was moved, **When** the agent takes its next step, **Then** it has read both the notice and the person's message, with the notice first.
2. **Given** the person's message makes the step pointless, **When** the agent decides to stop it, **Then** it can cancel it as it can any background work, and no result is delivered.

---

### User Story 3 - A step that needs the conversation is cut off safely (Priority: P2)

Some steps cannot go on alone: one waiting for the person's answer, one that has already put questions to them, or one using a tool on the person's own device. For these, "Send now" works as it does today: the step is cut off and the agent is told.

**Why this priority**: It keeps "Send now" dependable for every step and avoids a question or a device action left behind with nobody attending to it.

**Independent Test**: Press "Send now" while a step waits for the person's answer. Check that the message is read at once, that the question is withdrawn, and that the agent is told the step was interrupted.

**Acceptance Scenarios**:

1. **Given** a step is waiting for the person's answer or for their device, **When** they press "Send now", **Then** the step is cut off, any open question is withdrawn, and the agent is told it was interrupted.
2. **Given** a step already moved to the background, **When** it tries to ask the person something or use their device, **Then** that attempt fails with a clear reason, which the step can handle or report in its result.

---

### User Story 4 - Stop still stops everything (Priority: P2)

A person presses Stop, or sends `/abort`, because they want the work to end. The step the agent is on stops, and so does any step an earlier "Send now" moved to the background.

**Why this priority**: The person saw that step as part of what the agent was doing for them. Stop must not leave it running out of sight.

**Independent Test**: Move a step to the background with "Send now", press Stop while the turn goes on, and check that the step ends early and no result arrives. Repeat with work the agent started in the background itself, and check that it carries on.

**Acceptance Scenarios**:

1. **Given** the agent is running a step, **When** the person presses Stop, **Then** the step is stopped and not moved to the background.
2. **Given** a moved step is still running, **When** the person presses Stop, **Then** it is stopped too, is shown as cancelled, and delivers no result.
3. **Given** the agent started background work itself, **When** the person presses Stop, **Then** that work keeps running, as today.

### Edge Cases

- The step ends just as the button is pressed: its result is used normally and nothing is moved.
- The agent is thinking, not running a step: that attempt is dropped and started again with the message, as today.
- The agent had asked for several steps at once: the running one moves; those not yet started are not run, and the agent is told so.
- The step ends moments after moving: its result may arrive together with the person's message, still only once.
- "Send now" is pressed again during a later step: that step moves too; each result arrives separately.
- The step cannot be moved because background work is not allowed there or could not be recorded: it is cut off and the agent is told why.
- The step had already changed something before moving: that stays, and the step goes on from there.
- The server or agent restarts while the moved step runs: it is reported as interrupted, like other background work.
- The person stops the turn after a step has moved: the turn and the moved step both stop, and no result arrives. This holds in a later turn too, if the step is still running.
- The step runs past its time limit in the background: it is stopped and reported as timed out.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Pressing "Send now" while a step is running MUST move that step to the background, unless FR-006 or FR-007 applies.
- **FR-002**: A moved step MUST continue from where it was. It MUST NOT be restarted or run twice.
- **FR-003**: The agent MUST read the person's message next, in the same turn, without waiting for the moved step.
- **FR-004**: Before the person's message, the agent MUST be told that the step was moved because of it, that it is still running and must not be run again, its handle, and how its result will arrive.
- **FR-005**: From the move on, the step MUST behave as existing background work does: listed with it, cancellable by the agent, notified when it ends, and its result delivered exactly once.
- **FR-006**: A step that is waiting for the person, has put questions to them, or is using a tool on their device MUST be cut off instead, with its open questions withdrawn and the agent told it was interrupted.
- **FR-007**: A step that cannot be moved for any other reason MUST be cut off, and the agent told, so that the message is always read.
- **FR-008**: Once moved, a step MUST NOT be able to ask the person anything, use their device or end the turn. Such an attempt MUST fail with a reason that says the step is in the background.
- **FR-009**: A moved step MUST be limited to 10 minutes from when it started, or to the agent's own step limit if that is longer.
- **FR-010**: A moved step MUST NOT gain any permission it did not have in the turn.
- **FR-011**: Stop and `/abort` MUST NOT move anything to the background: the step the agent is on is stopped, as today. They MUST also stop every step of that conversation that "Send now" moved and that is still running, and no result is delivered for it. Background work the agent started itself MUST keep running, as today.
- **FR-012**: A message sent without pressing "Send now" MUST behave as today: it is read when the current step ends.
- **FR-013**: The person's guide MUST describe what "Send now" does to a running step and when a step is cut off instead.

### Key Entities

- **Running step**: the one piece of work the agent is waiting on in its turn. It either ends in the turn, moves to the background, or is cut off.
- **Background work**: work that outlives the step that started it, with a handle, a state, a time limit and one delivered result. A moved step becomes one of these.
- **Move notice**: what the agent reads in place of the step's result.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After "Send now", the agent starts reading the message within 3 seconds, however long the step still has to run.
- **SC-002**: 100% of steps that do not need the person or their device finish the work they had begun, unless they are stopped, cancelled, time out or the server restarts.
- **SC-003**: No moved step runs twice as a result of the move, and no result is lost or delivered twice.
- **SC-004**: No question to the person is left open by a step that was moved or cut off.
- **SC-005**: One press is always enough, whichever kind of step is running.

## Assumptions

- This replaces the cut-off behaviour of spec 094 for steps that can be moved. There is no second button and no choice between moving and cutting off: the request was to do this "instead".
- The button, its wording and the waiting message look the same. A moved step is drawn as background work already is, so no mockup is needed.
- A person still cannot cancel background work from the WebUI; that was deferred in spec 058 and stays out of scope. Stopping the turn is how they stop a moved step themselves; they can also ask the agent.
- Only "Send now" moves a step. Moving one in any other way is out of scope.
- Discord and Telegram have no "Send now" button and are out of scope.
- Builds on message steering (spec 062), background work (spec 058) and "Send now" (spec 094).
- A prototype exists on the local branch `prototype/send-now-background`. It informs the plan and does not bind this spec.
