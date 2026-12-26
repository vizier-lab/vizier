# Feature Specification: Passing files to subagents and consulted agents

**Feature Branch**: `098-delegation-file-sharing`

**Created**: 2026-12-26

**Status**: Draft

**Input**: User description: "Currently, to my understanding, an agent spawning a subagent and/or consulting is unable to send a message with an attachment to each other." (The command was run without its own description; this is taken from the conversation that preceded it.)

## Context

Delegation is text only today. An agent that hires a subagent (spec 059) or consults another agent
(spec 064) can send it words, and gets words back. A file the person shared with the agent cannot
be handed on, a file the helper produces cannot be handed back, and a file the helper attaches to
its answer is discarded without anyone being told. Subagents can work around this by saving a file
as a permanent artifact of the agent; consulted agents have no way at all.

In this spec, the **delegator** is the agent that hires or consults, and the **helper** is the
subagent or consulted agent.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Hand files to a helper (Priority: P1)

A person uploads a spreadsheet and asks the agent to have it checked. The agent names that file
when it hires a subagent or consults another agent, and the helper can open and read it as a file
of its own conversation.

**Why this priority**: Without the source material, the helper can only work from a retyped
summary, which is impossible for images and unreliable for documents.

**Independent Test**: With an offline test agent, put a file in a conversation, hire one helper and
name the file, then have the helper list and read its files: it finds the file with the same
content. Repeat with a consultation.

**Acceptance Scenarios**:

1. **Given** a conversation holding a file, **When** the agent hires subagents and names the file
   for one task, **Then** that worker can list and read it, and workers of other tasks cannot.
2. **Given** a conversation holding a file, **When** the agent consults another agent and names the
   file, **Then** the consulted agent can list and read it, and it is told the file came with the
   request.
3. **Given** a request naming a file that the conversation does not hold, **When** it is made,
   **Then** it is refused naming the missing file, and no helper in that call is started.
4. **Given** a helper already working, **When** the delegator replies to its question or sends a
   follow-up with files, **Then** the helper receives those files along with the text.

---

### User Story 2 - Get files back with the answer (Priority: P1)

A helper produces a chart, a corrected document or a report file and attaches it to its answer. The
delegator receives the file in its own conversation and can read it, attach it to its reply to the
person, or keep it.

**Why this priority**: Files attached by a helper are lost silently today, so the delegator may tell
the person about a file that does not exist.

**Independent Test**: With an offline test agent, have a helper create a file and attach it to its
answer; collect the answer, then list the delegator's files and attach the returned file to the
reply.

**Acceptance Scenarios**:

1. **Given** a helper that attached files to its answer, **When** the delegator waits for it,
   **Then** the result names each file as it is now known in the delegator's conversation, and each
   can be opened.
2. **Given** a helper that finished after the delegator's turn ended, **When** its answer is
   delivered, **Then** the delivery names the files and they are already in the conversation.
3. **Given** a helper that attached an artifact of its own, **When** the answer arrives, **Then**
   the delegator receives a copy as a conversation file, not access to the helper's artifacts.
4. **Given** a returned file whose name is already taken in the delegator's conversation, **When**
   it arrives, **Then** it is stored under a distinct name and nothing is overwritten.

---

### User Story 3 - Send a file with a question (Priority: P3)

A helper that is blocked asks its delegator a question and includes a file, such as a screenshot of
what it found or a draft to approve.

**Why this priority**: Useful, but a helper can usually describe its question in words.

**Independent Test**: Have a helper ask a question naming one file; the delegator sees the question
together with the file and can read it before replying.

**Acceptance Scenarios**:

1. **Given** a working helper, **When** it asks a question and names a file it holds, **Then** the
   delegator receives the question and the file.

---

### Edge Cases

- A helper fails, times out or is stopped: files it had prepared are not returned.
- A file is changed or cleared by the sender after sending: the receiver keeps what was sent.
- The same file is named for several helpers in one call: each gets its own.
- More than 10 files named in one message: the message is refused and nothing is sent.
- A returned file cannot be copied (for example storage is unavailable): the text answer still
  arrives and says which file is missing and why.
- The delegator consults an agent the person may no longer use, then replies with files: the reply
  is refused as it is today and no file is copied.
- A consulted agent passes a received file on to its own subagent: it works as for any other file
  in its conversation.
- A helper's text mentions a file it did not attach: nothing is transferred.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An agent MUST be able to name files of its current conversation when hiring each
  subagent, when consulting each agent, and when replying or following up.
- **FR-002**: The helper MUST receive each named file in its own conversation, readable with the
  same means as any file there, and its request MUST list what was received.
- **FR-003**: Only files named explicitly MUST be transferred. A helper MUST NOT gain access to the
  rest of the delegator's conversation, files or artifacts, nor the reverse.
- **FR-004**: Files a helper attaches to its final answer MUST be placed in the delegator's
  conversation and named in the result, whether the result is waited for, read later or delivered.
- **FR-005**: A helper MUST be able to name files when it asks its delegator a question.
- **FR-006**: A transferred file MUST be a snapshot: later changes or removal on one side MUST NOT
  change the other side's file.
- **FR-007**: A transfer MUST NOT overwrite an existing file in the receiving conversation.
- **FR-008**: A message naming a missing file, or more than 10 files, MUST be refused as a whole
  with a reason the agent can act on.
- **FR-009**: No file MUST ever be dropped silently: the receiver gets it, or the sender or
  receiver is told that it did not arrive.
- **FR-010**: Consulting with files MUST require the same permission as consulting without them,
  checked again on every reply and follow-up.
- **FR-011**: The agent MUST be told, in the descriptions of the delegation actions, that files can
  be sent and returned, and that a file given to a consulted agent can be seen by whoever may read
  that consultation.
- **FR-012**: Transferred files MUST follow the lifetime of the conversation that holds them,
  including when a conversation or agent is deleted.
- **FR-013**: A transfer MUST survive a restart: an answer delivered after a restart still carries
  its files, and no file arrives twice.
- **FR-014**: Delegation without files MUST behave exactly as it does today.

### Key Entities

- **Delegated message**: a task, request, reply, follow-up, question or answer between a delegator
  and a helper; now text plus zero to 10 files.
- **Transferred file**: the receiver's own copy of a file, with a name unique in that conversation,
  its type and size.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An agent can have a helper work on an uploaded file in one delegation step, with no
  permanent artifact created and no retyping of its content.
- **SC-002**: 100% of files attached by a helper to a successful answer are either available to the
  delegator or reported as missing.
- **SC-003**: A helper can open no file of its delegator other than those sent to it.
- **SC-004**: A file sent and returned is identical in content to the original.

## Assumptions

- The transferable unit is a conversation file. An artifact is sent by first loading it as one.
- A helper returns files by attaching them to its answer, the same way an agent sends files to a
  person.
- The limit of 10 files per message matches the existing limit on files returned by a connected
  client. Existing size limits on files apply unchanged.
- No new screens. Files appear wherever a conversation's files appear today; showing them in the
  list of subagents and consultations is out of scope.
- Who may hire or consult, and where consulting is offered, is unchanged.
- Sharing a folder or a shell between agents is out of scope.
