# Feature Specification: Install-wide Integrations

**Feature Branch**: `084-install-integrations`

**Created**: 2026-12-15

**Status**: Draft

**Input**: User description: "i want to add "integration" section to the settings: what it does? 1. enable/disable mcp 2. enable/disable available addons 3. enable/disable channels 4. allow user to setup global mcp, that agent can connect to. may need permission to access these menus". Refined in conversation: a separate group in the Settings sidebar with its own pages, because there will be many more addons; agent counts instead of names, because one install can have many agents; the MCP switch stops only agents' own servers.

**Design**: [`design/mockups/settings-integrations.html`](../../design/mockups/settings-integrations.html), a clickable mockup of every screen and state below.

## Context

Channels (chat bots), addons and MCP servers are **integrations**. Today each one belongs to exactly one agent and is managed only from that agent's pages. Nobody can say "no agent on this install may use a shell", and a server that ten agents need is set up ten times, with its key copied ten times.

This feature adds a layer above the agents, in two parts:

| Part | What it does |
|---|---|
| **Switches** | Say what agents on this install may use: each channel, each addon, and agents' own MCP servers |
| **Global MCP servers** | Are set up once, by an administrator, and connected to any number of agents |

| Question | Answer |
|---|---|
| Who can open these pages? | A person whose role has the new `settings:integrations` permission |
| What does turning something off do to an agent? | It stops working there. The agent's own setup is kept, and works again when it is turned back on |
| What does the MCP switch stop? | Only the servers agents have of their own. Each global server has a switch of its own |
| Who connects an agent to a global server? | Whoever may manage that agent's integrations |
| Who sees a global server's address and keys? | Only people with the new permission |

An integration still belongs to one agent. A global server is a different thing: the install owns it, and agents are connected to it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - I decide what agents on this install can use (Priority: P1)

An administrator opens Settings and finds an Integrations group with Channels, Addons and MCP servers. On Addons they see every addon Vizier offers, how many agents have each one, and a switch. They turn Shell off, are told which agents that affects, and confirm. No agent can run a shell from then on.

**Why this priority**: It is the first three of the four requests, and the only way to enforce a rule across an install where many people own agents.

**Independent Test**: With two agents that have Shell, turn Shell off. Check that neither can use it from its next turn, that no path adds it to another agent, and that turning it back on restores both with the settings they had.

**Acceptance Scenarios**:

1. **Given** an addon some agents have, **When** an administrator turns it off and confirms, **Then** those agents no longer have its tools from their next turn, scheduled and other unattended runs included.
2. **Given** a channel with connected bots, **When** it is turned off, **Then** every agent's bot on that channel disconnects without a restart of Vizier.
3. **Given** something that is off, **When** it is turned back on, **Then** each agent that had it on has it again, with the same settings and secrets, and nobody sets anything up again.
4. **Given** an agent whose owner had turned the addon off on that agent, **When** an administrator turns the addon off and on again for the install, **Then** it is still off on that agent.
5. **Given** something that at least one agent uses, **When** an administrator turns it off, **Then** they are first told how many agents it affects, with at most three named, and can cancel.
6. **Given** something no agent uses, **When** it is turned off, **Then** it is off at once, without a question.
7. **Given** "Agents can have their own servers" is turned off, **When** an agent starts its next turn, **Then** it has no tools from its own MCP servers, and those from global servers still work.
8. **Given** an install that is upgraded to this version, **When** it starts, **Then** everything is on and every agent works as before.

---

### User Story 2 - I set up an MCP server once for many agents (Priority: P1)

An administrator adds a global server called `github` with its address and key, and a description of what it is for. The owner of an agent opens that agent's MCP page, sees `github` under Global servers, and switches it on. The agent has its tools from its next turn. The owner never saw the key.

**Why this priority**: It is the fourth request, and it removes the copied keys and repeated setup.

**Independent Test**: As an administrator, add a global server. As another person who owns an agent, connect it, and check that the agent can call its tools and that no page or response shows that person its address or key.

**Acceptance Scenarios**:

1. **Given** a person with the permission, **When** they add a server with a name, a description and either an address or a command, **Then** it appears in the list, is on, and is connected to no agent yet.
2. **Given** a global server that is on, **When** someone who may manage an agent's integrations connects that agent, **Then** the agent has its tools from its next turn.
3. **Given** a connected agent, **When** it is disconnected, **Then** only that agent loses the tools.
4. **Given** a person without the permission, **When** they look at an agent they manage, **Then** they see each global server's name, description and status, and never its address, command, arguments, headers or variables.
5. **Given** a global server in use, **When** an administrator changes its address or key, **Then** every connected agent uses the new one from its next turn.
6. **Given** a global server in use, **When** an administrator turns it off, **Then** every connected agent loses its tools from the next turn, and stays connected for when it is turned on again.
7. **Given** a global server in use, **When** an administrator deletes it, **Then** they are told how many agents it affects and that it cannot be undone, and after confirming, the server and its connections are gone.
8. **Given** a global server that one agent cannot reach, **When** other agents use it, **Then** they are not affected.

---

### User Story 3 - Nobody gets around a switch (Priority: P1)

An administrator turned Shell off and allows only global MCP servers. Someone who owns an agent tries to add a shell from the agent's page, while creating a new agent, by asking an agent that may manage its own integrations, and by asking a Metavizier agent. Every attempt is refused with a reason.

**Why this priority**: A switch that can be walked around is worse than none, because the administrator believes it holds.

**Independent Test**: With an addon, a channel and agents' own servers turned off, try to add and to turn on each of them through every way there is to do so. Each attempt is refused and nothing is saved.

**Acceptance Scenarios**:

1. **Given** an addon or channel that is off, **When** a person, an agent acting for itself or an agent acting for a person tries to add it, turn it on or change it on any agent, **Then** it is refused and the reason says it is turned off for this install.
2. **Given** agents' own servers are off, **When** anyone tries to add one, turn one on or change one, **Then** it is refused with the same kind of reason.
3. **Given** something that is off, **When** someone removes it from an agent they manage, or turns it off there, **Then** it is allowed.
4. **Given** something that is off, **When** a person creates an agent, **Then** it is not offered.
5. **Given** a person without the permission, **When** they try to change a switch or a global server by any means, **Then** it is refused and nothing changes.

---

### User Story 4 - I understand why my agent lost something (Priority: P2)

Someone who owns an agent notices it no longer answers on Telegram. On the agent's Channels page, Telegram says it was turned off by an administrator. They can remove it, but not turn it on.

**Why this priority**: Without it, a switch looks like a fault, and people ask the administrator or try to repair what is not broken.

**Independent Test**: Turn off a channel, an addon, a global server and agents' own servers, each in use by one agent, and read that agent's pages as its owner and as an administrator.

**Acceptance Scenarios**:

1. **Given** an agent that has something an administrator turned off, **When** its owner opens the page, **Then** the item is shown as turned off by an admin, not as failed or disconnected, and offers only to be removed or disconnected.
2. **Given** the same page opened by a person with the permission, **When** they look at the item, **Then** it leads them to the switch in Settings.
3. **Given** something that is off and that the agent does not have, **When** the owner looks at what can be added, **Then** it is not listed.
4. **Given** only global servers are allowed, **When** the owner opens the MCP page, **Then** it says so, and the agent's own servers are listed as stopped with their setup kept.

---

### User Story 5 - I find my way with many addons and many agents (Priority: P2)

An administrator of an install with dozens of addons and dozens of agents searches for one addon, filters to what is in use, and opens the list of agents that have it.

**Why this priority**: Many more addons are planned, and the pages must not need a redesign when they arrive. With the six addons of today it is only a convenience.

**Independent Test**: With 27 addons and 40 agents, find a given addon by a word of its description, list the agents that use it, and go to one of them.

**Acceptance Scenarios**:

1. **Given** the Addons page, **When** the administrator types in the search, **Then** only addons whose name or description contains it are shown, and an empty result says what was searched.
2. **Given** the filters All, In use and Off, **When** one is chosen, **Then** only matching addons are shown, and each filter shows how many it holds.
3. **Given** a filtered list, **When** a switch in it is changed, **Then** that row stays where it is until the filter or search changes.
4. **Given** something that agents use, **When** the administrator opens its count, **Then** they see those agents by name and can go to each one's page.
5. **Given** 40 agents that use an addon, **When** it is listed or turned off, **Then** neither the row nor the question grows with the number of agents.

---

### Edge Cases

- **A turn is running when something is turned off**: the turn finishes with the tools it started with. The next one does not have them.
- **Vizier runs on several machines**: a change made on one applies on all of them, without a restart.
- **The stored switches cannot be read**: nothing that is not already running starts until they can be. A failure to read never counts as on, and never disconnects a bot that is connected.
- **A global server has the same name as one of the agent's own**: the agent cannot be connected to it, and the page says the name is already in use. This holds while the agent's own server is off or stopped, since both would collide when it returns. Adding an own server with the name of a connected global server is refused the same way.
- **A global server is renamed to a name a connected agent already uses**: refused, saying how many agents are in the way.
- **A global server is renamed**: its tools are listed under the new name, so saved scripts that call the old one stop working. The form says so when the server is in use.
- **A local global server with many agents**: each connected agent runs its own copy on the machine running Vizier. The form says so.
- **Two administrators change the same thing**: the last change wins, and the pages show what is stored.
- **A change fails to save**: the switch returns to where it was and the person is told.
- **An agent is deleted**: its connections go with it. Global servers stay.
- **An addon this version no longer has, or has for the first time**: a switch kept for an addon that is gone has no effect. A new addon is on.
- **An app needs an addon or a server that is off**: it is reported as missing, as it is when an agent does not have it.
- **A channel is turned off during a conversation on it**: the conversation stays readable in Vizier. An answer not yet sent there is not delivered.
- **The person with the permission turns off something their own agent uses**: the same rules apply to their agents.

## Requirements *(mandatory)*

### Functional Requirements

**Access**

- **FR-001**: There MUST be one new role permission, `settings:integrations`, for everything in the Settings Integrations group: reading the pages, changing switches, and managing global servers.
- **FR-002**: The built-in administrator role MUST have it. Other existing roles MUST NOT gain it on upgrade.
- **FR-003**: A person without it MUST NOT see the group in Settings, and any attempt to read or change what it holds MUST be refused, naming the permission.
- **FR-004**: The new permission MUST NOT give access to any agent beyond showing the names of those that use something, and the existing permission to manage an agent's integrations MUST NOT give access to the group.
- **FR-005**: The Roles page MUST describe the permission as covering what every agent may use, and say that it allows running commands on the machine running Vizier, through local global servers.

**Switches**

- **FR-006**: There MUST be a switch for each channel and each addon this version offers, and one for whether agents can have MCP servers of their own.
- **FR-007**: Every switch MUST be on until someone turns it off, for existing installs, new installs and addons or channels added later.
- **FR-008**: While a channel or addon is off, no agent may use it: an addon gives no tools and starts no triggers of its own, and a channel has no connected bot.
- **FR-009**: While agents' own servers are off, no agent may use an MCP server of its own. Global servers MUST NOT be affected.
- **FR-010**: Turning a switch off or on MUST NOT change or delete any agent's own setup, secrets, or its own on/off choice.
- **FR-011**: A change MUST apply without a restart of Vizier or of any agent, and without stopping a turn: to tools from each agent's next turn, and to channels within 10 seconds.
- **FR-012**: While something is off, adding it, turning it on or changing it on an agent MUST be refused for everyone and by every way there is to do it, with a reason that says it is turned off for this install. Turning it off there and removing it MUST stay allowed.
- **FR-013**: Turning off something in use MUST ask first, saying how many agents it affects and what happens to them.

**Global MCP servers**

- **FR-014**: People with the permission MUST be able to add, change, turn on and off, and delete global MCP servers, remote or local, with the same options an agent's own server has, plus a description.
- **FR-015**: A global server's name MUST be unique among global servers and follow the same rules as the name of an agent's own server.
- **FR-016**: Adding a global server MUST NOT connect any agent to it.
- **FR-017**: Anyone who may manage an agent's integrations MUST be able to connect it to a global server that is on, and to disconnect it at any time.
- **FR-018**: An agent allowed to manage its own MCP servers MUST be able to see global servers and connect and disconnect itself, under the same rules. An agent acting for a person MUST be able to do so for the agents that person could.
- **FR-019**: No agent, acting for itself or for a person, may add, change or delete a global server or change a switch.
- **FR-020**: Each connected agent MUST have a connection of its own, so that one agent's failure or use never affects another's.
- **FR-021**: An agent's tools from a global server MUST be listed and called as those of its own servers are, under the server's name.
- **FR-022**: An agent MUST NOT have two servers with the same name, its own and global ones counted together.
- **FR-023**: Saved secrets MUST be shown masked even to people with the permission, be protected at rest as other integration secrets are, and be kept when a change leaves them untouched.
- **FR-024**: People and agents without the permission MUST only ever be given a global server's name, description, whether it is on, and the state and number of tools of the connection of an agent they can see. Error text shown to them MUST NOT reveal its address, command or secrets.
- **FR-025**: The form MUST say that every connected agent uses the same account.

**Pages**

- **FR-026**: Settings MUST have an Integrations group, after Administration, with the pages Channels, Addons and MCP servers.
- **FR-027**: Each item MUST show its name, its description, how many agents use it and its switch. The number MUST open the list of those agents by name, each leading to its own page if the person may open it.
- **FR-028**: The Addons page MUST list addons by name and offer a search and the filters All, In use and Off, each with its count.
- **FR-029**: An agent's MCP page MUST list global servers apart from the agent's own, with the state of this agent's connection to each.
- **FR-030**: An agent's pages MUST show what an administrator turned off as such, distinct from failed, disconnected and turned off on the agent, and MUST NOT offer it among what can be added. The same holds where an agent is created.
- **FR-031**: Every page MUST have a loading, a failed and an empty state, and work on a phone and with the keyboard alone.

**Record**

- **FR-032**: Every change to a switch or a global server MUST be recorded with who made it, what changed and when. For a global server, only the names of the changed settings are recorded, never their values. People with the permission MUST be able to read the record.
- **FR-033**: Connecting an agent to a global server and disconnecting it MUST appear in that agent's integration activity, like other changes to its integrations.

### Key Entities

- **Install switch**: whether one channel, one addon, or agents' own MCP servers may be used on this install. On unless turned off.
- **Global MCP server**: a server the install owns: name, description, how to reach it or start it, its secrets, whether it is on.
- **Global server connection**: one agent's use of one global server. It holds no settings of its own.
- **Install integration change**: a record of one change to a switch or a global server.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An administrator can stop a channel, an addon or agents' own servers for every agent in under 15 seconds, from opening Settings, whatever the number of agents.
- **SC-002**: After something is turned off, no agent uses it in any turn that starts later, on every way a turn can start.
- **SC-003**: After something is turned off and on again, 100% of the agents that had it work as before, with nobody entering a setting or secret again.
- **SC-004**: Every way to add, turn on or change an integration is covered by a check that it is refused while the switch is off.
- **SC-005**: Giving a tenth agent an existing global server takes one switch and no secret.
- **SC-006**: No page, response, error, log or record gives a global server's address, command or secrets to someone without the permission.
- **SC-007**: An install upgraded to this version behaves as it did before until someone turns something off.
- **SC-008**: With 50 addons and 100 agents, an administrator finds a given addon and the agents that use it in under 20 seconds.
- **SC-009**: An agent's owner can tell, from that agent's page alone, that an administrator turned something off.

## Assumptions

- The mockup is the agreed design. Where it and this spec differ, this spec decides.
- "Turned off" applies from an agent's next turn rather than cutting a running one short, as changes to an agent's integrations do today.
- The WebUI and the desktop app's own window are not channels that can be turned off.
- Addons only some editions have, such as the desktop app's web browser, are listed where they exist.
- Owners of affected agents are not notified of a change. They see it on the agent's page.
- The record of install-wide changes can be read, but has no page of its own in this version.
- The desktop app shows the same pages, to the person using it.

**Not in this version**

- Limiting a switch or a global server to certain roles, people or agents.
- Connecting every agent, or new ones, to a global server automatically.
- Global setup for addons and channels, such as one search key for all agents.
- Signing in to a global server with a browser (OAuth), planned with [#231](https://github.com/vizier-lab/vizier/issues/231).
- Turning an agent's own server into a global one.
- Grouping addons by topic.
