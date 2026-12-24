# Feature Specification: Export and import, item by item

**Feature Branch**: `093-export-import-polish`

**Created**: 2026-12-25

**Status**: Draft

**Input**: User description: "Refine the flow of export and import. 1. The user should be able to select each connection, schedule and trigger they wish to export. 2. Connection settings can be included in the `.vz` file but not in the Vizierfile. 3. On importing a `.vz` or Vizierfile there is no indicator of the upload progress." Refined in discussion: a page of its own instead of a popup, split into steps so no page scrolls far; the file type follows from the choices; connections split into channels, addons and MCP servers; lists that stay usable with many items; the same look as the app's other pages; Export in the agent's menu, above Config.

## Overview

An agent can already be exported to a file and imported again ([spec 087](../087-agent-export-import/spec.md)). Three things get in the way:

- Connections always all go, and schedules and triggers go all or not at all. Someone sharing an agent can't leave out one private channel or bring only the one schedule that matters.
- Both kinds of file carry the settings of every connection. A Vizierfile is meant to be read, changed and passed around, so it shouldn't describe how someone's connections are set up.
- After a file is picked for import, nothing on screen moves until it has been sent and checked. With a large file that looks broken.

This feature gives export a page of its own, with a few short steps, where each connection, schedule and trigger can be picked. Import becomes a page that opens at once, shows how far the file has got, and then asks only for what is missing.

The look of export is in the [export mockup](mockup/export.html). The [import mockup](mockup/import-draft.html) is an early draft: its flow holds, but its look follows the export page, and it has yet to be reviewed.

### Terms

- **Connection**: a channel, an addon or an MCP server the agent uses.
- **Ordinary settings**: what a person filled in to set up a connection, other than keys, tokens, passwords and other secret values.
- **Vizierfile**: the readable text file that holds the agent's definition only.
- **`.vz` file**: the archive that holds a Vizierfile plus memories, files and other chosen parts.
- **Item**: one connection, schedule or trigger.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Pick exactly what to export (Priority: P1)

A person opens Export for an agent. A page opens with four steps: **Memory and files**, **Connections**, **Automation** and **Review**. They include or leave out each part, connection, schedule and trigger, look over the result in Review, and press Export.

**Why this priority**: This is the main request. Without it a person must share everything or edit the file by hand.

**Independent Test**: Export an agent with several connections, schedules and triggers, picking some of each. Open the file: it holds the picked items and no trace of the others.

**Acceptance Scenarios**:

1. **Given** an agent with three connections, **When** the person leaves one out and exports, **Then** the file names the other two and doesn't mention the third.
2. **Given** an agent with five schedules and two triggers, **When** the person includes two schedules and one trigger, **Then** the file holds only those three, each with the on or off it had.
3. **Given** the page has just opened, **When** the person changes nothing, **Then** memories, learning journal, artifacts, every connection and "Include their settings" are included, and chat history, schedules and triggers are not.
4. **Given** any step, **When** the person presses another step or Continue, **Then** that step opens and every earlier choice is kept.
5. **Given** the Review step, **When** the person presses a row, **Then** the step where that choice is made opens.
6. **Given** an agent with no triggers, **When** the Automation step opens, **Then** there is no Triggers section.

---

### User Story 2 - See how far an import has got (Priority: P1)

A person picks a file to import. The import page opens at once and shows the file's name, a bar, the percentage and how much has been sent. When the file has arrived it says it is being checked, then moves on by itself.

**Why this priority**: Today a large import looks frozen, and people press again or give up.

**Independent Test**: Import a 90 MB file over a slow connection and watch the page from the moment the file is picked until the next step opens.

**Acceptance Scenarios**:

1. **Given** a large file, **When** the person picks it, **Then** the import page opens straight away with the file's name and a bar that moves as the file is sent.
2. **Given** the whole file has been sent, **When** it is being checked, **Then** the page says "Checking the file…" instead of staying at 100%.
3. **Given** the file can't be read, **When** the check ends, **Then** the page says why, says nothing was changed, and lets the person pick another file.
4. **Given** the file is still being sent, **When** the person cancels, **Then** sending stops and nothing is kept.
5. **Given** the connection drops while sending, **When** sending fails, **Then** the page says so and offers to try again with the same file.
6. **Given** the person presses Create agent, **When** the file has to be sent again, **Then** the page shows the same progress, followed by "Creating…".

---

### User Story 3 - Keep connection settings out of the Vizierfile (Priority: P1)

A person exporting for their own use keeps "Include their settings" on, and the `.vz` file brings each connection's ordinary settings. A person sharing a Vizierfile shares only which connections the agent uses.

**Why this priority**: It decides what information leaves the install, so it must be right before anything else is built on it.

**Independent Test**: Export the same agent as a `.vz` file with settings, a `.vz` file without settings, and a Vizierfile. Search all three for the connections' settings and keys.

**Acceptance Scenarios**:

1. **Given** "Include their settings" is on, **When** the agent is exported, **Then** the `.vz` file holds the ordinary settings of the included connections, and no key.
2. **Given** the choices lead to a Vizierfile, **When** it is opened, **Then** each connection shows only its name and kind.
3. **Given** memories are included and "Include their settings" is off, **When** the agent is exported, **Then** the `.vz` file holds only the name and kind of each connection.
4. **Given** any choice, **When** the agent is exported, **Then** the file holds no key, token, password or secret value.

---

### User Story 4 - Know which file will be saved, without being asked (Priority: P2)

The person never chooses between a `.vz` file and a Vizierfile. The bar at the bottom always says which file the current choices will save and about how large it is.

**Why this priority**: Asking people to know the difference between two file types is a needless question.

**Independent Test**: Change choices one at a time and compare the bar with the file that is saved.

**Acceptance Scenarios**:

1. **Given** the default choices, **When** the page opens, **Then** the bar names a `.vz` file and its approximate size.
2. **Given** memories, journal, artifacts, chat history and "Include their settings" are all off, **When** the person looks at the bar, **Then** it names a Vizierfile.
3. **Given** a Vizierfile would be saved, **When** the person includes another schedule, **Then** it is still a Vizierfile.

---

### User Story 5 - Work with an agent that has a lot (Priority: P2)

An agent has 64 schedules. The Automation step shows them as one row with the count, a few names and how many are included. Pressing it opens a page with all of them, a search, and one switch to include them all.

**Why this priority**: The number of addons, schedules and triggers will grow, and a step must stay short whatever the agent has.

**Independent Test**: Open Export for an agent with 64 schedules, include only those matching a search, and check the file.

**Acceptance Scenarios**:

1. **Given** a group with more than 12 items, **When** its step opens, **Then** the group is one row such as "64 schedules · Morning brief, Standup notes · 2 included".
2. **Given** that row is pressed, **When** the list opens, **Then** it has a way back, a search, "Include all 64", and pages of 25.
3. **Given** a search that matches 9 schedules, **When** the person uses "Include all", **Then** only those 9 change.
4. **Given** the person goes back, **When** the step shows again, **Then** the row has the new count.

---

### User Story 6 - Get only the questions that matter on import (Priority: P2)

After the file is checked, the import page takes the person through choosing what to bring, setting up what is missing, and reviewing the agent before it is created.

**Why this priority**: A Vizierfile no longer brings connection settings, so import has to ask for them clearly.

**Independent Test**: Import a `.vz` file with settings and a Vizierfile of the same agent, and compare what Set up asks for.

**Acceptance Scenarios**:

1. **Given** a checked file, **When** Choose opens, **Then** it lists what the file holds, and each connection, schedule and trigger can be left out.
2. **Given** a connection whose settings are in the file, **When** Set up opens, **Then** only its key is asked for.
3. **Given** a connection from a Vizierfile, **When** Set up opens, **Then** every field that connection needs is asked for.
4. **Given** nothing is missing, **When** the person continues from Choose, **Then** Set up is skipped.
5. **Given** a connection was left out in Choose, **When** Set up opens, **Then** nothing is asked for it.
6. **Given** something needed is still missing, **When** the person tries to create the agent, **Then** no agent is created and the page shows what is missing.

---

### User Story 7 - Reach Export from the agent's menu (Priority: P3)

A person opens an agent's menu and presses **Export**, just above Config.

**Why this priority**: It saves a detour through Config, which still works.

**Independent Test**: Open the menu as someone who may export the agent and as someone who may not.

**Acceptance Scenarios**:

1. **Given** a person who may export the agent, **When** they open the menu on the agent's card or on its tile in the rail, **Then** Export is directly above Config and opens the export page.
2. **Given** a person who may not export the agent, **When** they open either menu, **Then** Export isn't there.
3. **Given** the Config page, **When** the person presses its Export button, **Then** the same export page opens.

### Edge Cases

- **Nothing optional is included**: Export still works and saves a Vizierfile with the agent's definition.
- **No connection is included**: "Include their settings" has nothing to act on, so it is off, can't be changed, and doesn't make the file a `.vz`.
- **A picked item is deleted before Export is pressed**: the export is refused, says which item is gone, and the page refreshes its list. It never saves a file that quietly lacks something the person picked.
- **A new item appears while the page is open**: it isn't added to the export without the person seeing it.
- **Two items have the same name**: each has its own row, with enough detail to tell them apart, and picking one doesn't affect the other.
- **The person leaves while the file is being put together**: the export continues, and the file is delivered when ready, as today.
- **The export fails**: the page stays open with every choice kept, says why, and lets the person try again.
- **The link to the export page is opened by someone who may not export**: nothing about the agent's items is shown, and they are told they can't export it.
- **MCP servers that belong to the install**: they are never listed or exported, as today.
- **An older file**: a Vizierfile that already holds connection settings still imports, with those settings filled in.
- **A file from this version on an older Vizier**: it still opens there; connections without settings show as needing set-up.
- **A very small file**: the progress may pass too quickly to read; the page must not flash or wait on purpose.
- **Progress can't be measured**: the bar shows activity and the file's size, without a made-up percentage.
- **The person leaves the import page before creating**: nothing is kept, after the usual question if they have made changes.

## Requirements *(mandatory)*

### Functional Requirements

**Choosing what to export**

- **FR-001**: Export MUST be a page of its own for each agent, with the same layout, headings, rows and switches as the app's other pages.
- **FR-002**: The page MUST have four steps, in this order: Memory and files, Connections, Automation, Review. A person MUST be able to open any step at any time and to go forward and back in order, and choices MUST be kept between steps.
- **FR-003**: Memory and files MUST offer memories, learning journal, artifacts and chat history, each with its count.
- **FR-004**: Connections MUST list the agent's connections under Channels, Addons and MCP servers, and each connection MUST be includable by itself.
- **FR-005**: Automation MUST list schedules and triggers separately, and each MUST be includable by itself. It MUST say that each stays on or off as it is and that webhooks get a new address on import.
- **FR-006**: The page MUST open with memories, learning journal, artifacts, every connection and "Include their settings" included, and with chat history, schedules and triggers not included.
- **FR-007**: A section with no items MUST NOT be shown. A step with nothing to choose MUST say so in one line.
- **FR-008**: A group with more than 12 items MUST be shown as one row with its count, a few names and how many are included. The row MUST open the full list.
- **FR-009**: The full list MUST have a way back, a search, 25 items to a page, and one control that includes or leaves out all items, or all matching items while searching.
- **FR-010**: Review MUST list every choice with its count, and each row MUST lead to the step where it is made.
- **FR-011**: The exported file MUST hold exactly the items picked. If a picked item no longer exists, the export MUST be refused and name it.

**What the file holds**

- **FR-012**: No exported file MUST ever hold a key, token, password or other secret value, whatever is chosen.
- **FR-013**: A Vizierfile exported by itself MUST hold only the name and kind of each included connection.
- **FR-014**: A `.vz` file MUST hold the ordinary settings of the included connections when "Include their settings" is on, and only their name and kind when it is off. The page MUST say that keys never leave the install.
- **FR-015**: The person MUST NOT be asked for a file type. The file MUST be a `.vz` when any of memories, learning journal, artifacts, chat history or connection settings is included, and a Vizierfile otherwise.
- **FR-016**: Every step MUST show the name and approximate size of the file that will be saved, kept up to date as choices change.

**Exporting**

- **FR-017**: While the file is being put together, the page MUST show that it is working and MUST NOT let Export be pressed again.
- **FR-018**: The agent's card menu and its menu in the rail MUST have Export directly above Config, shown only to people who may export that agent. Config's Export button MUST open the same page.
- **FR-019**: Who may export an agent, and who may include its chat history, MUST stay as they are today, and MUST be enforced for the page's lists as well as for the export itself.

**Import progress**

- **FR-020**: The import page MUST open as soon as a file is picked, before the file is sent or checked.
- **FR-021**: While the file is sent, the page MUST show its name, a bar, the percentage, and the amount sent out of the total. Where the amount sent can't be known, it MUST show activity and the total size instead.
- **FR-022**: Checking the file MUST be shown as its own stage after sending, and the page MUST move on by itself when the check passes.
- **FR-023**: A file that can't be sent or read MUST leave the person on the page with the reason, a statement that nothing was changed, and a way to try again or pick another file.
- **FR-024**: A person MUST be able to cancel while the file is being sent.
- **FR-025**: Creating the agent MUST show the same progress if the file is sent again, and then that the agent is being created.

**Import steps**

- **FR-026**: Import MUST go through Upload, Choose, Set up and Review, using the same step pattern as export. A step MUST NOT open before what it depends on is done.
- **FR-027**: Choose MUST let the person leave out any part, connection, schedule or trigger in the file, and MUST show long groups as export does.
- **FR-028**: Set up MUST list only what still needs something from the person: a model that isn't connected, a connection's missing key or fields, or a secret's value. It MUST be skipped when nothing is needed.
- **FR-029**: When a connection's settings aren't in the file, Set up MUST ask for every field that connection needs, and the agent MUST NOT be created while a needed one is empty.
- **FR-030**: Review MUST show the agent's settings filled in from the file and ready to change, with the same fields and rules as creating an agent.
- **FR-031**: Files exported by earlier versions MUST still import, including Vizierfiles that hold connection settings.

**Accessibility**

- **FR-032**: Every step, switch, list and search MUST work with the keyboard alone, and progress, completion and errors MUST be announced to screen readers.

### What this replaces in spec 087

| Requirement in 087 | Now |
|---|---|
| FR-004: a connection always carries its ordinary settings | FR-013, FR-014 |
| FR-007: Export is a section in Config only | FR-018 adds the menus; the button stays |
| FR-008, FR-010: the Export dialog | FR-001 to FR-011, FR-015 to FR-017 |
| FR-013, SC-006: the file is checked before any page opens | FR-020 to FR-023 |
| FR-015, FR-016: import is one page | FR-026 to FR-030 |

Everything else in 087 stands, including who may export, that an import is all or nothing, and what a role can't give being left out.

### Key Entities

- **Export choice**: what the person picked for one export: the parts, whether settings are included, and each connection, schedule and trigger. It isn't saved for next time.
- **Exportable item**: one connection, schedule or trigger, with its name, its kind, a detail to tell it apart, and whether it is on.
- **Connection requirement**: a connection named in a file, with its kind and, only in a `.vz` file, its ordinary settings.
- **Import in progress**: the picked file, its stage (sending, checking, ready, creating, failed), and the person's choices and answers. Forgotten when they leave.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every combination of picked items tested, the file holds 100% of the picked items and none of the others.
- **SC-002**: 0 secret values appear in any exported file, and 0 ordinary connection settings appear in any Vizierfile exported by itself, checked over every kind of connection.
- **SC-003**: The import page is visible within 1 second of a file being picked, whatever the file's size.
- **SC-004**: While a file is being sent and its progress can be measured, the amount shown is never more than 2 seconds out of date.
- **SC-005**: With 100 connections, 100 schedules and 100 triggers, no export step is longer than two screens on a 1280 × 800 window.
- **SC-006**: A person can find and include one schedule out of 100 in under 20 seconds.
- **SC-007**: A person can export with the default choices in no more than 5 presses, starting from the agent's menu.
- **SC-008**: The file named on the page matches the type of the file saved in 100% of exports.
- **SC-009**: 100% of files exported by earlier versions that import today still import.

## Assumptions

- "Settings only, no keys" is settled: encrypted or optional keys in a file are out of scope.
- Import's steps were proposed and shown but not yet confirmed. They need a mockup in the export page's look, reviewed before they are built.
- Import can also leave out single items, to match export; the original request asked for this on export only.
- The desktop app may show activity and the file's size instead of a percentage in this version. The web shows the percentage.
- The command line keeps its present choices: every connection, and all or none of the schedules and triggers. It follows the same rules for what each file holds. Picking single items there can come later.
- The approximate size may differ from the final size, because the file is compressed.
- Exporting several agents at once, remembering choices between exports, and importing into an existing agent are out of scope.
