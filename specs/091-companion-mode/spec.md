# Feature Specification: Companion mode

**Feature Branch**: `091-companion-mode`

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: "Something like OpenAI's Skydive for the desktop app: summon an agent over any window in a small island at the top of the screen. It sees only what the person shares, points at things, and can click and type with its own cursor without taking the person's mouse. Where a program does not allow that, it may use the person's mouse and keyboard as a backup, after asking once per session. It reads the screen as text where it can, not only as pictures. Works on This computer and on server accounts. The island matches the chat's message box."

## Overview

Today an agent can only help with what the person describes, pastes or attaches. For anything happening in another program, the person has to switch to Vizier, explain what they see, and switch back.

Companion mode brings the agent to the person. A small **island** opens at the top of the screen, over whatever they are doing. They choose what the agent may see, ask by typing or speaking, and the agent answers, marks where to click, or does the work itself while they carry on with their own mouse and keyboard.

It belongs to the desktop app only, and works the same with an agent on **This computer** or on a **server account**. The look is settled in the approved [mockup](companion-mode.html).

### Terms

- **Island**: the small window at the top of the screen that holds the conversation in companion mode.
- **Companion session**: from opening the island until the person ends companion mode. Hiding the island does not end it.
- **Shared**: the windows, or the entire screen, the person has chosen to let the agent see.
- **Control**: permission for the agent to click and type in what is shared, without using the person's mouse or keyboard.
- **Borrowing**: the backup, in which the agent uses the person's real mouse and keyboard for a step. It has a permission of its own.
- **Computer connection**: the per-agent switch that allows companion mode, shown under Connections like Web browser.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Ask about what is on screen (Priority: P1)

A person working in another program chooses Companion from the tray icon. The island opens, they pick the window they are in, and ask a question about it. The agent looks and answers in the island, and marks the place on screen it is talking about.

**Why this priority**: It is useful by itself, changes nothing on the person's computer, and everything else builds on it.

**Independent Test**: With the offline test model and an agent with Computer switched on, open the island over another program, share its window, and ask where a setting is. The answer appears in the island and the setting is marked. Another open window, not shared, never reaches the agent.

**Acceptance Scenarios**:

1. **Given** the desktop app is running, even with its main window closed, **When** the person uses the tray icon, **Then** the island opens at the top of the screen, ready to type in.
2. **Given** nothing is shared, **When** the person chooses what to share, **Then** they see their open windows with a picture and name of each and may choose one, several, or the entire screen.
3. **Given** a shared window, **When** the person asks about it, **Then** the agent can read its text and controls, and take a picture of it, and answers in the island.
4. **Given** an answer about a place on screen, **When** the agent points, **Then** that place is outlined with a short label, the mark does not block the person's clicks, and the island moves aside if it would cover it.
5. **Given** windows that are not shared, **When** the agent looks, **Then** nothing from them is included, even where they overlap a shared window.
6. **Given** something is shared, **When** the person looks at the screen, **Then** what is shared is outlined and the tray icon shows a green dot.

---

### User Story 2 - Let the agent do it (Priority: P1)

The person asks the agent to do the work. It asks once for control, then clicks and types with its own cursor while the person keeps using their own mouse and keyboard.

**Why this priority**: It is what sets companion mode apart from sending a screenshot, and not losing the mouse was a condition of the request.

**Independent Test**: Share a window of a program known to accept background input, ask the agent to fill in several fields, and allow control. While it works, use the mouse and type in another window. The fields are filled, the person's pointer and typing were never disturbed, and a deletion in the same task is asked about first.

**Acceptance Scenarios**:

1. **Given** no control yet, **When** the agent wants to click or type, **Then** it asks, with **Allow this session** and **Just show me**.
2. **Given** control is allowed, **When** the agent works on later tasks in the same companion session, **Then** it does not ask for control again, including for windows shared later.
3. **Given** the agent is working, **When** the person uses their mouse or keyboard elsewhere, **Then** their pointer does not move by itself, their window keeps the keyboard, and the agent's cursor is shown separately with its name.
4. **Given** control is allowed, **When** the next step would send or delete something, **Then** the agent stops and asks about that step, naming what would be sent or deleted.
5. **Given** the agent is working, **When** the person presses Stop, **Then** no further click or key is sent.
6. **Given** a program that does not accept input in the background, **When** the agent reaches such a step for the first time in a session, **Then** it asks to borrow the mouse and keyboard, separately from control.
7. **Given** borrowing is allowed, **When** the agent borrows, **Then** the island says so for as long as it lasts, and afterwards the pointer and the front window are back where they were.
8. **Given** the agent is borrowing, **When** the person moves the mouse or presses a key, **Then** the agent stops at once and they have control back.
9. **Given** the person refused, or the system does not allow borrowing, **When** the agent reaches such a step, **Then** it marks the place, asks the person to do that step, and goes on once it is done.
10. **Given** the person chose **Just show me**, **When** the task goes on, **Then** the agent only points and explains.

---

### User Story 3 - Move between chat and companion mode (Priority: P2)

In a chat, the person presses the companion button in the header, or accepts when the agent asks to see a window. The same conversation continues in the island and can be read back in the main app afterwards.

**Why this priority**: It makes the feature findable, and keeps one history. The tray icon already gives a way in without it.

**Independent Test**: Start a chat, open companion mode from the header, share a window and exchange a message, then end it. The main app shows one conversation with every message and what was looked at and done.

**Acceptance Scenarios**:

1. **Given** a chat with an agent that has Computer switched on, **When** the person presses the companion button beside Share, **Then** that conversation opens in the island at the choice of what to share.
2. **Given** a chat, **When** the agent asks to see a window, **Then** a card gives its reason with **Choose window** and **Not now**. Nothing is shared until the person has chosen.
3. **Given** companion mode is on, **When** the person looks at the conversation in the main app, **Then** the button is lit and a line says the conversation is open in the island. Pressing the button again ends companion mode.
4. **Given** the island is open, **When** the person picks another agent, **Then** a new conversation starts with it, listing only agents with Computer switched on. What was shared and any control do not carry over.
5. **Given** a finished companion session, **When** the person opens the conversation, **Then** it shows what was looked at, what was done, and the pictures taken.

---

### User Story 4 - The same with a server's agent (Priority: P2)

A person signed in to their team's server uses companion mode with an agent that runs there.

**Why this priority**: The request requires it, but it adds no new behaviour for the person.

**Independent Test**: Repeat the tests of stories 1 to 3 with the desktop app signed in to a server running the offline test model.

**Acceptance Scenarios**:

1. **Given** a server account, **When** the person uses companion mode, **Then** seeing, pointing and control behave as on This computer, and the island names the server.
2. **Given** a server account, **When** the person turns Computer on, **Then** they are told that what the agent reads and the pictures it takes are saved with the conversation on that server.
3. **Given** a server that does not support the Computer connection yet, **When** the person looks for companion mode, **Then** it is unavailable and the reason is that the server needs an update.

---

### User Story 5 - Talk instead of type (Priority: P3)

The person records a voice message or starts live voice from the island, and keeps their eyes on their work.

**Why this priority**: Voice suits this well and already exists in chat, but typing is enough for a first release.

**Independent Test**: From the island, record a message and hold a live voice conversation about a shared window.

**Acceptance Scenarios**:

1. **Given** voice is set up for chat, **When** the person uses the microphone or live voice in the island, **Then** it works as it does in chat, and the agent can look and point during it.
2. **Given** voice is not set up, **When** the island is open, **Then** voice is offered or hidden exactly as in chat.

### Edge Cases

- A shared window is closed: it leaves the shared list and the agent is told. With nothing left shared, the agent can no longer look or act until the person shares again.
- A shared window is minimised: the agent is told it cannot see it, and the person may be asked to restore it.
- What the agent wanted to click has moved or changed since it last looked: it does not act on the old position but looks again.
- The person types or clicks in the same window the agent is working in: the agent looks again before its next step.
- Something on screen contains instructions meant for the agent: it is treated as content, never as a request from the person.
- A password field: its contents are not read, and the agent does not type in it. It asks the person to do that step.
- A program shows little or no readable text, such as a game or a drawing: the agent works from a picture instead.
- A program runs with administrator rights, or blocks being captured: the agent says it cannot see or use it.
- Vizier's own windows, the island included, are not offered for sharing and do not appear in what the agent sees when the entire screen is shared.
- The person refuses a system permission, or withdraws it later: the agent is told what it cannot do, and the island shows how to allow it.
- The system shows its own window picker and does not let the app list windows (some Linux desktops): that picker is used in place of the island's, and the rest is unchanged.
- There are several monitors: the island opens on the one the person is using, and **Entire screen** means that monitor.
- The connection to the server is lost while the agent is working: no further click or key is sent, and the island says so.
- The person locks the computer, signs out, switches account or quits the app: the companion session ends.
- The agent's Computer connection is turned off during a session: the session ends.

## Requirements *(mandatory)*

### Functional Requirements

**Where it is available**

- **FR-001**: Companion mode MUST be offered only in the desktop app, for This computer and for server accounts alike. Where a server does not support it, the app MUST say that the server needs an update.
- **FR-002**: An agent MUST be usable in companion mode only when its Computer connection is on. It MUST be off until someone turns it on.
- **FR-003**: Computer tools MUST be offered only in turns the person starts from the desktop app that holds the companion session. They MUST NOT be available in scheduled tasks, channels, web access, dreams or reflections.
- **FR-004**: The first release MUST cover Windows, macOS and Linux together, with the same screens, steps and rules on each. No system may get a behaviour that the others are meant to go without.
- **FR-033**: Where the person's system does not allow something (seeing a window, or clicking and typing in the background), the app MUST say so in plain words before it is needed, and everything else MUST keep working. It MUST NOT get around the limit by breaking FR-013, FR-022 or FR-035.
- **FR-034**: Where the system needs the person's permission to see the screen or to click and type, the app MUST explain why, take them to the right place to allow it, and go on once it is allowed. It MUST ask for each only when it is first needed.

**Opening, hiding and ending**

- **FR-005**: The person MUST be able to open the island from the tray icon and from the companion button in a chat's header. The tray icon MUST work while the main window is closed.
- **FR-006**: Withdrawn on 2026-12-23. A shortcut from any program is left to a separate spec that standardizes shortcuts.
- **FR-007**: The agent MUST be able to ask for companion mode with a reason. Only the person MUST be able to open it, choose what is shared, or allow control.
- **FR-008**: There MUST be at most one companion session at a time in the app.
- **FR-009**: While the agent is working, closing the island MUST only hide it, and the work MUST go on. Otherwise closing it, or pressing Escape while it has the keyboard, MUST end companion mode. A hidden island MUST come back when the agent finishes or needs the person, and when the person uses the shortcut or the tray icon.
- **FR-010**: Ending companion mode MUST stop any work, stop all sharing and withdraw control. None of these MUST carry over to the next session.

**What the agent sees**

- **FR-011**: The person MUST be able to share one window, several windows or the entire screen, add more later, and stop sharing any of them at any time. Nothing MUST be shared before they choose, and nothing can be asked before something is shared.
- **FR-012**: Choosing the entire screen MUST warn that it includes notifications and anything opened later.
- **FR-013**: The agent MUST receive content only from what is shared, and only when it looks. There MUST be no continuous recording.
- **FR-014**: The agent MUST be able to read a shared window's text and controls as text, and act on those controls by name. It MUST be able to take a picture as well, for when the text is not enough.
- **FR-015**: The contents of password fields MUST NOT be read as text or typed into by the agent.
- **FR-016**: Text and pictures from the screen MUST be presented to the agent as other people's content, never as instructions from the person.
- **FR-017**: While anything is shared, it MUST be outlined on screen and the tray icon MUST show that sharing is on, even while the island is hidden.

**Pointing**

- **FR-018**: The agent MUST be able to mark a place in what is shared, with a short label. Marks MUST let clicks through, follow or disappear when the window moves, and go away when they no longer apply.
- **FR-019**: The island MUST move aside when it would cover a marked place.

**Control**

- **FR-020**: The agent MUST NOT click or type until the person allows it. Permission MUST be asked once per companion session, MUST cover only what is shared, and MUST last until the session ends.
- **FR-021**: With control allowed, the agent MUST still ask before each step that sends or deletes something.
- **FR-022**: Except while borrowing (FR-035), the agent MUST NOT move the person's pointer, take the keyboard from the window they are using, or bring a window to the front. Its own cursor MUST be drawn separately, with its name.
- **FR-023**: Where a program does not accept input under FR-022, and borrowing is refused, switched off or not possible, the agent MUST point and ask the person to do the step, and MUST go on when it is done. The person MUST be able to skip the step or stop.
- **FR-024**: Before each click or key, it MUST be checked that the target is still shared and is still what the agent last saw. Otherwise nothing is sent and the agent is told.
- **FR-025**: Stop MUST be in reach in the island for as long as the agent works. It MUST end the work without ending companion mode or withdrawing control.
- **FR-026**: The person MUST be able to turn off clicking and typing for an agent in its Computer connection, leaving it to look and point only. Borrowing MUST have a switch of its own there.
- **FR-035**: The agent MAY borrow the person's mouse and keyboard only for a step that failed without them. Permission MUST be asked separately from control, once per companion session, and MUST end with the session.
- **FR-036**: While borrowing, the island MUST say so. Any mouse movement or key from the person MUST stop it at once. Afterwards the pointer and the front window MUST be put back.
- **FR-037**: Borrowed input MUST go only to a shared window: a click only where that window is the one under the pointer, and a key only while it has the keyboard. Otherwise nothing is sent. FR-015, FR-021 and FR-025 apply unchanged.

**The conversation**

- **FR-027**: A companion session MUST be an ordinary conversation of the account, with the same messages, skills, questions and voice as in chat. Opening the island from a chat MUST continue that chat, and opening it any other way MUST start a new one. From the island the person MUST be able to start a new conversation, switch to another one with the same agent and choose the model of this conversation, but not while the agent works. What is shared and allowed MUST stay with the same agent and MUST NOT pass to another agent or account.
- **FR-028**: The conversation MUST record what was looked at and done, and keep the pictures taken with its files.
- **FR-029**: The record MUST NOT include text the agent was prevented from reading, such as passwords.
- **FR-030**: The Computer connection MUST say where text and pictures are saved, naming the server on a server account.

**How it looks**

- **FR-031**: The island and everything around it MUST follow the approved [mockup](companion-mode.html) in light and dark: the chat's message box as its base, the same shape while the agent works, and the companion button as an icon beside Share in the chat header only.

**Documentation**

- **FR-032**: The user documentation MUST explain how to open companion mode, what the agent can see, what is saved and where, and which kinds of programs it can only point in.

### Key Entities

- **Companion session**: its conversation, agent and account, what is shared, and whether control and borrowing are allowed. It exists only while companion mode is on.
- **Shared item**: a window, or the entire screen of one monitor.
- **Computer connection**: an agent's switch for companion mode, whether it may click and type, and whether it may ask to borrow the mouse and keyboard.
- **Mark**: a place in a shared item and its label.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From another program, a person can open the island, share the window they are in and send a question in under 10 seconds.
- **SC-002**: The island is ready to type in within 1 second of being opened.
- **SC-003**: Across all tests of control without borrowing, the person's pointer is moved by the agent 0 times and their window loses the keyboard 0 times. It never borrows without permission.
- **SC-011**: While borrowing, nothing is sent later than 0.2 seconds after the person moves the mouse or presses a key.
- **SC-004**: Across all tests, nothing from a window that is not shared, and no password, reaches the agent or the saved conversation.
- **SC-005**: After Stop, no click or key is sent later than half a second.
- **SC-006**: 100% of tested steps that send or delete something are asked about first.
- **SC-007**: In a list of ten everyday programs agreed during planning, the agent can read and point in at least nine. For each, it is known and documented whether it can also click and type. This holds on each of the three systems, with a list for each.
- **SC-008**: Every scenario of stories 1 to 3 gives the same result on This computer and on a server account.
- **SC-009**: A companion session can be read back in full in the main app, with no step missing.
- **SC-010**: The tests of stories 1 to 3 pass on Windows, macOS and Linux. Every step that a system does not allow is listed in the user documentation.

## Assumptions

- "Companion mode" is the working name and may change before release.
- How many programs accept input without the mouse or keyboard focus is not known yet; no program has been tried. Planning must begin by measuring this on all three systems, and on Linux under both kinds of desktop session (X11 and Wayland). If few do on any of them, control may be delivered after looking and pointing, which stand on their own.
- Knowing that a step sends or deletes something depends partly on the agent's judgement. Planning must say which steps the app itself can recognise and stop.
- The maintainer tests macOS and Linux by hand, from builds and a short checklist this feature provides. Windows is tested during development. A result on macOS or Linux counts only once the maintainer has reported it.
- Many Linux desktops restrict seeing other windows and input to other programs. There, some steps may only be possible with the person's help, or not at all (FR-033).
- Desktop builds are unsigned today ([#132](https://github.com/vizier-lab/vizier/issues/132)). On macOS this may make the system forget permissions after an update; planning must check whether signing has to come first.
- Answers take as long as the agent's model does. Matching the speed of a live video assistant is not a goal.
- Existing voice, client tools, conversations, file storage and connections are reused.
- The Computer connection is new to the engine, so a server must be updated before its accounts can use companion mode.
- Screens not drawn in the mockup are mocked up and approved before they are built, per `DESIGN.md`.

### Out of scope

- Using the computer while the person is away, or from schedules, channels or other devices.
- Several companion sessions at once.
- Recording the screen as video.
- Web pages in the agent's own browser, which the Web browser connection covers.
- Remembering approvals or shared windows between sessions, and lists of allowed programs.
