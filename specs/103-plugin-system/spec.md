# Feature Specification: Plugin System and Admin Policy

**Feature Branch**: `103-plugin-system`

**Created**: 2026-12-27

**Status**: Draft

**Input**: User description: "i want to create plugin system where user can add additional addons/tools, channels, hooks, and modify the webui looks. language agnostic (maybe like mcp via stdio or http, but we may also support python script via monty). a plugin is system wide, installed by user with the permission to do so. admin able to force a plugin (and addons too) on agent, and preconfigure a plugin (and addons) on agent (example: shared api key for brave search)". Refined in conversation: install from a Git URL, a folder or an archive; a build step that may call the plugin's own script; a description and requirements shown to the person installing; WebUI looks, pages, floating widgets and declared actions; one spec for all of it. A marketplace is not in scope.

**Mockup**: [mockup.html](mockup.html), a clickable mockup of every screen and state. Where it and this spec differ, this spec decides.

## Context

Tools, chat platforms and MCP servers reach agents as **Connections**. New kinds of them can only be added by changing Vizier itself. An administrator can turn a kind off for the whole install, but can't require one. Only MCP servers can be set up once for many agents, as **global servers**, and each agent must still be connected to them by hand.

This feature adds two things that work together:

| Part | What it does |
|---|---|
| **Policy** | Says, for each addon (built in or from a plugin) and each global MCP server, which agents have it. For addons, also which settings are decided for them |
| **Plugins** | Packages, written in any language, that add tools, hooks, channels and WebUI changes to an install |

| Question | Answer |
|---|---|
| Who installs plugins? | A person whose role has the new `settings:plugins` permission |
| Who sets policy? | A person whose role has the existing `settings:integrations` permission |
| Who is a plugin installed for? | The whole install. Policy decides which agents use it |
| Is a plugin's program sandboxed? | No. It runs with the Vizier server's own access, and the review says so. Its WebUI pages are sandboxed |
| Does Vizier install software a plugin needs? | No. It says what is missing and how to get it |
| Can a plugin need another plugin? | Yes. Vizier fetches it from where the manifest says, and it gets a review and an approval of its own |

A plugin can run in one of three ways: as a **local program** that Vizier starts, as a **remote service** Vizier connects to, or as **embedded scripts** in Vizier's own restricted Python, which need no other software.

**Terms**

- **Contribution**: one thing a plugin adds: a set of tools, a hook, a channel, a theme, a page, a widget, an overlay or an action.
- **Hook**: a step a plugin adds at a fixed point of an agent's work. It either **changes** what passes through, or **guards** it: allows or denies it, and removes what may not pass.
- **Administrator**: here, a person with the permission the action needs.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - I set up an addon once for many agents (Priority: P1)

An administrator opens Brave Search in Settings, gives it the install's shared key and locks that setting. They make it on by default for all agents. Every agent can search from its next turn. Agent owners see "Managed by your administrator" where the key would be.

**Why this priority**: It is a direct request, it removes copied keys, and it is useful before any plugin exists.

**Independent Test**: With two agents owned by different people, lock a shared key for Brave Search and turn it on by default. Both can search, and neither owner can see the key on any page or in any response.

**Acceptance Scenarios**:

1. **Given** an addon with a locked shared key, **When** an agent that has the addon uses it, **Then** it works with the shared key, and its owner entered nothing.
2. **Given** a locked setting, **When** the owner opens the addon on their agent, **Then** the setting is shown as managed by the administrator, without its value if it is secret, and can't be changed.
3. **Given** a setting with a default that is not locked, **When** the owner changes it, **Then** their agent uses the owner's value and other agents keep the default.
4. **Given** an addon on by default, **When** an owner turns it off on their agent, **Then** it stays off there.
5. **Given** a shared secret in use, **When** the administrator replaces it, **Then** every agent uses the new one from its next turn.
6. **Given** an addon whose address decides where the key is sent, **When** the administrator shares a key, **Then** the address is locked with it, and the page says why.

---

### User Story 2 - I require an addon or MCP server on agents (Priority: P1)

An administrator makes an addon or a global MCP server required for all agents, or for some they choose. Owners see it on their agent as required, and can't remove it or turn it off.

**Why this priority**: It is a direct request, and it is what makes security plugins worth having.

**Independent Test**: Require an addon for one of two agents. Try to remove it and turn it off in every way there is. Each attempt is refused, and the other agent is not affected.

**Acceptance Scenarios**:

1. **Given** an addon required for all agents, **When** a new agent is created, **Then** it has the addon from its first turn.
2. **Given** a required addon, **When** the owner, the agent itself or an agent acting for a person tries to remove it, turn it off or change a locked setting, **Then** it is refused with a reason that names the policy.
3. **Given** an addon that needs a setting no default provides, **When** an administrator tries to require it, **Then** they are asked to provide it first.
4. **Given** a required addon, **When** the administrator lifts the requirement, **Then** agents that had set it up themselves keep their own setup, and it is gone from the others.
5. **Given** an addon that agents already set up themselves, **When** it becomes required, **Then** their own setup is kept, and the policy's locked settings take its place while the policy holds.
6. **Given** a global MCP server, **When** an administrator requires it for all agents, **Then** every agent, present and future, is connected from its next turn, and no owner or agent can disconnect it.
7. **Given** a global MCP server on by default, **When** an owner disconnects their agent, **Then** it stays disconnected there.
8. **Given** a required global server that can't be reached, **When** an agent starts a turn, **Then** the turn runs without its tools, and the agent's page shows the server's state.

---

### User Story 3 - I install a plugin that adds tools (Priority: P1)

An administrator pastes a Git URL. Vizier shows what the plugin is, who wrote it, what it adds, what it asks for, what must be installed first and the exact commands it will run. They approve, watch it build, and turn it on. Its tools can then be added to agents like any addon.

**Why this priority**: It is the base of every other plugin story.

**Independent Test**: Install the same small plugin from a Git URL, an archive and a folder. Each time, add it to an agent and call its tool. Check that nothing of the plugin ran before approval.

**Acceptance Scenarios**:

1. **Given** a Git URL with a tag, branch or commit, **When** it is submitted, **Then** the review shows the exact commit, and that commit is what is installed.
2. **Given** an archive or a folder, **When** it is submitted, **Then** it goes through the same review and is identified by a fingerprint of its contents.
3. **Given** any source, **When** the review is shown, **Then** nothing from the plugin has run.
4. **Given** a plugin with a build step, **When** the review is shown, **Then** it lists every command and the full text of every script in the package that a command calls directly.
5. **Given** an approved plugin, **When** it builds, **Then** the administrator sees the output as it happens and can cancel.
6. **Given** a build that fails, **When** it ends, **Then** the plugin is not turned on, the output is kept, and the administrator can try again.
7. **Given** an installed plugin with tools, **When** someone who may manage an agent's connections looks at what can be added, **Then** the plugin is there beside the built-in addons, with a settings form.
8. **Given** an existing MCP server, **When** its author adds a manifest and changes nothing else, **Then** it can be installed as a plugin and its tools work.
9. **Given** a person without the permission, **When** they try to install, update or remove a plugin by any means, **Then** it is refused.

---

### User Story 4 - I know what a plugin needs before I install it (Priority: P1)

The review lists what must be on the machine, what is already there, and what is missing, with a command or link to get it.

**Why this priority**: Without it, the first sign of a missing program is a failed build that few people can read.

**Independent Test**: Review a plugin that needs one program that is present, one that is missing and one optional one that is missing. Check that the list is right and that installing is blocked only by the missing required one.

**Acceptance Scenarios**:

1. **Given** a missing required program, **When** the review is shown, **Then** it says what it is, why it is needed and how to get it on this system, and installing is blocked until it is found.
2. **Given** a missing optional program, **When** the review is shown, **Then** it says what will not work without it, and installing is allowed.
3. **Given** an instruction to install something, **When** it is shown, **Then** it can be copied, and Vizier never runs it.
4. **Given** the person installed what was missing, **When** they check again, **Then** the list is updated without starting over.
5. **Given** a plugin that doesn't support this system or this version of Vizier, **When** it is reviewed, **Then** it says so and can't be installed.

---

### User Story 5 - A plugin guards what agents do (Priority: P1)

An administrator installs a plugin that blocks messages and tool calls holding customer data, and requires it for all agents. When an agent tries to send such data, the call is denied, and the agent and the person see why.

**Why this priority**: It is the main reason given for forcing a plugin, and a guard with gaps is worse than none.

**Independent Test**: With a required plugin that denies one tool and removes one word from replies, try both in a chat, a script, a subagent, a scheduled task and a dream. Then stop the plugin and check that the guarded actions are blocked.

**Acceptance Scenarios**:

1. **Given** a hook on tool calls, **When** it denies a call, **Then** the tool does not run, the agent is told the reason and can go on, and the turn does not fail.
2. **Given** a hook on tool calls, **When** a script the agent wrote calls a tool, **Then** the hook sees that call as it would any other.
3. **Given** a hook that changes replies, **When** an agent replies, **Then** the changed text is the only one that is shown, sent or saved.
4. **Given** a hook that changes messages, **When** a person writes while the agent is busy, **Then** that message goes through the hook too.
5. **Given** a required guard that has stopped or doesn't answer in time, **When** an agent reaches an action it guards, **Then** the action is blocked, and the reason says the guard is unavailable.
6. **Given** a hook that is not a guard, **When** it fails, **Then** the action goes on and the failure is recorded.
7. **Given** several hooks on one point, **When** one denies, **Then** the action is denied, whatever the others say.

---

### User Story 6 - I change how the WebUI looks and what it holds (Priority: P2)

An administrator installs a plugin with the company's look, a page of its own on the rail and a floating timer. They make the look the default for everyone. A person drags the timer to another corner, and it stays there.

**Why this priority**: It is a direct request, but agents gain nothing from it, and it relies on the package work of story 3.

**Independent Test**: Install a plugin with one of each kind of WebUI contribution. Use each on a computer and a phone, in light and dark. Then turn the plugin off and check that all of it is gone.

**Acceptance Scenarios**:

1. **Given** a plugin with a look, **When** an administrator makes it the default, **Then** everyone who has not chosen their own sees it. If they also lock it, everyone sees it.
2. **Given** a plugin with a page, **When** a person opens it, **Then** it follows the current theme and can use only the abilities the review listed.
3. **Given** a floating widget, **When** a person drags, collapses or hides it, **Then** Vizier remembers that for them.
4. **Given** a widget an administrator made required, **When** a person tries to hide it, **Then** they can't, but they can still move and collapse it.
5. **Given** a widget, **When** a dialog, a menu, a notification or a request for approval opens, **Then** the widget is below it.
6. **Given** an overlay such as a watermark, **When** a person clicks through it, **Then** the click reaches what is under it.
7. **Given** a button a plugin added to messages, **When** a person presses it, **Then** the plugin receives that message and its answer is shown.
8. **Given** a plugin page that freezes or fails, **When** a person goes on using Vizier, **Then** the rest works as usual.

---

### User Story 7 - I connect agents to a chat platform Vizier doesn't know (Priority: P3)

An administrator installs a plugin for Matrix. An agent's owner adds a Matrix connection with a bot's credentials, and people can talk to the agent there.

**Why this priority**: It is a direct request, and it needs the most change. Everything else is useful without it.

**Independent Test**: With a plugin for a test platform, connect an agent, send it a message from there and read its reply. Link an account and check that the agent knows who is writing.

**Acceptance Scenarios**:

1. **Given** a plugin with a channel, **When** an owner opens their agent's Channels page, **Then** the platform is listed and is set up like the built-in ones.
2. **Given** a connected channel, **When** a person writes to the bot, **Then** the agent answers there, attachments included.
3. **Given** a person who has not linked their account, **When** they write, **Then** they are treated as unregistered, whatever the plugin says about them.
4. **Given** a person who proves their account with a code, **When** they write again, **Then** the agent knows them as that Vizier user.
5. **Given** a channel's program that stops, **When** it does, **Then** it is started again with growing pauses, and the agent's page shows its state.

---

### User Story 8 - I keep plugins up to date, and remove them (Priority: P2)

An administrator checks for an update, sees what changed, approves it, and goes back to the earlier version when it misbehaves.

**Why this priority**: An installed plugin that can't be updated or undone safely becomes a risk, but the first install comes first.

**Independent Test**: Update a plugin to a version that asks for one more permission and changes its build script. Check that both are shown and need approval. Go back, then remove it.

**Acceptance Scenarios**:

1. **Given** a plugin from a Git URL, **When** the administrator checks for updates, **Then** they are told whether there is a newer version, and nothing is changed.
2. **Given** an update, **When** it is reviewed, **Then** changes to permissions, requirements, commands, scripts and contributions are shown against the installed version.
3. **Given** an update that fails to build or start, **When** it does, **Then** the installed version goes on working.
4. **Given** an updated plugin, **When** the administrator goes back, **Then** the earlier version works again without a new build.
5. **Given** a plugin that agents use, **When** it is turned off or removed, **Then** the administrator is first told how many agents it affects and which policies require it.
6. **Given** a removed plugin, **When** it is installed again, **Then** agents that had it have their settings back.

---

### User Story 9 - I write a plugin (Priority: P2)

An author writes a manifest and a small program, links their folder to a Vizier of their own, and sees changes as they save.

**Why this priority**: Without authors there are no plugins, but administrators can use ready ones first.

**Independent Test**: Following only the documentation, write a plugin with one tool and one page, in a language Vizier has no kit for, and run it.

**Acceptance Scenarios**:

1. **Given** a linked folder, **When** the author changes a file, **Then** the plugin is reloaded without a new install.
2. **Given** a manifest with a mistake, **When** it is read, **Then** the message names the field and says what is expected.
3. **Given** a running plugin, **When** the author opens it, **Then** they see its state, its output and its recent failures.
4. **Given** a tool or hook short enough for embedded scripts, **When** the author writes it as one, **Then** it works with no other software on the machine.

---

### User Story 10 - A plugin improves what a tool gets and gives back (Priority: P2)

An administrator installs a plugin that runs shell commands through a program that shortens their output. An agent asks for `git status`; the plugin runs `rtk git status` instead, and the agent reads a tenth of the text. Another plugin removes menus and ads from fetched pages.

**Why this priority**: It makes every agent cheaper and better without changing an agent, but nothing depends on it.

**Independent Test**: With one plugin that rewrites shell commands and one that shortens fetched pages, run both tools in a chat, a script and a scheduled task. Check what ran, what the agent read, and that a guard judged the rewritten command.

**Acceptance Scenarios**:

1. **Given** a hook that changes the input of one tool, **When** an agent calls that tool, **Then** the tool runs with the changed input, and other tools are not affected.
2. **Given** a hook that changes the output of one tool, **When** the tool returns, **Then** the agent or its script receives the changed output.
3. **Given** a changed call, **When** a person opens it in the chat, **Then** they see what the agent asked for, what ran, which plugin changed it and, if it was kept, the original output.
4. **Given** a changing hook and a guard on the same tool, **When** the tool is called, **Then** the guard judges the input that will really run.
5. **Given** a changing hook that fails or takes too long, **When** the tool is called, **Then** it runs unchanged, and the failure is recorded.
6. **Given** an agent that needs the full output, **When** it asks for the call to be left unchanged, **Then** the tool runs as asked, and guards still judge it.

---

### User Story 11 - A plugin uses the agent's tools and a model (Priority: P2)

An administrator installs two plugins. **Auto memory** looks at what an agent found in a web search and saves what is worth keeping to that agent's memory, after the agent has gone on. **Sure?** asks a small model how well a reply is supported by what the agent read, and shows "Low confidence" under a reply that is not. For each plugin the administrator picks the model and a daily limit.

**Why this priority**: It turns hooks from filters into helpers. It relies on hooks (stories 5 and 10) and adds cost, so it comes after them.

**Independent Test**: With both plugins on one agent, run a search and ask a question. Check that a memory is saved, that the reply has its label, that both show in the agent's usage under the plugin's name, and that neither works for an agent without the plugin.

**Acceptance Scenarios**:

1. **Given** a hook that runs after a step, **When** the step ends, **Then** the agent goes on at once, and the hook's work follows in the background.
2. **Given** a plugin allowed to use one tool, **When** its hook calls that tool, **Then** it runs as the agent's own call would, for the same agent and person, and any other tool is refused.
3. **Given** a plugin with a model setting, **When** its hook asks the model, **Then** the model chosen in that setting answers, and the plugin never receives a provider key.
4. **Given** a model setting nobody has filled in, **When** the hook asks the model, **Then** the agent's chat model is used.
5. **Given** a model setting the administrator locked, **When** an owner opens the plugin's settings on their agent, **Then** they see that it is managed and can't change it.
6. **Given** a hook that labels a reply, **When** the reply is shown, **Then** Vizier draws the label under it with the plugin's name, and the words of the reply are unchanged.
6a. **Given** a plugin whose author wants the agent to know the result, **When** its hook adds a note for the agent, **Then** the agent reads it with its next step, or in its next turn if this one has ended, marked with the plugin's name, and a person can see what it was told.
7. **Given** a plugin that reached its daily limit, **When** its hook asks a model, **Then** it is refused, the hook fails in the way it declared, and administrators see why.
8. **Given** a hook that calls a tool, **When** that call would start the same plugin's hooks again, **Then** they are not started, and guards of other plugins still judge the call.

---

### User Story 12 - A plugin builds on another plugin (Priority: P3)

**Ticket alerts** tells an agent when a customer it is writing about has an open ticket. It doesn't talk to the ticket system itself: it needs the plugin **Ticket desk** and calls its tools. An administrator who installs Ticket alerts is told so, reviews what is missing, and gets both.

**Why this priority**: It keeps authors from copying each other's work, but a plugin that needs no other is useful on its own.

**Independent Test**: Install a plugin that needs one that is not installed. Check that each is reviewed and approved by itself, that they work together, and that the needed one can't be removed without saying what stops.

**Acceptance Scenarios**:

1. **Given** a plugin that needs another, **When** it is reviewed, **Then** the review lists each needed plugin as installed, missing or a version that doesn't fit, with the reason it is needed.
2. **Given** a needed plugin that is missing, **When** the administrator goes on, **Then** it is fetched from the source the manifest names and has its own review and approval, and nothing of either runs before its approval.
3. **Given** a needed plugin that is optional and missing, **When** the review is shown, **Then** it says what will not work without it, and installing is allowed.
4. **Given** two plugins that need versions of a third that can't both be met, **When** the second is reviewed, **Then** it is refused, and the message names both plugins and what each asks for.
5. **Given** an agent, **When** it gets a plugin's addon, **Then** it also gets the addons that one needs, and the person giving it is told.
6. **Given** a plugin that others need, **When** an administrator turns it off or removes it, **Then** they are first shown which plugins and agents stop working, and those plugins are turned off in the same step or nothing is.
7. **Given** a needed plugin that has stopped, **When** a plugin that needs it is opened, **Then** it is shown as waiting for that one, by name.

---

### Edge Cases

- **A turn is running when a policy or plugin changes**: the turn keeps the tools it started with. A newly required guard applies from the next turn.
- **The stored policy can't be read**: no new work starts until it can be, because a required guard might be missing. It never counts as "no policy".
- **A required addon is also turned off for the install**: the two can't be combined. Turning it off asks to lift the requirement first.
- **A global server becomes required or on by default, and an agent has a server of its own with that name**: the administrator is told how many agents are in the way before saving. Requiring is refused until the names differ; on by default skips those agents and says so.
- **Someone adds a server, or renames one, to the name of a required global server**: refused, as for a connected one today.
- **A required global server is turned off or deleted**: the same as for an addon. The requirement must be lifted first.
- **Two policies cover the same agent**: one for chosen agents wins over one for all agents, setting by setting, except that a requirement for all agents can't be weakened.
- **A shared secret is deleted**: agents that rely on it are shown as not set up, naming the policy. A required guard in that state blocks what it guards.
- **A required guard locks everyone out**: an administrator can always turn the plugin off in Settings, or by command on the server when the WebUI can't be used. Hooks never run on Settings.
- **Two plugins, or a plugin and a built-in, use the same id**: the second is refused at review. Tools with the same name are kept apart by their plugin.
- **Two hooks change the same thing**: they run in an order the administrator can see and change, each on the result of the one before. Guards always run after all of them.
- **A hook changes an input into something the tool doesn't accept**: this counts as a failure of the hook, and the tool runs with the input from before it.
- **A script reads a tool's output line by line, and a hook changed its form**: the agent is told which tools have changed output, and its script can ask for one call to be left as it is.
- **A fetched page tells the plugin what to remember**: text from outside can try to plant a false memory. A memory a plugin saves says which plugin saved it and from what, so that it can be found and removed. Model answers are data to the plugin, never instructions to Vizier.
- **Nobody can answer**: a tool that asks a person for approval or an answer is refused when a hook calls it.
- **A side chat, or a dream**: hooks run, but what they may call is no more than the conversation itself may. In a side chat nothing is saved.
- **Vizier stops while background hook work is running**: that work is dropped, not repeated. It is shown as interrupted.
- **The model in a setting is no longer there**: the hook fails in the way it declared, and the plugin's page names the setting. Another model is never used instead.
- **A model setting in a shared plugin**: each request uses the model chosen for the agent it is for.
- **A hook shortens output that holds something a guard removes**: the original is not kept, whatever the first hook asked for.
- **A hook answers with something invalid**: this counts as a failure of the hook.
- **Plugins that need each other in a circle**: refused at review, naming the circle.
- **An install is cancelled after a needed plugin was approved**: the needed one stays installed and unused, and its page says that nothing needs it.
- **The needed plugin is installed from another source than the manifest names**: the one that is installed is used if its id and version fit. The review shows where it came from.
- **An update of a needed plugin no longer fits**: the review of the update names the plugins it would break, and it can't be approved until they are updated or turned off. Going back to an earlier version is checked in the same way.
- **A guard needs a plugin that has stopped**: the guard counts as stopped. If it is required, what it guards is blocked.
- **An owner turns off an addon that another on that agent needs**: they are told which one, and both are turned off or neither is.
- **A build asks a question or for a password**: it can't be answered. The build fails, and the message says that builds can't ask.
- **A build never ends**: it is stopped at its time limit.
- **A script downloads something while building**: the fingerprint doesn't cover it. The review says so, and points out downloads it recognizes.
- **An archive with files that point outside it, or that is far larger unpacked**: refused.
- **A repository that needs a sign-in**: it can use a stored global secret. Credentials in the URL are refused, so that they are never stored or shown.
- **A branch moved since the install**: nothing changes until an administrator updates.
- **Vizier runs on several machines**: each machine that needs the plugin prepares the same version. One that can't is shown, and work that needs a required guard is not run there.
- **A program a plugin needs is later removed**: the plugin is shown as unhealthy with the same help as in the review.
- **A plugin crashes again and again**: it is restarted with growing pauses and shown as failed. Other plugins and Vizier go on.
- **Two widgets start in the same corner**: they are stacked. A widget left outside a smaller window is brought back in.
- **A look that can't be read, such as pale text on white**: the review warns. Appearance settings always stay readable, so a person can get out of it.
- **An agent is exported and imported elsewhere**: its plugin settings go with it, without policy values or shared secrets. A missing plugin is named.

## Requirements *(mandatory)*

### Functional Requirements

**Access**

- **FR-001**: There MUST be a new role permission, `settings:plugins`, for installing, updating, turning on and off, configuring and removing plugins. The built-in administrator role MUST have it; other existing roles MUST NOT gain it on upgrade.
- **FR-002**: The Roles page MUST say that this permission allows running programs on the machine running Vizier.
- **FR-003**: Setting policy MUST need `settings:integrations`. Making a WebUI contribution a default, locked or required MUST need `settings:plugins`.
- **FR-004**: No agent, acting for itself or for a person, may install or change a plugin or a policy.

**Policy**

- **FR-005**: For each addon, built in or from a plugin, an administrator MUST be able to choose: off, available, on by default, or required. Every addon MUST start as available on upgrade, except those already turned off.
- **FR-005a**: For each global MCP server, an administrator MUST be able to choose the same: off, available, on by default, or required. Every global server MUST start as available, with today's connections kept.
- **FR-006**: On by default and required MUST apply either to all agents, present and future, or to chosen ones.
- **FR-007**: For each setting of an addon, an administrator MUST be able to leave it to the agent, give a default the owner can change, or lock a value.
- **FR-008**: A policy's secret setting MUST hold a reference to a global secret, never the value itself.
- **FR-009**: Sharing a secret MUST also lock every setting that decides where that secret is sent. An addon MUST declare those settings, and one that has not MUST have all its settings locked while a secret is shared.
- **FR-010**: Values of shared secrets MUST NOT appear in any page, response, error, log, record, export or agent-readable text.
- **FR-011**: Refusals under a policy MUST hold for every way there is to change an agent's connections, and MUST name the policy as the reason.
- **FR-012**: An agent's own setup MUST be kept under a policy, and be in force again when the policy is lifted.
- **FR-013**: Agent owners MUST see which addons, global servers and settings are managed by an administrator, and which are required.
- **FR-014**: A policy change MUST apply from each agent's next turn, on every machine, without a restart.
- **FR-015**: Requiring an addon or a global server MUST be refused while it is missing a needed setting or is turned off.
- **FR-016**: A global server's settings MUST stay entirely the administrator's, as today: owners see its name, description and state, never its address or secrets. A policy adds no settings of its own to it.
- **FR-016a**: A required global server that fails MUST NOT stop an agent's work. Only a plugin's hooks can guard actions.
- **FR-016b**: Channels and agents' own MCP servers keep their on/off switch only. A server that should be required is set up as a global one.

**Plugin package**

- **FR-017**: A plugin MUST have a manifest with an id, a name, a version, a summary, the versions of Vizier it supports, how it runs, what it asks for and what it adds. It MAY have an icon, a longer description, an author, a license, a home page and the systems it supports.
- **FR-018**: A plugin MUST be able to run as a local program, a remote service or embedded scripts. The first two MUST work with any language. Channels MUST need one of the first two.
- **FR-019**: Tools MUST be offered in the way MCP servers offer them, so that an existing MCP server needs only a manifest.
- **FR-020**: A plugin MUST be able to declare its settings with the same field types as built-in addons, for the install and for each agent.
- **FR-020a**: A setting MUST be able to be a **model**: a provider's model and, where it has any, its thinking effort, chosen with the same pickers as the model of an agent's activities. A plugin MAY have several, each saying what it is for. Left empty, it means the agent's chat model.
- **FR-020b**: A plugin MUST only ever name the setting when it asks a model. It MUST NOT receive provider keys, or choose a model that no setting holds.
- **FR-020c**: Policy MUST apply to a model setting as to any other: left to each agent, a default, or locked.
- **FR-021**: The manifest MUST list the plugin's permissions, each shown in plain words. Vizier MUST refuse anything of its own that the plugin asks for without having declared it.
- **FR-022**: The review MUST state that a local program and a build step are not sandboxed and have the Vizier server's access. It MUST NOT suggest that permissions limit them.

**Install**

- **FR-023**: Plugins MUST be installable from a Git URL (with an optional tag, branch or commit, and an optional subfolder), an archive (uploaded or from a URL) and a folder on the server.
- **FR-024**: Every source MUST go through the same steps: fetch, read the manifest, review, build if needed, check that it starts, turn on.
- **FR-025**: Nothing from the plugin may run before a person approves the review.
- **FR-026**: The installed version MUST be fixed to an exact commit or a fingerprint of its contents, shown on its page. Vizier MUST NOT update a plugin by itself.
- **FR-027**: Installing, updating and removing MUST be possible from the WebUI and from the command line, with the same review.
- **FR-028**: A folder MUST be copied when installed. A separate linked mode for authors MUST run it in place, reload on change, and be marked wherever the plugin is shown.

**Build**

- **FR-029**: A manifest MAY give build commands, with others for each system, and a time limit. A command MAY call a script, which MUST be inside the package.
- **FR-030**: Approval MUST cover the exact commands and package contents shown. An update that changes the commands or a script they call directly MUST show the difference and need approval again.
- **FR-031**: A build MUST run in a folder of its own, without Vizier's secrets, without a way to ask questions, and with its output shown live and kept.
- **FR-032**: A failed, cancelled or timed-out build MUST leave the installed version as it was.
- **FR-033**: A plugin MUST be able to offer packages built in advance for each system, which skip the build.
- **FR-034**: The server's configuration MUST be able to forbid builds, so that only plugins that need none can be installed. Builds are allowed by default.

**Requirements of a plugin**

- **FR-035**: A manifest MUST be able to list what the plugin needs on the machine: a name, how to check for it, the versions accepted, whether it is for building or running, whether it is optional, why it is needed, a help link and install instructions for each system.
- **FR-036**: The review MUST show each as found, missing or not yet checked. Before approval Vizier may only look for a program's presence; running it to read its version comes after approval.
- **FR-037**: A missing required item MUST block the install; a missing optional one MUST NOT.
- **FR-038**: Vizier MUST show install instructions and MUST NOT run them.
- **FR-039**: Requirements MUST be checked again when a plugin starts, and a missing one shown as the reason it is unhealthy.

**Plugins that need other plugins**

- **FR-039a**: A manifest MUST be able to list the plugins it needs: the id, the versions accepted, where to get it, why it is needed and whether it is optional.
- **FR-039b**: The review MUST show each as installed, missing or a version that doesn't fit, including what those need in turn. A missing required one MUST block the install until it is installed; a missing optional one MUST NOT.
- **FR-039c**: Vizier MUST offer to fetch a missing one from the source the manifest names. It MUST go through its own review and approval, and never be installed as a part of another's.
- **FR-039d**: An install MUST hold one version of each plugin. Needs that can't be met together, or that form a circle, MUST be refused with the plugins named.
- **FR-039e**: A plugin MUST be able to call the tools of the plugins it declares as needed, by name, under the same rules as any tool it calls (FR-046i to l). It MUST NOT see their settings, secrets or files. Being needed gives a plugin no permission it was not approved for.
- **FR-039f**: Giving, requiring or turning on a plugin's addon for an agent MUST do the same for the addons it needs, after saying so. A needed one that is not set up MUST be named as the reason the other isn't.
- **FR-039g**: Turning off, removing, updating or going back MUST first be checked against the plugins that need it. Those that would break MUST be shown with the agents they serve, and either be turned off in the same step or stop the change.
- **FR-039h**: While a needed plugin is off, stopped or missing, the plugins that need it MUST be shown as waiting for it. Those that need it only optionally go on, and MUST be able to tell that it is missing.
- **FR-039i**: A plugin MUST be able to exist only for others. It is then shown under Plugins with those that need it, not among the addons, and runs for the agents that use those.
- **FR-039j**: Each plugin's page MUST show what it needs and what needs it.

**Running**

- **FR-040**: A plugin MUST run once per machine and be shared by its agents by default, with each request saying which agent it is for and carrying only that agent's settings. A manifest MUST be able to ask for a separate run for each agent.
- **FR-041**: The review MUST say whether a plugin is shared between agents, and that a shared one receives the secrets of every agent that uses it.
- **FR-042**: An MCP server that takes its settings only when it starts MUST be run separately for each distinct set of settings.
- **FR-043**: A plugin's failure MUST NOT stop Vizier, another plugin or an agent, except where a required guard blocks an action.
- **FR-044**: Each plugin MUST show its state, version, recent output and recent failures to administrators, with secrets removed.

**Hooks**

- **FR-045**: Plugins MUST be able to hook: a message received, before a tool call, after a tool call, before a reply is saved or shown, and a handover between contexts. What a script returns to its agent counts as a tool's output.
- **FR-046**: A hook MUST be able to allow, change or deny with a reason, within what its declared permissions allow. A handover can only be observed.
- **FR-046a**: A hook on tool calls MUST name the tools it applies to, or say that it applies to all. The review MUST show them. It is not called for any other tool.
- **FR-046b**: A hook MAY change a tool's input and output, never which tool is called. A changed input MUST be valid for that tool, and be subject to the same permissions, approvals and limits as if the agent had asked for it.
- **FR-046c**: At each point, hooks that change MUST run first and guards last, so that a guard judges what will really run, be read or be sent. Nothing may change it after the guards.
- **FR-046d**: A script MUST be able to ask that hooks leave one call unchanged. Guards apply all the same.
- **FR-046e**: An agent MUST be told, in the description of a tool, that a plugin changes its input or output, in one line the plugin provides.
- **FR-046f**: A person who can see a tool call MUST be able to see that a plugin changed it, which one, and the input as asked and as run.
- **FR-046g**: A hook that changes an output MAY ask to keep the original, for the person and the agent to read. It MUST NOT be kept once any guard has changed or denied that call.
- **FR-046h**: A hook MUST be able to run after its step, without holding it. Such a hook can't change or deny the step.
- **FR-046i**: While it handles a request for an agent, a plugin MUST be able to call that agent's tools and ask a model, if its declared permissions allow it. Tools MUST be declared by name. The review MUST show both, and say that asking a model costs money and sends content to its provider.
- **FR-046j**: A tool a plugin calls MUST run with that agent's and person's rights and never more, go through guards, be recorded, and show in the activity of the turn under the plugin's name.
- **FR-046k**: A plugin's calls MUST NOT start that plugin's own hooks, and a hook started by a plugin's call MUST NOT call tools or models itself.
- **FR-046l**: Plugins MUST NOT start turns, subagents or scripts, or end a turn, from a hook.
- **FR-046m**: What a plugin spends on models MUST be recorded in the agent's usage under the plugin's name. An administrator MUST be able to set a daily limit for each plugin, over all agents. The limit is an amount of money or a number of calls; a model without a known price can only be limited by calls. A plugin that uses a model starts with a limit.
- **FR-046n**: A hook MUST be able to add, apart from the words of a reply, a short **label** for the person and a **note** for the agent. A label sits under the reply and can hold an explanation. A note is read with the agent's next step, or in its next turn if this one has ended; it never starts one. What they say, and whether the person, the agent or both get them, is the plugin author's decision; Vizier takes no side.
- **FR-046o**: Telling the agent something MUST be a declared permission, shown in the review. Labels and notes MUST carry the plugin's name, be kept with the conversation unless it leaves no record, and pass guards. A person who can see the conversation MUST be able to see the notes too.
- **FR-047**: Hooks MUST cover every way work is done: chats, messages to a busy agent, scripts and the calls inside them, background work, subagents, consultations, scheduled tasks, triggers, live voice, reflections and dreams.
- **FR-048**: A denied tool call MUST NOT end the turn. A denied message MUST NOT reach the model, and its sender is told why.
- **FR-049**: What a hook changed or denied before a reply is saved MUST NOT be stored, streamed or sent in its original form. While such a hook applies, a reply is shown only once the hook has passed it.
- **FR-050**: Each hook MUST have a time limit and say what happens when it fails: go on or deny. For a required plugin's guard the answer MUST be deny.
- **FR-051**: A hook applies only to agents that have its plugin. Administrators MUST be able to see the order of all hooks, and change it among those that change things and among guards.
- **FR-052**: A hook's change or denial MUST be recorded with the plugin, the agent, the point and the reason, without the content. When a hook changes an output, its size before and after is recorded, so that its effect can be shown. When it changes an input, the output it avoided is unknown, and no saving is claimed.
- **FR-053**: Conversations that leave no record MUST still go through hooks, and their records MUST NOT be kept.

**Channels**

- **FR-054**: A plugin MUST be able to add a chat platform: receive messages and attachments, send and split replies, show that the agent is working, and report its health.
- **FR-055**: Plugin channels MUST follow the rules of built-in ones: one connection per platform per agent, a credential used once, one reader for each connection across machines, restart with growing pauses.
- **FR-056**: Who a sender is MUST be decided by Vizier from a proven account link. A plugin gives only the platform's own id and names.

**WebUI**

- **FR-057**: A plugin MUST be able to give a look: colors for light and dark, fonts, corner radius, density, logo, app name and sign-in background, as data without code.
- **FR-058**: A plugin MUST be able to add pages to the rail, an agent's tabs, Settings, Home, a side panel in chat, and a view for the result of its own tools.
- **FR-059**: A plugin MUST be able to add floating widgets anywhere on the screen, with a starting corner and distance, a size, the screens they show on, a collapsed form and what to do on a phone.
- **FR-060**: A plugin MUST be able to add visual overlays that never receive input.
- **FR-061**: A plugin MUST be able to add actions to messages, the composer and search. Vizier draws them, and pressing one calls the plugin.
- **FR-062**: Plugin pages, widgets and overlays MUST be isolated from Vizier's own page and from each other. They MUST NOT be able to read or change it, act as the signed-in person beyond their declared abilities, or obtain that person's credentials.
- **FR-063**: The abilities a page can declare MUST be: read which agent and conversation is open, read that conversation, call its own plugin, open a screen, show a notice, and suggest a message the person sends.
- **FR-064**: Widgets and overlays MUST stay below dialogs, menus, notices and approvals, and MUST NOT appear on sign-in, permission, approval or plugin review screens. A look may brand sign-in, but MUST NOT change how permission, approval and review screens read.
- **FR-065**: A person MUST be able to move and collapse every widget, by keyboard too, and hide every widget that is not required. Vizier remembers it for each person.
- **FR-066**: An administrator MUST be able to make a look the default or lock it. A person's own light or dark choice, text size and reduced motion MUST always be respected.
- **FR-067**: Plugins MUST NOT replace built-in screens or add code or styles to Vizier's own page.
- **FR-068**: WebUI contributions MUST work the same in the browser and the desktop app, and show only to people who may use what they refer to.

**Updates, removal and record**

- **FR-069**: The review of an update MUST show what changed in permissions, requirements, needed plugins, commands, scripts and contributions.
- **FR-070**: At least the previous version MUST be kept ready to go back to.
- **FR-071**: Turning off or removing a plugin that is in use MUST first say how many agents it affects. If a policy requires it, that policy MUST be lifted in the same step, after the administrator confirms it.
- **FR-072**: Removing MUST delete the plugin's own folders, and say that files it made elsewhere stay. Agents' settings for it MUST be kept until an administrator deletes them.
- **FR-073**: Every install, update, removal, turn on or off and policy change MUST be recorded with who, what and when. For settings only names are recorded, never values.
- **FR-074**: There MUST be a way to turn off a plugin from the server's command line that works when the WebUI does not, and a way to start Vizier with every plugin off. With plugins off, work for agents that need a required guard MUST NOT run.

**Documentation**

- **FR-075**: There MUST be a guide for administrators, a guide for authors with a complete reference of the manifest and every message, and a working example for each kind of contribution.

### Key Entities

- **Plugin**: a package installed for the whole install: its id, source, fixed version, state and granted permissions.
- **Plugin version**: one prepared copy of a plugin: its manifest, contents, fingerprint and build output. One is in use; the previous one is kept.
- **Manifest**: what the author says about the plugin: description, requirements, build, how it runs, permissions, settings and contributions.
- **Requirement**: something the machine must have for a plugin to build or run.
- **Needed plugin**: another plugin one builds on, with the versions accepted, a source and a reason.
- **Label and note**: what a hook adds beside a reply: a label for the person, a note for the agent.
- **Contribution**: one thing a plugin adds, with an id unique within the plugin.
- **Policy**: for one addon or global MCP server, and either all agents or chosen ones: its availability and, for an addon, the default or locked value of each setting.
- **Hook event**: a record that a hook changed or denied something, or failed.
- **Widget placement**: where one person keeps one widget, and whether it is collapsed or hidden.
- **Install change**: a record of one change to a plugin or a policy.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An administrator gives 50 agents a working search addon with one shared key in under 2 minutes, and no owner enters anything.
- **SC-002**: No page, response, error, log, record or export shows a shared secret to anyone, and no owner can cause it to be sent to an address of their choosing.
- **SC-003**: Every way to remove, turn off or change a required addon, or disconnect a required global server, is covered by a check that it is refused.
- **SC-004**: From a Git URL to a tool an agent can call takes under 5 minutes of a person's time for a plugin whose requirements are met.
- **SC-005**: In every install and update, nothing from a plugin runs before approval.
- **SC-006**: A person who has not seen the plugin before can say, from the review alone, what it adds, what it can reach and what they must install.
- **SC-007**: For every kind of work listed in FR-047, a required guard sees 100% of the messages, tool calls and replies it covers, and none passes while the guard is stopped.
- **SC-007a**: In every case where one plugin rewrites a call and another guards it, the guard has judged exactly what ran.
- **SC-007b**: Every model call a plugin makes is found in usage under its name, and none is made after its limit is reached.
- **SC-007c**: No plugin is ever installed without an approval of its own, however it was asked for, and no change to one breaks another without having named it first.
- **SC-008**: An install with no plugins starts and answers as fast as before. A hook adds no more than 50 milliseconds of Vizier's own time to a step.
- **SC-009**: A failed update leaves the earlier version working every time, and going back takes under 30 seconds.
- **SC-010**: An author who has never seen Vizier's code makes a working plugin with one tool in under 30 minutes from the guide.
- **SC-011**: A plugin that crashes, freezes or floods its output never makes Vizier or another plugin unavailable.
- **SC-012**: Every widget can be moved, collapsed and, unless required, hidden with the keyboard alone, and none ever covers an approval.
- **SC-013**: An install upgraded to this version behaves as before until an administrator sets a policy or installs a plugin.

## Assumptions

- This is one spec and one pull request by decision, built in this order: policy (stories 1 and 2), packages and tools (3, 4, 8, 9), hooks (5 and 10, then 11), plugins that need others (12), WebUI (6), channels (7). All of it is released together.
- A person who may install plugins is trusted with the server, as one who may add a local global MCP server is today. Reviews inform that person; they don't contain a hostile plugin.
- Sharing one run between agents departs from the rule that MCP connections belong to one agent. It is limited to plugins, whose administrator accepts it at review.
- Few plugins need others, and chains are short. No tool to solve versions is made: what doesn't fit is named, and a person decides.
- Embedded scripts support only a part of Python and no outside packages. They suit short tools and hooks.
- Agents call tools from scripts, so shortening one tool's output saves tokens only for what the script passes on. A plugin that wants to save on everything hooks what the script returns.
- Global secrets, extended so that policies can refer to them, are the one place shared credentials are kept.
- People see the word *Connections* for addons and channels from plugins, as for built-in ones, and *Plugins* for the packages.
- The desktop app can install plugins for the Vizier it hosts, with the same rules. Connected to a server, it shows that server's.
- Every new screen is shown as a mockup and reviewed before it is built. The one for this version is [mockup.html](mockup.html).
- A reply waits until the hooks on it have answered. It isn't shown first and taken back.
- Channels and an agent's own MCP servers can't be required: each belongs to one agent and holds its own sign-in. Addons and global MCP servers can.
- What agents set up for a plugin stays when the plugin is removed, and is there again if it is installed again.

**Not in this version**

- A marketplace, ratings, publisher verification or signatures. The manifest's description and requirements are made so that one can use them later.
- Two versions of one plugin at the same time, even when two plugins ask for different ones.
- Sandboxing local programs or builds.
- Installing system software, or updating plugins automatically.
- Plugins installed by one person or for one agent only.
- Replacing built-in screens, or attaching a widget to a built-in element.
- Plugins that add model providers, storage or sign-in methods.
