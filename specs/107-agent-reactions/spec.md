# Feature Specification: Agent Reactions

**Feature Branch**: `107-agent-reactions`

**Created**: 2027-01-01

**Status**: Draft

**Input**: User description: "Agents can react with an emoji to a person's message, in personal chats (WebUI, desktop app, HTTP API)."

## Context

A person in a personal chat can already react to an agent's reply, and the agent learns of it on its next turn (spec 013). The other direction exists only on Discord and Telegram, where an agent puts a native reaction on a person's message. In the WebUI, the desktop app and the HTTP API an agent has no way to react, and a person's message shows no reactions. The only way an agent can say "seen", "on it" or "done" there is to write a message.

This feature lets an agent put an emoji on a person's message in a personal chat, at any point while it works, and shows it on that message.

A "personal chat" here is a conversation between one person and one agent, held in the WebUI, the desktop app or over the HTTP API.

The approved screen is in `design/mockups/agent-reactions.html`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The agent acknowledges a message with an emoji (Priority: P1)

A person writes something that needs no words back, or that the agent wants to acknowledge before it answers: "I've booked it", "from now on use 24-hour times". The agent reacts with an emoji. It appears on the person's message at once and stays there.

**Why this priority**: This is the feature. Every other story builds on a reaction that can be made and seen.

**Independent Test**: With the offline test model, send a message in the WebUI, have the agent react and then reply. The emoji appears on the sent message, and are still there after a reload.

**Acceptance Scenarios**:

1. **Given** a personal chat, **When** the agent reacts without naming a message, **Then** the reaction appears under the message that started the turn.
2. **Given** a message the person sent moments ago, without reloading the page, **When** the agent reacts to it, **Then** the reaction appears under it.
3. **Given** an agent's reaction is shown, **When** the person reloads, opens the conversation on another device, or reads it through the HTTP API, **Then** the reaction is there with the same emoji and the same reacting agent.
4. **Given** the same conversation open in two places, **When** the agent reacts, **Then** both show it without a reload.
5. **Given** an agent's reaction under the person's own message, **When** the person looks at or presses it, **Then** it says who reacted, and pressing it changes nothing. There is no control to add a reaction to their own message.

---

### User Story 2 - The agent reacts while it keeps working (Priority: P1)

A person asks for something that takes a while. The agent does some of the work, reacts 👀 or similar, carries on, and replies at the end. While it works, the person sends a follow-up; the agent reads it and reacts to that one without stopping. When it finishes, it may take back 👀 and put ✅.

**Why this priority**: The value of a reaction during long work is that it arrives during the work. A reaction that shows only with the reply tells the person nothing new.

**Independent Test**: Script the test model to run a slow step, react, run another slow step, then reply. The reaction is visible before the second step finishes.

**Acceptance Scenarios**:

1. **Given** an agent in the middle of a turn, **When** it reacts, **Then** the reaction shows immediately and the turn carries on.
2. **Given** a message sent while the agent was working and since read by it, **When** the agent reacts to that message, **Then** the reaction appears under that message and not under the one that started the turn.
3. **Given** the agent has reacted with 👀, **When** it takes that back and reacts with ✅, **Then** only ✅ is shown, in every open view and after a reload.
4. **Given** one turn, **When** the agent makes several reactions, on one message or on several, **Then** all of them are shown.
5. **Given** any reaction by an agent, **When** the person opens the turn's activity, **Then** reacting is not listed as a step, both while the turn runs and afterwards.

---

### User Story 3 - A reaction is the whole answer (Priority: P2)

A person says "thanks, that's all" or "noted, I'll tell the team". The agent reacts and writes nothing. The turn ends normally.

**Why this priority**: Without this, an agent that has already reacted has to add a redundant line, or the empty finish is treated as a failure and tried again.

**Independent Test**: Script the test model to react and then return no text. The turn ends once, with one reaction, no reply bubble, no error and no second attempt.

**Acceptance Scenarios**:

1. **Given** a turn in which the agent reacted, **When** it ends with no text, **Then** the turn completes normally: no retry, no fallback to another model, no error, no empty reply shown.
2. **Given** that turn, **When** it ends, **Then** the chat no longer shows the agent as working, and an HTTP API caller waiting for the answer receives a completed result with no text.
3. **Given** a turn in which the agent made no reaction, **When** the model returns nothing, **Then** it is handled as it is today.
4. **Given** a reaction-only turn, **When** the person sends the next message, **Then** the agent's view of the conversation includes that it reacted, and with what.

---

### Edge Cases

- **Nothing to react to**: a turn not started by a person's message (a trigger, a finished background job) and no message named. The agent is told there is no message to react to; nothing is stored or shown.
- **Background job finishes later**: the agent can still name an earlier message of the person in the same conversation, for example to replace 👀 with ✅.
- **A message that cannot be a target**: the agent's own reply, a message from another conversation, a message still waiting to be read, a message that does not exist. The reaction is refused with a reason the agent can act on, and the turn carries on.
- **Not an emoji**: a word or a sentence in place of an emoji is refused.
- **Repeat and absent**: adding a reaction already there changes nothing; taking back one that is not there changes nothing.
- **Other people's reactions**: an agent can take back only its own.
- **Names that collide**: an agent and a person with the same identifier are kept apart; their reactions are never merged, and one cannot remove the other's.
- **The turn is stopped or fails after reacting**: the reaction stays. It was already seen.
- **Conversation deleted or reset**: reactions go the same way as the messages they are on.
- **A message with attachments or no words**: the reaction sits on the bubble's corner; a message with no words has no bubble, so it sits under what the message shows.
- **The reacting agent has since been renamed or removed**: the reaction still shows, with whatever face and name are still known.
- **Side chats**: nothing is reacted to, stored or shown, in the side chat or in the conversation beside it.
- **Scheduled runs, dreams, reflections**: nobody is there to react to. Reacting is not offered, and an attempt (including from a script) is refused without storing anything. A reflection never adds a reaction to the chat it reads.
- **Work one agent does for another** (delegated workers, consultations): there is no person's message of its own, so reacting is not offered.
- **Reaction-only turn in a live voice call**: nothing is spoken; the reaction shows in the conversation.

## Requirements *(mandatory)*

### Functional Requirements

**Reacting**

- **FR-001**: An agent MUST be able to add an emoji reaction to a person's message in a personal chat, as an ordinary action at any point in a turn, after which the turn continues.
- **FR-002**: When the agent names no message, the reaction MUST go to the message that started the turn.
- **FR-003**: The agent MUST be able to name another of the person's messages in the same conversation that it has read, including one that arrived while it was working.
- **FR-004**: The agent MUST be able to take back its own reactions, and only its own.
- **FR-005**: The agent MUST be able to make several reactions in one turn.
- **FR-006**: The agent's instructions for reacting MUST ask for restraint: react when it means something, not to every message.
- **FR-007**: A reaction MUST NOT wake an agent or start a turn.
- **FR-008**: The result of a reaction attempt MUST tell the agent whether it took effect, and if not, why.

**Finishing**

- **FR-009**: A turn that ends with no text, after the agent added a reaction in it that still stands, MUST be treated as a completed turn: no retry, no fallback model, no error, no empty reply.
- **FR-010**: A turn without such a reaction that ends with no text MUST behave as it does today.

**Showing**

- **FR-011**: A reaction MUST appear to everyone viewing the conversation as soon as it is made, without waiting for the reply and without a reload, including on a message sent during the current page session.
- **FR-012**: Reactions MUST survive a reload and a restart, and MUST be returned with the conversation by the HTTP API.
- **FR-013**: Reactions on a person's message MUST show as a pill overlapping the bottom corner of its bubble, on the side away from the sender's face, with the emoji alone: in a personal chat only the agent can react there, so no face or count is drawn. The pill still names who reacted, on hover and to assistive technology.
- **FR-014**: In a personal chat the person MUST NOT be able to react to their own messages. Reacting to the agent's replies stays as it is today.
- **FR-015**: Reacting MUST NOT be listed as a step in the agent's activity trail.
- **FR-016**: The shared message component of the design system MUST have a place for reactions on a person's message.

**Record**

- **FR-017**: Every reaction MUST be tied to exactly one message and to who reacted, and MUST record whether that was a person or an agent. Reactions made before this feature count as people's.
- **FR-018**: The agent's own reactions MUST NOT be presented to it as people's feedback on its replies. It MUST still be able to tell, on later turns, what it reacted to.

**Where it does not apply**

- **FR-019**: Side chats MUST leave no trace of reactions.
- **FR-020**: Reacting MUST NOT be offered, and MUST be refused if attempted, where no person is there: scheduled runs, dreams, reflections, and work done for another agent.
- **FR-021**: Reacting on Discord and Telegram MUST keep working as it does today, and an agent there MUST NOT be given a second way to do the same thing.

### Key Entities

- **Reaction**: one emoji on one message by one reactor, with when it was added. A reactor is either a person or an agent. At most one of each (message, reactor, emoji).
- **Message**: a person's message or an agent's reply in a conversation. Either can carry reactions; who may react to which is a rule of the kind of conversation, not of the record.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person sees an agent's reaction within 1 second of the agent making it, even when the turn goes on for minutes.
- **SC-002**: 100% of agent reactions shown live are still shown, on the same message, after a reload and after a restart.
- **SC-003**: A reaction-only turn makes no extra model attempt and produces no error or empty reply, in 100% of cases.
- **SC-004**: No reaction, from a person or an agent, ever starts a turn.
- **SC-005**: Side chats, scheduled runs, dreams and reflections add zero reactions and zero reaction records.
- **SC-006**: Anyone looking at a reaction can find out who made it without leaving the message.

## Assumptions

- **Scope of channels**: personal chats in the WebUI, desktop app and HTTP API only. Discord and Telegram already have agent reactions and are unchanged. **WhatsApp is out of scope**: agents have no reaction action there and incoming reactions are ignored today, so adding them is more than trivial.
- **No new action for people**: nobody gains a new way to react. In particular, the HTTP API gets no new way for a person to react to their own messages.
- **Rooms later**: shared rooms (a later feature) will need people and agents reacting to each other's messages, and will have to show which agent reacted. The record (FR-017) allows it; no room behaviour or screen is part of this feature.
- **Availability**: every agent can react in personal chats. There is no setting to turn it off, as there is none for the other actions every agent has.
- **No limit on count**: restraint is asked of the agent, not enforced.
- **Notifications**: a reaction raises no notification of its own, and a reaction-only turn raises no "new reply" notification.
- **Shared and exported conversations** draw no reactions today, and that is unchanged.
- **Removal reaches the earlier turn's reactions**: an agent can take back a reaction it made in an earlier turn of the same conversation.
- **Older messages**: after a conversation is summarized to save space, messages the agent can no longer identify cannot be named.
