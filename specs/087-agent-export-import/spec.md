# Feature Specification: Export and Import Agents

**Feature Branch**: `087-agent-export-import`

**Created**: 2026-12-19

**Status**: Draft

**Changed since**: [093](../093-export-import-polish/spec.md) replaces the Export dialog and the import form with pages of their own, lets each connection, schedule and trigger be picked, and leaves connection settings out of a Vizierfile.

**Input**: User description: "write the spec, i like some idea of the mockup but refine the mockup don't improvise the flow, make it seamless and behave like existing ui and flow". The feature was settled beforehand in discussion: an agent can be saved to a file and brought into another Vizier with the same character, as a lean **Vizierfile** or a **`.vz`** archive. What the receiving install has to provide (integrations, secrets, a model) travels as **requirements**, never as values.

## Clarifications

### Session 2026-12-19

- Q: While an imported agent is being created, what does the rail show? → A: The usual "starting" tile every new agent gets; it goes if the import fails, and the agent appears only once it has started.
- Q: Who can export an agent in the WebUI? → A: Its owner, and people whose role lets them manage every agent. Nobody it is shared with can, at any access level, and seeing every agent's settings isn't enough. Chat history also needs the role permission to share conversations. No other role limit applies to exporting, since keys and values never travel.

## Context

Vizier is meant to let a person move an agent between installs and get the same agent on the other side: a laptop to a server, one person's Vizier to a colleague's, or a copy kept as a backup. Today there is no way to do that. An agent's settings, memory, journal and files live in one install's storage, and the only way to get "the same agent" elsewhere is to create it again by hand.

This feature adds:

1. **Export**: save an agent to a file, choosing what goes with it.
2. **Import**: create a new agent from such a file, in the same flow that creates any agent, filling in what this install has to provide.

Words used here:

- **Vizierfile**: a small text file describing an agent: its settings, prompt, skills, functions, schedules and triggers, and what it needs. No memories, no files, no keys.
- **`.vz` file**: an archive holding a Vizierfile plus any of the **parts** the person chose: memories, learning journal, artifacts, chat history. A Vizierfile on its own is read like a `.vz` with no parts.
- **Requirement**: something the agent uses that the receiving install must provide: a model, an integration (an addon, a channel, an MCP server), or a secret. The file names it and says what it is for; it never carries the key, token or value.
- **Custom**: the existing "every setting" page for creating an agent (spec 080). Import uses it.

Per the constitution this was mocked up before this spec: [`design/mockups/agent-export-import.html`](../../design/mockups/agent-export-import.html) shows every screen and state, in light and dark. Where this text and the mockup disagree, this text wins.

**Behaves like what exists.** Import is not a new kind of screen. It is a third choice in the rail's existing "+" dialog, and it opens Custom filled in from the file. Validation, the Create bar, the starting tile on the rail, the "is ready" message, a refusal and leaving unsaved all work as they do for any new agent. Export is a section on the agent's Config page that opens a dialog, the way "Clean up now…" works on Cleanup.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Export an agent to a file (Priority: P1)

A person opens their agent's Config, presses Export…, keeps memories and artifacts switched on, and saves `pele.vz`.

**Why this priority**: Nothing can be imported until something can be exported, and a file of one's own agent is already useful as a backup.

**Independent Test**: Export an agent with memories, a journal, artifacts, an addon with a key and a secret. Open the file and check that the parts are there and that no key, token or secret value appears anywhere in it.

**Acceptance Scenarios**:

1. **Given** the agent's owner, or a person whose role lets them manage every agent, **When** they open its Config, **Then** an Export section above Delete offers "Export…".
2. **Given** a person the agent is shared with, at any access level, **When** they look for Export, **Then** there is none: they can't open the agent's Config, and nothing else offers it.
3. **Given** a person whose role lets them see every agent's settings but not change them, **When** they open its Config, **Then** it has no Export section.
4. **Given** Export… is pressed, **When** the dialog opens, **Then** it says in one line what always goes (settings, prompt, skills, functions, and the names of the integrations and secrets the agent needs), and lists Memories, Learning journal, Artifacts, Chat history, Schedules and Triggers, each with a switch and a count.
5. **Given** the dialog opens, **Then** Memories, Learning journal and Artifacts are on, and Chat history, Schedules and Triggers are off.
6. **Given** Chat history is switched on, **When** other people have written to the agent, **Then** a line says how many people's words go with it and that anyone with the file can read them.
7. **Given** every part is off, **When** they look at the last line, **Then** it says a Vizierfile of a few kilobytes will be saved. With any part on, it names the `.vz` file and its approximate size.
8. **Given** they press Export, **When** the file takes a while to put together, **Then** the dialog says what it is packing and can be closed; the download starts when the file is ready. In the desktop app the system's save dialog asks where to put it.
9. **Given** any export, **When** the file is read, **Then** it contains no key, token, password or secret value, and no owner, sharing or account of the install it came from.
10. **Given** an owner whose role doesn't let them share conversations, **When** the dialog opens, **Then** Chat history is off, can't be switched on, and says why. Every other part works as usual, even if their role lacks secrets, integrations, functions or shell.

---

### User Story 2 - Import an agent from the rail's + (Priority: P1)

A person presses + on the rail, chooses Import agent, picks `pele.vz`, and lands on the New agent page with everything filled in. They connect what is missing, press Create agent, and Pele's chat opens once it is ready.

**Why this priority**: It is the other half of the promise, and the reason to export at all.

**Independent Test**: On a second install, import a file exported in story 1. Fill in what is asked, create the agent, and check that it has the same name, prompt, model choice, abilities, addons, memories, journal and artifacts, and that it answers in its chat.

**Acceptance Scenarios**:

1. **Given** a person who may create agents, **When** they press + on the rail, **Then** the dialog offers New agent, Import agent ("From a file exported from Vizier") and New app, in that order. A person who may not create agents sees no Import agent.
2. **Given** Import agent is chosen, **When** the system's file picker opens, **Then** it offers `.vz` files and Vizierfiles.
3. **Given** a file is chosen, **When** it can be read, **Then** the New agent page (Custom) opens with the title "Import ‹name›", every section filled in from the file, and a "From the file" section first.
4. **Given** a file that can't be read (damaged, changed by hand, not a Vizier file, or a format this version doesn't know), **When** it is chosen, **Then** no page opens, a message says why and that nothing was changed, and the person stays where they were.
5. **Given** the import page, **Then** it has the same sections, words and fields as Custom, in the same order, and the same Cancel and Create agent bar. "Use Guided instead" isn't offered.
6. **Given** the page is filled in, **When** they press Create agent, **Then** it is created the way any new agent is: the rail shows it as starting, and when it has started the person is told it is ready and its chat opens (if they are still on the page).
7. **Given** they change something and try to leave, **When** they go elsewhere, close or reload, **Then** they are asked "Discard this import?" first, as Custom asks today.

---

### User Story 3 - Provide what the agent needs (Priority: P1)

The file says Pele uses Brave Search, a Discord bot, a github MCP server, a secret named `OPENWEATHER_KEY`, and a model from a provider this install hasn't connected. Each shows where it belongs on the page with what is missing, and the person fills each in through the form they already know.

**Why this priority**: Keys never travel, so without this step no imported agent with an integration could work.

**Independent Test**: Import a file whose agent has one of each kind of requirement. Press Create agent before filling anything in and check that it is refused, pointing at each. Fill each in, create, and check the integrations work and the secret is set.

**Acceptance Scenarios**:

1. **Given** the file names addons, **When** the page opens, **Then** they are in the Addons section as Custom shows them. One whose settings need a key says "Needs its API key" and its button opens the same set-up form as Add addon, with every setting from the file already filled in except the key.
2. **Given** the file names channels or MCP servers, **When** the page opens, **Then** a Channels or MCP servers section after Addons lists them in the same way, each needing its token, with the same set-up form.
3. **Given** the file names secrets, **When** the page opens, **Then** a Secrets section lists each by name with what it's for and "Needs a value", and a button to set it.
4. **Given** the file's model is from a provider that isn't connected, **When** the page opens, **Then** the model stays shown, marked as not connected, until another is picked.
5. **Given** something is still needed, **When** they press Create agent, **Then** nothing is created: the page scrolls to the first thing needed and each one says what to do, as Custom does with a missing name or model.
6. **Given** an integration they don't want the agent to have, **When** they open its set-up form, **Then** they can remove it there; the agent is created without it.
7. **Given** everything needed is filled in, **When** they press Create agent, **Then** each integration is created on the new agent with its settings from the file and the key they gave, and each secret is saved with the agent.

---

### User Story 4 - Choose what comes along (Priority: P2)

The person importing doesn't want Pele's chat history, only its memories. They switch Chat history off in "From the file" and create the agent.

**Why this priority**: Useful and expected, but an import that takes everything in the file is already complete.

**Independent Test**: Import a `.vz` with all four parts, switch two off, and check that the new agent has only the other two.

**Acceptance Scenarios**:

1. **Given** a `.vz` file, **When** the page opens, **Then** "From the file" shows the file's name, size, the Vizier version that made it and when, and one row with a switch for each part the file holds, all on.
2. **Given** a Vizierfile, **When** the page opens, **Then** "From the file" says the agent starts fresh, with no memories, journal or files, and has no switches.
3. **Given** a file made by a newer Vizier in a format this version reads, **When** the page opens, **Then** a note says so and that settings this version doesn't know are left out.
4. **Given** memories are imported, **When** the agent starts, **Then** it has every memory document from the file, including the one that says who it is, and links between memories and to its artifacts work.
5. **Given** chat history is imported, **When** the person opens the agent's conversations, **Then** they find the exported conversations, readable by them, with each message's author shown as it was written.

---

### User Story 5 - Schedules and triggers come along (Priority: P2)

Pele had a weekly digest schedule (on) and a webhook trigger (on). The person exported both. After importing, the digest runs on Monday and the trigger has a new address.

**Why this priority**: They're part of what makes an agent "the same agent", but an agent works without them.

**Independent Test**: Export an agent with one schedule on, one off, and one webhook trigger on. Import it and check each keeps its on or off, the webhook has a new address and secret, and results go to the importer.

**Acceptance Scenarios**:

1. **Given** the file has schedules or triggers, **When** the page opens, **Then** a "Schedules and triggers" section lists them, each with a switch showing the on or off it was exported with, which the person may change.
2. **Given** a webhook trigger, **When** it is imported, **Then** it gets a new address and a new secret, and the old address never reaches the new agent.
3. **Given** any imported schedule or trigger, **When** it runs, **Then** its results go to the person who imported the agent.

---

### User Story 6 - The import is all or nothing (Priority: P1)

Pele's key for its model provider is turned down when it starts. The person is back on the import page with the reason and every choice kept. No half-made Pele is left anywhere.

**Why this priority**: The person asked that an agent only appears once it is fully set up and started. A half-imported agent would have to be found and cleaned up by hand.

**Independent Test**: Import with a provider key that will be refused. Check that no agent, memory, file, integration, schedule or trigger is left, that the rail shows no Pele, and that the page comes back as it was with the reason.

**Acceptance Scenarios**:

1. **Given** Create agent is pressed, **When** the import is under way, **Then** the Create button says what it's doing and can't be pressed again.
2. **Given** the import, **When** any part of it fails (a part can't be copied, an integration is refused, the agent can't start), **Then** nothing of it is kept, and the page comes back with "‹name› wasn't imported", the reason, and everything the person had entered.
3. **Given** the import succeeds, **When** the agent is ready, **Then** everything from the file that the person kept is in place before the agent answers its first message or runs its first schedule.
4. **Given** the rail, **When** an import is under way, **Then** it shows the same "starting" tile every new agent shows while it is created. **When** the import fails, **Then** that tile goes and nothing for it stays on the rail. The agent itself appears only once it has started.

---

### User Story 7 - A role that can't give everything (Priority: P2)

Someone whose role can't give agents a shell, functions or public webhooks imports Pele. The page leaves those out, says so once, and the rest imports normally.

**Why this priority**: Without it such a person couldn't import most files at all, but the common case is someone importing their own agent.

**Independent Test**: As a person with the Chat preset role, import a file whose agent has shell access, a function and a webhook trigger. Check the note, that none of the three is on the new agent, and that a secret used only by the function isn't asked for.

**Acceptance Scenarios**:

1. **Given** the file holds something the person's role can't give an agent, **When** the page opens, **Then** one note at the top lists what is left out and why, and those things aren't offered anywhere on the page, as Guided leaves out abilities a person can't give.
2. **Given** a secret or integration used only by something left out, **When** the page opens, **Then** it isn't asked for.
3. **Given** what is left out, **When** the agent is created, **Then** it has none of it, and someone allowed can add it later as they would on any agent.

---

### User Story 8 - Export and import from the command line (Priority: P2)

An administrator moves an agent between two servers with no browser: they export it to a file and import it on the other server, giving the token for its github server on the command line.

**Why this priority**: Servers and backups are a main reason to move agents, and the same rules must hold there.

**Independent Test**: Export an agent with the command, import it on another install with a dry run first, then for real with each requirement given, and check the result matches an import through the WebUI.

**Acceptance Scenarios**:

1. **Given** the command line, **When** an administrator exports an agent naming the parts to include, **Then** they get the same file the dialog would make.
2. **Given** an unpacked folder is asked for, **When** the agent is exported, **Then** it is written as a folder that can be kept under version control and imported as it is.
3. **Given** a dry run, **When** a file is imported, **Then** nothing is created and the command prints what the page would show: what the file holds, each requirement and whether it's met, and what would be left out.
4. **Given** requirements given on the command line (an integration's key, a secret's value or where to read it, a different model), **When** every requirement is met, **Then** the agent is created all or nothing, as in story 6. **When** one isn't, **Then** nothing is created and the command names what is missing.

---

### User Story 9 - Open a `.vz` from the desktop (Priority: P3)

In the desktop app, a person double-clicks `pele.vz` in their file manager and the app opens on the import page.

**Why this priority**: A convenience; the rail's + already does it.

**Independent Test**: With the desktop app installed, open a `.vz` from the system's file manager on each supported operating system and check the import page opens with it.

**Acceptance Scenarios**:

1. **Given** the desktop app is installed, **When** a `.vz` file or a Vizierfile is opened from the system, **Then** the app comes forward on the import page for that file, the same on every operating system.
2. **Given** the person may not create agents, **When** they open a file this way, **Then** they are told so and nothing opens.

---

### Edge Cases

- **The name or ID is taken**: the ID field says so, as Custom does today, and the person changes it. The file's ID is a suggestion, never a reason to overwrite an agent.
- **Several requirements of the same kind**: each is its own row and set-up form; nothing is shared between them.
- **An integration kind this install doesn't have or has turned off**: it is listed under the note at the top as left out, with the reason, like a role limit.
- **An addon whose settings in the file are no longer valid**: its set-up form opens with the file's values and says which is wrong, as it would for any addon.
- **A memory over today's size limit**: it is imported as it is, as an upgrade would keep it; the usual rules apply to the next change.
- **A very large file**: the import page shows the parts' sizes. Importing may take minutes; the Create button says so, and the person may move to another page meanwhile; the rail and the "is ready" message tell them when it's done, as with a model download today.
- **The person leaves the page before pressing Create**: nothing is kept, and the file they picked is forgotten.
- **An export while the agent is in the middle of a reply**: the file holds what was saved up to that moment. Export never pauses or stops the agent.
- **The agent changes while its export is being packed**: the file is consistent as of the moment Export was pressed.
- **Global MCP servers**: they belong to the install, not to the agent, and are never exported. On the receiving install the agent uses whatever global servers that install offers.
- **Two imports of the same file**: they make two separate agents (with different IDs). Nothing ties an imported agent to the file or to the install it came from.
- **A file exported from a newer format**: refused with a message saying to update Vizier (story 2, scenario 4).

## Requirements *(mandatory)*

### Functional Requirements

**The file**

- **FR-001**: An exported agent MUST be one of two forms: a Vizierfile (the agent's definition only) or a `.vz` archive (a Vizierfile plus a manifest and the chosen parts). Every place that imports MUST accept both, and an unpacked `.vz` folder.
- **FR-002**: The Vizierfile MUST be plain text a person can read and change, and MUST hold: a format version, the Vizier version that wrote it, the name, description, face, prompt, model choice and its settings, abilities, tool and learning settings, skills, functions, the requirements, and (when chosen) schedules and triggers with their on or off.
- **FR-003**: The `.vz` manifest MUST hold the format version, the Vizier version that wrote it, when it was written, which parts it holds with their counts, and a checksum for every file in it.
- **FR-004**: Requirements MUST name each model, integration and secret the agent uses, with what it is for and whether it is needed. An integration requirement MUST carry its kind and its non-secret settings.
- **FR-005**: No exported file MUST ever contain a key, token, password, secret value, the owner, sharing, platform links, accounts, usage, run history, or any identifier tied to the install it came from.
- **FR-006**: Memories MUST be stored as one readable document per memory, keeping the address they had, so links between memories and to artifacts by name still work after import.

**Export**

- **FR-007**: The agent's Config page MUST have an Export section above Delete with an "Export…" button. Only people who may change the agent's settings can export it: its owner, and people whose role lets them manage every agent.
- **FR-007a**: People the agent is shared with MUST NOT be able to export it, whatever their access level, and neither may people who can only see every agent's settings. No share grant MUST ever allow exporting.
- **FR-007b**: Exporting MUST NOT need any other role permission (secrets, integrations, functions, shell, public webhooks): only names and definitions travel, never keys or values. Chat history is the one part with its own check (FR-009).
- **FR-008**: The Export dialog MUST list memories, learning journal, artifacts, chat history, schedules and triggers, each with a switch and its count; MUST start with the first three on and the last three off; and MUST say what always goes and which file (and roughly what size) will be saved.
- **FR-009**: Exporting chat history MUST need the same permission as sharing the agent's conversations; without it, the Chat history row is shown off and can't be switched on, and says why.
- **FR-010**: While a `.vz` is being put together the dialog MUST say what it's doing and MAY be closed; the file MUST be delivered when it is ready. The desktop app MUST ask where to save it with the system's dialog.
- **FR-011**: Exporting MUST NOT change, pause or restart the agent.

**Starting an import**

- **FR-012**: The rail's + dialog MUST offer "Import agent" between New agent and New app, to people who may create agents only.
- **FR-013**: Choosing it MUST open the system's file picker for `.vz` files and Vizierfiles. The chosen file MUST be checked (format, checksums) before any page opens; a file that fails MUST produce a message saying why and that nothing changed, and MUST leave the person where they were.
- **FR-014**: A file this version can't read because its format is newer MUST be refused with a message to update Vizier. A file in a known format from a newer Vizier MUST be accepted, with a note that settings this version doesn't know are left out.

**The import page**

- **FR-015**: The import page MUST be the New agent (Custom) page, titled "Import ‹name›", with every existing section filled in from the file, and MUST behave as Custom does: the same fields, words, validation, Cancel and Create agent bar, and the same question before leaving with changes.
- **FR-016**: The page MUST add, only when the file has them: "From the file" first (the file's facts, a version note when needed, and a switch per part); then Channels, MCP servers, Secrets, and Schedules and triggers after Addons.
- **FR-017**: Each integration from the file MUST appear in its section with what it's missing; its button MUST open the same set-up form used to add one today, filled in from the file except for keys, and that form MUST also allow removing it.
- **FR-018**: Each secret MUST appear by name with what it's for; a button MUST let the person set its value.
- **FR-019**: A model whose provider isn't connected MUST stay shown and marked as not connected until another is chosen.
- **FR-020**: Create agent MUST refuse while any needed requirement is unmet, scrolling to the first and marking each with what to do, exactly as Custom refuses a missing name or model. Optional requirements (marked so in the file) MAY be left unset; the agent is then created without them.
- **FR-021**: Anything the person's role can't give an agent MUST be left out, listed once in a note at the top with the reason, and not offered on the page. A requirement used only by something left out MUST not be asked for.
- **FR-022**: Integration kinds turned off on this install or not available in this build MUST be treated as left out, with that reason.

**Creating the imported agent**

- **FR-023**: Creating an imported agent MUST be all or nothing: the agent, the kept parts, its integrations, secrets, schedules and triggers MUST all be in place and the agent MUST have started before it counts as created. If any step fails, nothing of it MUST remain, and the page MUST come back with "‹name› wasn't imported", the reason, and everything as entered.
- **FR-024**: While creating, the Create button MUST say what it is doing and MUST not be pressed again, and the rail MUST show the usual "starting" tile, removed if the import fails. The person MAY leave the page, as with any new agent.
- **FR-025**: When the agent is ready, the person MUST be told, and its chat MUST open if they are still on the page, as for any new agent.
- **FR-026**: An imported agent MUST belong to the person who imported it, shared with nobody. Imported schedules and triggers MUST keep their exported on or off, and their results MUST go to the importer. Webhook triggers MUST get a new address and secret.
- **FR-027**: Imported conversations MUST be readable by the importer, with each message's author shown as it was written; they MUST NOT be attributed to any account on this install.
- **FR-028**: Imported memories, journal entries and artifacts MUST be recorded as imported in the agent's history, so a later look at a memory's versions shows where it came from.

**Command line and server**

- **FR-029**: Administrators MUST be able to export an agent from the command line, choosing parts, to a `.vz` file, a Vizierfile, or an unpacked folder.
- **FR-030**: Administrators MUST be able to import from the command line with a dry run that creates nothing and reports what the page would show, and for real with requirements given as arguments (including a secret read from the environment). An import with an unmet need MUST create nothing and name what is missing.
- **FR-031**: Every way to export or import MUST apply the same permission checks and rules; none may export what Config's Export couldn't, or import what the page couldn't.

**Desktop**

- **FR-032**: The desktop app MUST open `.vz` files and Vizierfiles opened from the system on the import page, the same on every operating system it supports.

### Key Entities

- **Vizierfile**: the readable description of one agent: who it is, how it thinks, what it can do, what it needs, and optionally its schedules and triggers. Holds no install-bound value.
- **Agent archive (`.vz`)**: a Vizierfile, a manifest, and the chosen parts (memories, learning journal, artifacts, chat history), with a checksum per file.
- **Manifest**: format version, writing Vizier version, time written, parts held with counts, checksums.
- **Requirement**: one model, integration (kind plus non-secret settings) or secret the agent uses, with what it is for and whether it is needed. Met on import by the person, never by the file.
- **Part**: one optional body of an agent's state that can travel: memories, learning journal, artifacts, chat history.
- **Import in progress**: a file that was checked and is waiting on the person's choices; it is forgotten if they leave before Create, and becomes an agent only when the whole import succeeds.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can export an agent and import it on another install, filling in its requirements, in under 3 minutes, not counting time spent copying large files.
- **SC-002**: After import, the agent's name, prompt, abilities, addons, memories, journal entries and artifacts match the original exactly (100% of documents and files, byte for byte).
- **SC-003**: 0 keys, tokens, passwords or secret values appear in any exported file, checked over every kind of integration and secret.
- **SC-004**: 0 traces are left behind by a failed import: no agent, memory, file, integration, schedule, trigger or rail tile.
- **SC-005**: A person who has created an agent with Custom before can import one without help on their first try, because every step looks and behaves as it does there.
- **SC-006**: A damaged or unreadable file is refused within 5 seconds of being chosen for files up to 100 MB, before any page opens.
- **SC-007**: An agent exported from one install and imported, re-exported and imported again ends with the same Vizierfile contents apart from the writing version and time.

## Assumptions

- Import always creates a **new** agent. Replacing an existing agent with a file, importing from a web address, a shared catalogue of agents, and an agent exporting itself are later features.
- Secrets never travel, not even encrypted. Encrypted secrets in `.vz` files may come later if asked for.
- Chat history import gives the importer read access to the old conversations; it doesn't re-link people from the old install to accounts on this one.
- The format version and the Vizier version are separate: the format changes only when the file's structure does. Older formats keep being read; refusing them is out of scope until 1.0.0 (#82).
- First run on Home (spec 080) is unchanged; importing as the first agent goes through the rail's + like any other import.
- Dropping a file on a page to import it isn't offered; the rail's + and (on desktop) opening the file are the ways in.
- Per-agent export permission is "may change its settings", the same as Config; no new permission is added.
- The command-line names, flags and the HTTP routes behind the WebUI are settled in planning.
