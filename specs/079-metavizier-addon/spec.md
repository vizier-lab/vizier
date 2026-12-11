# Feature Specification: Metavizier Addon

**Feature Branch**: `079-metavizier-addon`

**Created**: 2026-12-11

**Status**: Draft

**Input**: User description: "https://github.com/vizier-lab/vizier/issues/117 let's implement this, the idea basically is we will make a new addon called "metavizier" to user that have the permission "metavizier", this addon allow user to create/manage other agent that the interacting user have access to. A metavizier agent may not give any other agent the "metavizier" capabilities."

## Context

Setting up agents is handwork today: a person opens forms to create an agent, pick a model, and copy settings from one agent to the next. This feature lets them ask an agent to do it.

**Metavizier** is an addon. An agent that has it can create other agents and manage them in conversation. It has no authority of its own: it acts for the **interacting person**, the one whose message it is answering, and can do only what that person could do themselves.

| Question | Answer |
|---|---|
| Who can put the addon on an agent? | A person whose role has the new `metavizier` permission and who may manage that agent's integrations |
| Who can use it once it is there? | A person whose role has the `metavizier` permission, talking to that agent |
| Which agents can it touch? | Those the interacting person could manage themselves, never the metavizier agent itself |
| Who can never install it? | Any agent, on itself or on another agent |

Issue #117 proposed a scope set on each grant (self, owned agents, all agents). The interacting person's own access replaces that: there is no second scope to set, and two people talking to the same metavizier agent each reach only their own agents.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - I ask an agent to create another agent (Priority: P1)

A person with the `metavizier` permission adds the addon to one of their agents. They tell it "make me a research agent on the same model as you, that answers briefly". The agent creates it, and the new agent belongs to the person, as if they had filled in the form.

**Why this priority**: It is the shortest path to the value, and it needs the permission, the addon and acting for a person to work.

**Independent Test**: Install the addon on an agent, ask it for a new agent, and check that the new agent appears in the person's list, is owned by them and answers a message.

**Acceptance Scenarios**:

1. **Given** a person with the `metavizier` and create-agent permissions and an agent with the addon, **When** they ask for a new agent, **Then** it is created with the settings they described, is owned by them, and is ready to talk to without a visit to the settings.
2. **Given** a person whose role cannot create agents, **When** they ask for one, **Then** nothing is created and the agent says which permission is missing.
3. **Given** a person whose role does not include shell access, **When** they ask for an agent with a shell, **Then** it is refused for the same reason the form would give.
4. **Given** a name, model or setting that is not valid, **When** the agent tries to create it, **Then** nothing is created and the agent gets a reason it can act on.

---

### User Story 2 - I ask an agent to look at and change my other agents (Priority: P1)

A person asks "which of my agents still use the old model?" and then "move them to the new one". The agent lists the agents that person can reach, shows their settings without secrets, and changes the ones the person may edit.

**Why this priority**: Managing existing agents is the other half of the request, and where most of the handwork is.

**Independent Test**: With three owned agents and one shared with the person, ask for a list and a model change on all. Check that the three change, the shared one is refused, and no other setting moved.

**Acceptance Scenarios**:

1. **Given** agents the person owns, agents shared with them and agents they cannot reach, **When** they ask for a list, **Then** it names the first two kinds, says which ones they may change, and does not reveal that the third kind exists.
2. **Given** an agent the person owns, **When** they ask to change one setting, **Then** that setting changes and every other setting stays as it was.
3. **Given** an agent shared with the person, **When** they ask to change its settings, **Then** it is refused, because sharing does not allow editing.
4. **Given** an agent with stored secrets, **When** its settings are read, **Then** no secret value is shown.
5. **Given** the metavizier agent itself, **When** it is asked to change or delete itself, **Then** it is refused and says the person must do that themselves.
6. **Given** a new configuration that cannot start, **When** the change is applied, **Then** it is refused and the other agent keeps running as before.
7. **Given** an agent the person may delete, **When** they ask to delete it, **Then** Vizier asks them to confirm, naming the agent, and it is deleted only after they say yes.
8. **Given** a deletion waiting for confirmation, **When** the person declines, says nothing, or somebody else answers, **Then** the agent is not deleted.

---

### User Story 3 - The capability never spreads (Priority: P1)

An administrator lets a few people use metavizier. However those people, their agents or a hostile message in a conversation phrase it, no agent ends up with the addon unless a permitted person installed it by hand, and nobody gains reach they did not have.

**Why this priority**: Without this the addon is a way around the permission system, and the other stories cannot ship.

**Independent Test**: From a metavizier agent, and from an agent allowed to manage its own addons, try to install, enable or change metavizier on any agent. Each attempt is refused.

**Acceptance Scenarios**:

1. **Given** a metavizier agent and a person with every permission, **When** it is asked to put metavizier on another agent, new or existing, **Then** it is refused and says only a person can do that from the agent's page.
2. **Given** an agent allowed to manage its own addons, **When** it tries to add metavizier to itself, or turn it back on, **Then** it is refused.
3. **Given** a metavizier agent shared with someone who lacks the `metavizier` permission, **When** that person asks it to create or change an agent, **Then** it is refused, whatever the agent's owner may do.
4. **Given** two people with the permission talking to the same metavizier agent, **When** each asks for a list, **Then** each sees only the agents they can reach.
5. **Given** a scheduled task, a trigger, a dream, or another agent consulting it, **When** that run tries to use metavizier, **Then** it is refused, because no person is asking.
6. **Given** a person on a chat platform whose account is not linked to a Vizier user, **When** they ask, **Then** it is refused.

---

### User Story 4 - I ask an agent to connect another agent (Priority: P2)

A person asks "give the research agent web search and connect it to our Telegram bot". The metavizier agent adds the addon and the channel to that agent, so a new agent can be made fully useful in one conversation.

**Why this priority**: It completes the setup without a settings page, but creating and changing agents is already useful without it.

**Independent Test**: Ask for an addon and an MCP server on an owned agent, check both work there, then ask to turn one off and remove the other.

**Acceptance Scenarios**:

1. **Given** an agent whose integrations the person may manage, **When** they ask to add an addon, an MCP server or a channel, **Then** it is added to that agent and works, without restarting it.
2. **Given** an integration on such an agent, **When** they ask to change it, turn it on or off, or remove it, **Then** that happens, and nothing else on the agent changes.
3. **Given** a person whose role does not include managing integrations, **When** they ask, **Then** it is refused, even on an agent they own.
4. **Given** an integration with a token or key, **When** the agent lists or reads it, **Then** the value is hidden.
5. **Given** a bot token already used by another agent, **When** the person asks to use it again, **Then** it is refused for the same reason the settings page gives.

---

### User Story 5 - I decide who may use it, and can take it back (Priority: P2)

An administrator adds the `metavizier` permission to a role. People with that role find the addon on their agents' Addons page, with a plain warning of what it allows. Removing the permission, or the addon, ends it at once.

**Why this priority**: The refusals in Story 3 already protect the install; this makes the control easy to find and reverse.

**Independent Test**: Grant the permission to a role, install the addon as a member of it, then remove the permission mid-conversation. The next attempt is refused.

**Acceptance Scenarios**:

1. **Given** a role without the permission, **When** one of its members opens an agent's Addons page, **Then** metavizier is not offered, and a direct attempt to add it is refused.
2. **Given** a role with the permission, **When** a member adds metavizier, **Then** they first read that the agent will be able to create, change and delete agents on behalf of whoever is talking to it.
3. **Given** a conversation in progress, **When** the permission is removed from the person's role or the addon is turned off, **Then** the next metavizier action is refused, without a restart.
4. **Given** a person who manages an agent's integrations but lacks the `metavizier` permission, **When** they open its Addons page, **Then** they can turn metavizier off or remove it, but not add it or turn it on.

---

### User Story 6 - I can see what was done in my name (Priority: P2)

After a change, the person can look back at who asked for it, which agent made it, and what changed. An owner hears about it when someone else's request changed their agent.

**Why this priority**: Handing over this work needs a trail, but the feature is usable and safe without it on day one.

**Independent Test**: As an administrator, have a metavizier agent change another person's agent. Check the record on that agent, and that its owner was notified.

**Acceptance Scenarios**:

1. **Given** a metavizier agent created, changed or deleted an agent, **When** someone who may edit it (or, after a deletion, its former owner) looks at the record, **Then** it says when, who asked, which agent did it and which settings changed, by name and without secret values.
2. **Given** an administrator's request changed an agent owned by someone else, **When** the change is made, **Then** the owner is notified.
3. **Given** a person changed their own agent this way, **When** the change is made, **Then** they get no notification: the conversation already told them.

### Edge Cases

- **Several people in one turn** (a group chat, or a second person's message picked up while the agent is working): metavizier is refused for that turn and the agent says to ask again alone. It never picks one person's access over another's.
- **A message sent with a limited API key**: refused. Metavizier never gives more reach than the credential the message came with.
- **Work handed on** (subagents, background scripts, and the turns their results start): refused; metavizier works only in the turn that answers the person directly.
- **A message, web page or file the agent reads tells it to change agents**: the limits above still hold, so the most it can reach is what the interacting person can manage, and a deletion still waits for that person's own yes.
- **The person loses access between listing and changing**: access is checked again on each action, so the change is refused.
- **The managed agent is in the middle of a turn**: the change behaves as a save from the settings form does today, and the result says the agent was restarted.
- **The managed agent is already being changed**: refused as busy, with nothing half applied.
- **A name or id that matches several agents, or none**: nothing is changed; the agent is told to ask which one was meant.
- **Several agents to delete at once**: one confirmation may cover them if it names every one. Agents it does not name are not deleted.
- **A confirmation answered late**: access is checked again when the person says yes, and an agent that is already gone is reported as such.
- **One agent in a batch fails**: the others are still changed, and the result says which failed and why.
- **The managed agent also has metavizier** (a person installed it there): it can be managed like any other agent, but its metavizier addon cannot be touched.
- **The person who installed the addon leaves or loses the permission**: the addon stays for others with the permission. Nothing depends on who installed it.

## Requirements *(mandatory)*

### Functional Requirements

**Permission and addon**

- **FR-001**: The system MUST offer a role permission named `metavizier`. Existing roles MUST NOT gain it on upgrade; the built-in administrator role, which has every permission, has it.
- **FR-002**: The system MUST offer metavizier as an addon, added, turned on and off, and removed per agent like other addons. No agent has it by default.
- **FR-003**: Adding metavizier, turning it on or changing it MUST require the `metavizier` permission as well as what managing that agent's integrations requires today. Turning it off or removing it MUST require only the latter.
- **FR-004**: People without the permission MUST NOT be offered the addon.
- **FR-005**: Before metavizier is added, the person MUST be told plainly that the agent will be able to create, change and delete agents, and manage their integrations, on behalf of whoever is talking to it, within that person's access, and that for an administrator this means every agent.

**Acting for the interacting person**

- **FR-006**: Every metavizier action MUST be carried out as the interacting person, and MUST be allowed only if that person has the `metavizier` permission and could perform the same action themselves. The access of the agent's owner, or of whoever installed the addon, MUST NOT count.
- **FR-007**: Access MUST be decided by the same rules that decide it for a person using the settings pages, role limits included, so the two can never disagree.
- **FR-008**: Access MUST be checked on every action, at the time of the action. Removing a permission, a share or the addon MUST take effect on the next action without a restart.
- **FR-009**: Metavizier MUST work only in a turn that directly answers a message from one identified person. It MUST be refused when nobody is asking (schedules, triggers, dreams, consultations), in work handed on (subagents, background scripts and the turns their results start), when the sender is not linked to a Vizier user, when the turn carries messages from more than one person, and when the message came with a limited API key.
- **FR-010**: A refusal MUST say what is missing, in words the agent can pass on, without revealing an agent the person cannot reach.

**No spreading**

- **FR-011**: No agent may add, turn on or change metavizier on any agent, itself included, by any means the system gives agents, including the existing option that lets an agent manage its own addons. Only a person, acting directly, may. This MUST hold whatever the interacting person's permissions are.
- **FR-012**: An agent created through metavizier MUST NOT have metavizier.
- **FR-013**: A metavizier agent MUST NOT change or delete itself, or manage its own integrations, through metavizier.
- **FR-014**: Metavizier MUST NOT change users, roles, permissions, providers, server settings, or who owns an agent.

**What it can do**

- **FR-015**: The agent MUST be able to list the agents the interacting person can reach, with which of them that person may change, and to read the settings of those whose settings the person may view. Secret values MUST never be included.
- **FR-016**: The agent MUST be able to find out which models and settings are available to choose from, so it does not have to guess.
- **FR-017**: The agent MUST be able to create an agent. The interacting person MUST become its owner.
- **FR-018**: The agent MUST be able to change an existing agent's settings. A change MUST touch only the settings named, and a change that is not valid or cannot start MUST leave the agent as it was.
- **FR-019**: The agent MUST be able to list, add, change, turn on or off, and remove the integrations (addons, MCP servers and channels) of an agent whose integrations the person may manage. Metavizier itself is the exception (FR-011). The option that lets an agent manage its own integrations MUST be left to people.
- **FR-020**: The agent MUST be able to delete an agent the person may delete, but only after that person confirms it. The confirmation MUST be asked and enforced by the system, not left to the agent; it MUST name each agent to be deleted; only the person who asked may answer it; and no answer MUST mean no deletion. It MUST be available wherever metavizier can be used.
- **FR-021**: Creating and changing agents and their integrations MUST NOT need a confirmation.
- **FR-022**: Metavizier MUST NOT read another agent's conversations or memory.

**Record**

- **FR-023**: Every creation, change and deletion of an agent or its integrations made through metavizier MUST be recorded with the time, the interacting person, the metavizier agent, the conversation, the agent affected and the names of the settings changed, never secret values.
- **FR-024**: People who may edit an agent MUST be able to see its record. The record of a deletion MUST remain visible to the former owner.
- **FR-025**: An agent's owner MUST be notified when someone else's request through metavizier changes their agent or its integrations, or deletes it.

### Key Entities

- **Metavizier permission**: a role permission. It allows a person to install the addon and to use it.
- **Metavizier addon**: what turns an agent into a metavizier agent. It belongs to one agent and has no scope of its own.
- **Interacting person**: the one identified Vizier user whose message the current turn answers. Every action is theirs.
- **Managed agent**: any agent, other than the metavizier agent itself, that the interacting person may manage.
- **Change record**: one entry per creation, change or deletion: when, who asked, which agent did it, on which agent, and which settings.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can go from asking for a new agent to getting its first reply in under 2 minutes, without opening a settings page.
- **SC-002**: A person can change one setting on ten of their agents with one request, and no other setting on them changes.
- **SC-003**: For every combination of person and action that the access rules cover, metavizier gives the same answer as the settings pages, or a stricter one: 100% agreement, with no case where it allows more.
- **SC-004**: Every attempt by an agent to give itself or another agent metavizier is refused, on every path agents have for changing integrations or agents.
- **SC-005**: After the permission or the addon is removed, the very next action is refused.
- **SC-006**: Every creation, change and deletion made this way appears in the record with the person who asked, and no record or listing contains a secret value.
- **SC-007**: No agent is ever deleted through metavizier without a yes from the person who asked for it.

## Assumptions

- **The permission covers both installing and using.** The request says the addon is for people who have the permission, so a person without it cannot use a metavizier agent that is shared with them.
- **"Have access to" is judged per action.** Being able to reach an agent is enough to list it; changing it needs the right to edit it, which today means owning it or being an administrator.
- **The optional guide agent from #117 is not part of this feature.** The request describes only the addon, and #236 (onboarding) has the open question of which issue owns it.
- **Skills, scheduled tasks, triggers, memory and artifacts of other agents are out of scope**, and stay on the agent's pages.
- **Integration tokens** reach the agent as they do today when it manages its own integrations: the person types one in the chat, or gives it through the existing masked prompt where that is available.
- **No approval queue, dry run, rate limit or protected-agents list in this version.** Since metavizier needs a person asking and cannot spread, agents creating agents without end is not possible.
- **No badge on the agent.** The addon shows on the agent's Addons page like any other. A badge can follow if people miss it.
- **Sharing stays with people.** Changing who an agent is shared with is left to the settings pages.
- **An agent's other powers are unchanged.** An agent with a shell on the server can already do what the shell allows; this feature neither widens nor limits that.
- **New or changed screens are mocked up and reviewed before UI code**: the warning when adding the addon, and where the change record is shown. The deletion confirmation uses the existing way of asking a person a question.
- **Depends on** the per-agent access rules (spec 074), integrations (specs 016 and 017), proven platform accounts (spec 069) and notifications, all shipped.
