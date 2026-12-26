# Feature Specification: Agent Access on the Desktop, and Voice Calls That Do What Chat Does

**Feature Branch**: `099-desktop-agent-access`

**Created**: 2026-12-26

**Status**: Draft

**Input**: User description: the web browser and Companion are switched on as addons of an agent, but they are features of the app, not of an agent or a connection. Move their switches to the app's settings, app-wide rather than per agent, and list which agents have saved sign-ins. Also, live voice must be able to do whatever normal chat can.

**Mockup**: [desktop-agent-access.html](../../design/mockups/desktop-agent-access.html)

**Changes**: [091-companion-mode](../091-companion-mode/spec.md), where Companion was an addon with two switches; [055-live-voice](../055-live-voice/spec.md) and [097-live-voice-controls](../097-live-voice-controls/spec.md), where a call in the chat carried none of the app's tools.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A call can do what chat can (Priority: P1)

A person on a voice call in a chat says "open the release page and tell me what changed". The agent uses its browser, exactly as if the sentence had been typed.

**Why this priority**: Today the agent silently has fewer abilities when spoken to, and neither it nor the person is told. It needs nothing from the other stories and can ship first.

**Independent Test**: For one agent and conversation, compare what the agent is offered and told for a typed message and for a spoken sentence. Apart from the note that the message was spoken, they are the same.

**Acceptance Scenarios**:

1. **Given** an agent that may browse, **When** the person asks for a page during a call in the chat, **Then** the agent opens it and the browser is shown as for a typed message.
2. **Given** a call in the chat with Companion on, **When** the agent needs to see a window, **Then** it can ask to, as in a typed conversation.
3. **Given** a model or thinking effort chosen for this chat, **When** the person speaks, **Then** the answer uses that choice.
4. **Given** files or references waiting in the message box, **When** the person finishes a sentence, **Then** they go with that sentence and leave the box; typed text stays there.
5. **Given** the agent handed its browser to the person, **When** the person speaks a sentence, **Then** the browser goes back to the agent, as when a message is typed.
6. **Given** something changes during a call (a feature is turned on, another model is chosen), **When** the next sentence is spoken, **Then** the change applies without restarting the call.
7. **Given** a call in a web browser rather than the app, **When** the person speaks, **Then** the agent has the tools and notes that web chat gives it, and none that need the app.

---

### User Story 2 - Decide in the app what agents may do here (Priority: P1)

Every agent a person chats with in the app can browse and join them on their screen, with nothing to set up. In Settings › Agent access they turn either off, for all agents at once. Nothing changes on any agent, or on the server.

**Why this priority**: The browser and Companion act on the person's computer, but today whoever manages an agent decides on them.

**Independent Test**: With an agent that has no addons, turn each feature on and off and check that the next message offers or withholds its tools.

**Acceptance Scenarios**:

1. **Given** a new install, **When** the person opens Agent access, **Then** both features are on and every agent is offered their tools.
2. **Given** a feature is turned on, **When** the person writes to any agent, on this computer or a server, **Then** that agent is offered it.
3. **Given** a feature is turned off while an agent is using it, **When** the switch moves, **Then** the use ends at once: the agent's browsers close, or companion mode ends.
4. **Given** Companion is on, **When** the person chooses how far agents may go, **Then** the choice is one of Look and point, Click and type, or Borrow the mouse, each including the one before.
5. **Given** two computers signed in to one account, **When** a feature is turned off on one, **Then** the other is unchanged.
6. **Given** a server account, **When** Companion is on, **Then** the page names the server where what agents read is saved.

---

### User Story 3 - See and forget saved browsers (Priority: P2)

A person sees which agents have a saved browser and when each was last used, and makes one of them forget its sign-ins.

**Why this priority**: Sign-ins outlast a conversation. Without the addon there is no other place to remove them.

**Independent Test**: Browse with two agents, forget one, and check that it is signed out while the other is not.

**Acceptance Scenarios**:

1. **Given** agents that have browsed, **When** the page opens, **Then** each is listed with when its browser was last used.
2. **Given** a listed agent, **When** the person presses Forget and confirms, **Then** its open browsers close, its sign-ins are gone, and it leaves the list.
3. **Given** the browser is turned off, **When** the page opens, **Then** the list is still there and Forget still works.
4. **Given** no agent has a saved browser, **Then** the list is not shown.

---

### User Story 4 - Find Companion while it is off (Priority: P2)

A person presses the companion button, or chooses Companion in the tray, while it is off. The island opens where they are, says that it is off, and offers to turn it on.

**Why this priority**: Someone who turned it off, perhaps long ago, must not press a button that does nothing.

**Independent Test**: With Companion off, open it in each way (message box, tray, keys, search) and turn it on from the island.

**Acceptance Scenarios**:

1. **Given** Companion is off, **When** it is opened in any way, **Then** the island says so and offers Turn on and a link to Agent access.
2. **Given** that island, **When** the person presses Turn on, **Then** companion mode goes on to the agent and what to share, with nothing to press again.
3. **Given** that island, **When** the person closes it, **Then** Companion stays off.

---

### User Story 5 - Upgrade from the addons (Priority: P2)

A person who used the addons updates the app. Their agents' sign-ins are still there, and both features work without setting anything up.

**Why this priority**: An update must not sign anyone out or take a feature away. It does offer both to agents that never had the addons, so people must be told.

**Independent Test**: Update an install where one of two agents had both addons, and check the switches, the sign-ins and the pages where the addons were.

**Acceptance Scenarios**:

1. **Given** an install where some agents had the addons, **When** the app is updated, **Then** both features are on for all agents, and every saved browser is kept.
2. **Given** a Companion addon that was limited to less than Borrow the mouse, **When** the app is updated, **Then** the level for all agents is the lowest one that any of the active account's agents had.
3. **Given** the update, **When** the person opens an agent's Connections or creates an agent, **Then** neither addon is there.
4. **Given** an agent file or agent that still names one of the addons, **When** it is loaded or imported, **Then** it works, and the addon is ignored.
5. **Given** an older app connected to a newer server, **When** its agents already have the addons, **Then** they go on working.
6. **Given** a newer app connected to an older server, **When** a feature is on, **Then** it works, whatever addons the server's agents have.

### Edge Cases

- A step needs the person during a call (a sign-in, choosing a window): the agent says so aloud when replies are spoken. The card alone is not enough for someone who isn't looking.
- Speech that is not understood, or a noise too short to be a sentence: waiting files and references stay in the box.
- The message box holds a file that is still uploading when a sentence ends: it stays in the box and goes with the next message.
- The person may no longer choose models for the agent: the sentence is answered as a typed message would be, with the reason shown.
- The person chooses a lower level while the agent has their mouse: it is given back at once.
- A deleted agent's saved browser is removed, as today. An agent whose server can't be reached keeps its own.
- The settings exist but can't be read: both features count as off, so that a choice to turn one off is never undone by a damaged file. No settings yet means on.
- More than 12 saved browsers: 10 are shown, with "Show all".

## Requirements *(mandatory)*

### Functional Requirements

**Voice calls**

- **FR-001**: A sentence spoken in a call MUST carry everything a typed message in the same conversation would: the client's tools and notes, the chosen model and thinking effort, waiting files and references.
- **FR-002**: What a sentence carries MUST be read when the sentence ends, not when the call starts.
- **FR-003**: What a spoken sentence may do MUST be checked by the server in the same way as for a typed message, including permission to choose a model.
- **FR-004**: A spoken sentence MUST hand a borrowed browser back to the agent, as a typed message does.
- **FR-005**: FR-001 to FR-004 MUST hold in the chat and in the companion island.
- **FR-006**: Anything a typed message gains later MUST reach spoken sentences too, and an automatic check MUST fail when the two differ.
- **FR-007**: When a turn ends by asking for something only the person can do, and replies are spoken, the agent MUST say what it needs.
- **FR-008**: A key limited to live voice MUST gain nothing from this: it still offers no tools of its own.

**Agent access**

- **FR-009**: The desktop app MUST have a settings page, Agent access, for local and server accounts alike, as in the mockup.
- **FR-010**: The web browser and Companion MUST each have one switch for the whole install, on by default for new installs and upgrades alike, kept on this computer.
- **FR-011**: Companion MUST have one level: Look and point, Click and type, or Borrow the mouse. It starts at Borrow the mouse, which is what the addon's defaults allowed.
- **FR-012**: The app itself MUST enforce the switches and the level; a page or an agent can't get around them.
- **FR-013**: The consents of companion mode MUST NOT change: once per session to act and to borrow, and every time before something that may send, buy, publish, delete or overwrite.
- **FR-014**: The page MUST show the keys that open Companion and lead to Shortcuts, where they are set.
- **FR-015**: The companion button MUST be shown in the app's message box whether or not Companion is on.
- **FR-016**: Remote mode MUST stay as it is: turned on per conversation, lending only tools that are on here.

- **FR-023**: The release notes MUST say that both features are now on for every agent, and where to turn them off.

**Saved browsers**

- **FR-017**: The page MUST list the active account's agents that have a saved browser, with when it was last used. It MUST NOT claim that an agent is signed in to anything.
- **FR-018**: Forgetting MUST ask first, and affect that agent alone.
- **FR-019**: Turning the browser off MUST NOT remove sign-ins, and neither MUST the absence of the old addon.

**The old addons**

- **FR-020**: Neither addon may be offered in Connections, agent creation or an agent's own management tools.
- **FR-021**: Stored agents and agent files that name them MUST still load, and older apps that rely on them MUST keep working until 1.0.0. Each such piece is listed in #82.
- **FR-022**: The user docs for Companion, the browser and live voice, the architecture notes and the feature map MUST describe the new behaviour.

### Key Entities

- **Agent access settings**: on this computer; whether agents may browse, whether they may join the person, and how far they may go.
- **Saved browser**: one agent's, for one account, on this computer; when it was last used.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For the same agent and conversation, the tools offered to a typed and a spoken message are identical, in the chat and in the island.
- **SC-002**: On a new install, an agent can browse and join the person with no setting changed. Either is turned off for all agents with one switch.
- **SC-003**: After an update, no saved sign-in is lost, and no agent sees a window or uses the mouse or keyboard without the person sharing or allowing it in that session.
- **SC-004**: With a feature off, no agent can use it, whatever its addons say.
- **SC-005**: Companion can be turned on from every place it can be opened from.

## Assumptions

- On by default is acceptable because Companion does nothing until the person opens it and shares something, and the browser is apart from the person's own and starts signed in to nothing.
- An administrator can no longer turn these two off for everyone on a server. The person at the computer decides. A block on the server's side can be added if a team needs it.
- "Whatever chat can" is about what the agent can do with a sentence. Commands such as `/checkpoint` stay typed: said aloud, they are words.
- Sites an agent is signed in to are not listed, because the app does not know them.
- Story 1 is delivered first, on its own.
- Live voice itself does not change: steering, muting and spoken replies work as in 097.
- Companion's own tools stay in the island. In the chat an agent can only ask to see a window, typed or spoken.
