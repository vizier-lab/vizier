# Feature Specification: Remote mode

**Feature Branch**: `095-remote-mode`

**Created**: 2026-12-25

**Status**: Draft

**Input**: User description: "A button next to companion mode called remote mode. When it is on, the app keeps its connection to the server, so the person can use the app from another device and use the app's client tools, such as the browser. Companion is left out. The browser and future client tools are included."

## Overview

Some of an agent's tools run on the person's own computer, in the desktop app. The web browser is the main one. Today a message brings only the tools of the device it was sent from. A person who leaves their desk and continues the chat on their phone therefore loses the browser, even while the desktop app is still running and connected.

Remote mode lends one computer's tools to one chat. While it is on, messages the person sends in that chat from any of their devices can use those tools. The work still happens on the computer.

It works the same for a **server account** and for **This computer**. The look is drawn in the [mockup](remote-mode.html).

### Terms

- **Host**: the computer whose desktop app has remote mode on for a chat.
- **Other device**: anything else the person is signed in on with the same account: a phone's browser, another computer, another desktop app.
- **Client tools**: tools that a device offers to the agent and carries out itself, as opposed to tools that run on the server.
- **Remote tool**: a client tool marked as fit for use while nobody is at the computer. Only these are lent.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Use the computer's browser from the phone (Priority: P1)

A person turns on remote mode in a chat on their computer and leaves. On their phone they open the same chat and ask for something that needs the web browser. The agent uses the browser on the computer, and the phone shows the steps and the answer.

**Why this priority**: This is the feature. Everything else makes it clearer or safer.

**Independent Test**: With the offline test model and an agent with Web browser switched on, turn on remote mode in the desktop app, open the chat in a browser on another device, and ask for a page to be opened. It opens on the computer and the result reaches the other device.

**Acceptance Scenarios**:

1. **Given** a chat with an agent that has a remote tool, **When** the person presses the remote mode button and then Turn on, **Then** remote mode is on for that chat only.
2. **Given** remote mode is on, **When** the person sends a message from another device, **Then** the agent can use the host's remote tools together with the tools of the sending device.
3. **Given** remote mode is on, **When** the host's window is closed to the tray, shows another chat or the screen is locked, **Then** the remote tools keep working.
4. **Given** the agent is using the browser for a message from the phone, **When** the person presses Stop on either device, **Then** the work stops.
5. **Given** remote mode is off, **When** the person sends a message from another device, **Then** the agent has no tools of the computer, as today.

---

### User Story 2 - Know what is lent, and take it back (Priority: P1)

Before turning remote mode on, the person sees which tools other devices will be able to use, and which stay at the computer. While it is on, they can see that at a glance and turn it off at once.

**Why this priority**: The browser may be signed in to the person's accounts. Lending it must be a clear choice.

**Independent Test**: Open the panel for an agent with both Web browser and Companion. The browser is listed as available and Companion as only at this computer. Turn remote mode on and off, and check that other devices gain and lose the browser.

**Acceptance Scenarios**:

1. **Given** remote mode is off, **When** the person presses the button, **Then** a panel lists the tools that would be lent and those that would not, and nothing is lent until they press Turn on.
2. **Given** remote mode is on, **Then** the button is shown as active and the chat is marked in the sidebar.
3. **Given** remote mode is on, **When** the person presses the button, **Then** the same panel offers Turn off.
4. **Given** the agent is using a lent tool for another device, **When** remote mode is turned off, **Then** the running step is stopped at the next safe point (a click is never left half done) and no further step reaches the computer.

---

### User Story 3 - Know what the other device can use (Priority: P2)

On the phone, one line above the message box names the computer whose tools are in use. If that computer goes offline, the line says so, and the chat goes on without its tools.

**Why this priority**: A sleeping laptop is the most common failure. Without this line the agent just seems unable to browse.

**Independent Test**: With remote mode on, disconnect the computer's network. The phone says it is offline and the agent answers without the browser. Reconnect, and the line and the tools return with nothing pressed.

**Acceptance Scenarios**:

1. **Given** remote mode is on, **When** the person opens the chat on another device, **Then** a line names the host and what it lends.
2. **Given** the host loses its connection, **When** the person looks at the other device, **Then** the line says the computer is offline and its tools can't be used.
3. **Given** the host is offline, **When** the person sends a message, **Then** the agent answers without those tools and has been told why they are missing.
4. **Given** the host was offline, **When** it reconnects, **Then** its tools are available again for the next message.
5. **Given** the connection drops during a step, **Then** the agent is told that the result is unknown, and the step is never repeated automatically.

---

### User Story 4 - Meet a step only the computer can do (Priority: P2)

The agent reaches a sign-in page or a "prove you are human" check. The phone says that this can only be done at the computer, and offers to skip it. At the computer, Take over works as it does today.

**Why this priority**: These pages are common, and offering a button that cannot work would be worse than saying so.

**Independent Test**: From another device, have the agent ask for help with a sign-in. The other device offers only Skip, and the host offers Take over. Try both.

**Acceptance Scenarios**:

1. **Given** the agent asked the person to take over, **When** they look on another device, **Then** the card says which computer it must be done on and offers Skip this step, but not Take over.
2. **Given** the same request, **When** the person presses Skip on the other device, **Then** the agent goes on without that step.
3. **Given** the same request, **When** the person takes over at the computer and hands back, **Then** the agent goes on and the other device shows it.

### Edge Cases

- **Shared chat**: another person who can write in the chat never gets the host's tools. Neither do agents acting for someone else.
- **A second computer**: turning remote mode on where another computer is already the host asks first, then replaces it. A chat has one host at most.
- **Several chats** can have remote mode on at once, within the limits the browser already has.
- **The person quits the app, or it crashes**: remote mode ends, and stays off when the app is opened again. The app says so before quitting on purpose.
- **Switching account or signing out** in the desktop app ends remote mode for the account being left, after saying so.
- **Closing the lid**: most computers sleep, which counts as offline. The panel says so.
- **The agent's connection is turned off**, or an administrator disallows it, while remote mode is on: the tool is no longer lent from the next message, and the panel shows it.
- **Remote mode is turned on while the agent is already working** for another device: it applies from the next message.
- **A message added to a running reply** from another device does not change which tools that reply has.
- **The same tool on both devices**: the device that sent the message is used.
- **This computer, with no way for other devices to reach it**: the panel says web access is needed and leads to its setting.
- **A server too old for remote mode**: nothing new is needed. The app already refuses a server older than itself and says it needs an update.
- **The chat is deleted** on any device: remote mode ends for it.
- **A live voice call from another device** can use the lent tools, as a typed message can.

## Requirements *(mandatory)*

### Functional Requirements

**Turning it on and off**

- **FR-001**: The desktop app MUST offer a remote mode button beside the companion button in a chat's message box, when the agent has at least one remote tool. Other clients MUST NOT offer it.
- **FR-002**: Pressing the button MUST always open a panel, with remote mode on or off. The panel MUST list the tools that are lent, and the tools of the computer that are not, and hold the one control that turns it on or off.
- **FR-003**: Remote mode MUST apply to one chat. It MUST be off for every chat until the person turns it on, and only the person at that computer MUST be able to turn it on.
- **FR-004**: Turning it off MUST stop any step running for another device and prevent any later one.
- **FR-005**: Remote mode MUST NOT outlast the app. A lost connection or sleep MUST NOT turn it off.
- **FR-006**: A chat MUST have at most one host. Replacing it MUST be confirmed at the computer taking over.

**What is lent, and to whom**

- **FR-007**: Only client tools marked as remote tools MUST be lent. A tool that is not marked MUST stay at the computer, so a new tool is never lent by accident.
- **FR-008**: The agent's own web browser MUST be a remote tool. Companion's tools, and the request to share a window, MUST NOT be.
- **FR-009**: Marking a future client tool as a remote tool MUST be enough for it to be lent and listed in the panel, with nothing about that tool added to the server.
- **FR-010**: The tools MUST be lent only to messages sent by the same person, signed in to the same account, in that chat. They MUST NOT be available to other people in a shared chat, channels, scheduled tasks, triggers, dreams, reflections or other agents. The server MUST enforce this.
- **FR-011**: A message MUST get the sending device's own tools and the host's remote tools together. Where both have the same tool, the sending device's MUST be used.
- **FR-012**: Every rule that applies to a tool at the computer MUST apply when it is lent, including the agent's connection being on and the refusal to type passwords.

**Staying connected**

- **FR-013**: Lent tools MUST work while the host's window is hidden, shows another chat, or the screen is locked.
- **FR-014**: The host MUST be kept from going to sleep by itself while remote mode is on for any chat. The screen MAY turn off. This MUST end when the last chat's remote mode does.
- **FR-015**: After a lost connection the host MUST reconnect by itself and lend its tools again.
- **FR-016**: A step whose result was lost MUST be reported to the agent as unknown, and MUST NOT be repeated automatically.

**On the other devices**

- **FR-017**: While remote mode is on, the person's other devices MUST show the host's name, what it lends, and whether it is offline. This MUST change without a reload. Other people in a shared chat MUST NOT see it.
- **FR-018**: When the host is offline, the chat MUST go on without its tools, and the agent MUST be told that the computer is offline.
- **FR-019**: The steps, pictures and files of a lent tool MUST be saved with the chat and shown on every device, as they are for a message sent at the computer.
- **FR-020**: Stop MUST work from every device of the person.
- **FR-021**: A step that needs the person at the computer MUST say so on other devices, naming the computer, and MUST offer to skip it.

**Look and documentation**

- **FR-022**: The button, the panel, the sidebar mark, the phone's line and the sign-in card MUST follow the [mockup](remote-mode.html) in light and dark. States it does not draw (replacing a host, web access needed, warnings before quitting or switching account) MUST be drawn and approved before they are built.
- **FR-023**: The user documentation MUST explain what is lent and to whom, what keeps it connected, and what can only be done at the computer. It MUST warn that the browser may be signed in to the person's accounts.

### Key Entities

- **Remote mode of a chat**: the chat, the person, the host and its name, the remote tools it lends, and whether it is connected. It exists only while the app runs.
- **Remote tool**: a client tool with a mark that it may be used while nobody is at the computer.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can turn on remote mode in at most two presses and under 10 seconds.
- **SC-002**: Every task the browser completes for a message sent at the computer, without the person's help, it also completes for the same message sent from a phone.
- **SC-003**: Across all tests, another person, a channel, a scheduled task or another agent uses a lent tool 0 times.
- **SC-004**: After turning it off, no step begins on the computer later than 1 second.
- **SC-005**: Other devices show that the host is offline within 60 seconds of it losing its connection, and show it back within 60 seconds of its network returning.
- **SC-006**: Across all tests with connections cut during a step, no step is carried out twice.
- **SC-007**: With remote mode on, a plugged-in computer with its lid open is still reachable after 8 hours without anyone touching it.
- **SC-008**: Stories 1 to 4 give the same results on a server account and on This computer, and on Windows, macOS and Linux.

## Assumptions

- The person reaches the chat from another device in the ways that exist today: the server's web page or another desktop app, or web access for This computer. Web access reaches only as far as the person's network allows.
- Signing in to the account is enough to use lent tools. Devices are not paired one by one.
- The tools are lent to the chat's messages, not to new chats started on the other device. To use them there, the person turns remote mode on at the computer first.
- Other devices show the browser through the pictures saved with each step, not a live view.
- That lent browser steps keep working with the screen locked has not been tried yet. Planning MUST begin by checking it on all three systems.
- No app can prevent the sleep caused by closing a lid on macOS. The person is told, and nothing tries to get around it.
- Existing client tools, reconnection, background running, conversations and file storage are reused.
- The server must be updated before its accounts can use remote mode; the app's existing version check says so.

### Out of scope

- Companion mode from other devices, and answering its questions there.
- A live view of the browser, or Take over, on other devices.
- Apps. Their chats and data live only in the desktop app, so other devices cannot open them.
- Turning remote mode on from another device, or for all chats at once.
- Waking a sleeping computer, or unlocking a locked one.
- A mobile app ([#214](https://github.com/vizier-lab/vizier/issues/214)), and reaching This computer from outside its network.
