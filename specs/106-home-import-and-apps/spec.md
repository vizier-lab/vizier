# Feature Specification: Home, Import and Export, and Better Apps

**Feature Branch**: `106-home-import-and-apps`

**Created**: 2027-01-01

**Status**: Draft

**Input**: User description: "New Home, rail + and Import buttons, agent export/import refinement, app export/import, app improvements (version summaries, create from a description, Duplicate, Export first, name and icon with more icons and own picture), and an app-defined left sidebar drawn by Vizier."

**Approved mockup**: [`design/mockups/export-import-refine.html`](../../design/mockups/export-import-refine.html). Screen ids in brackets below, such as [h1], open as `export-import-refine.html#h1`. The mockup decides layout and wording; this document decides behavior. Where they differ, this document wins.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Make Something New, or Bring Something In (Priority: P1)

A person uses the rail to add to their Vizier. **Plus** makes something new: an agent, an app, or an opened project. **Import** brings in a file someone exported: an agent or an app. Import opens the system's file window at once, and the file itself says which of the two it is. Dragging a file over the window points at Import. [r1–r4]

**Why this priority**: Import is hidden today as one choice inside the plus dialog. Every other import story starts from this button.

**Independent Test**: With an exported agent file, press Import on the rail, choose the file and confirm the agent import opens. Repeat by dragging the file onto the window.

**Acceptance Scenarios**:

1. **Given** a person who may create agents, **When** they look at the rail, **Then** two dashed tiles follow the apps: plus, then Import.
2. **Given** the plus dialog is open, **When** they read its choices, **Then** it lists only things made here, and importing is not among them.
3. **Given** they press Import, **When** they choose an agent file, **Then** the agent import opens with that file; **When** they choose an app file, **Then** the app import opens.
4. **Given** they drag a file over the window, **When** it is held, **Then** Import is lit and a card says "Drop to import"; **When** they let go, **Then** the matching import opens.
5. **Given** they choose a file that is neither, **When** it is read, **Then** they are told it is not an agent or app file, and nothing changes.

---

### User Story 2 - Export an Agent in One Press (Priority: P1)

A person exports an agent from a single screen that already shows everything the file will hold. Export is one press. Each line opens its own list for someone who wants to change what goes. Once the file is saved, the page says so. [e1–e5]

**Why this priority**: Today the person walks through four steps to reach a button, and the page looks unchanged after saving.

**Independent Test**: Open Export for an agent, press Export without changing anything, and confirm the saved file imports elsewhere with the same contents the screen listed.

**Acceptance Scenarios**:

1. **Given** an agent, **When** its Export page opens, **Then** it shows what always goes, memory and files, connections and automation, with the file's name and approximate size beside the Export button.
2. **Given** that page, **When** the person opens a line, **Then** its list opens with a way back, and the choices made there show on the first screen.
3. **Given** they press Export, **When** the file is being made, **Then** progress is shown, Export cannot be pressed again, and Cancel stops it.
4. **Given** the file is saved, **When** the page updates, **Then** it names the file and where it went, and says that keys are not in it.
5. **Given** saving fails, **When** the page updates, **Then** it says why, keeps every choice, and offers to try again.

---

### User Story 3 - Import an Agent in Two Steps (Priority: P1)

A person who chose an agent file sees the agent's card while the file is read, then decides what to bring and fills in missing keys in one place, then reviews a short summary and creates the agent. [i0–i3]

**Why this priority**: Choosing and setting up are separate steps today, so people are asked about connections they no longer want, and the last step shows the whole settings form.

**Independent Test**: Import a file whose agent has a connection that needs a key. Switch it off and confirm its question goes. Switch it on, leave the key empty, and confirm Continue points at it.

**Acceptance Scenarios**:

1. **Given** a chosen file, **When** it is being received, **Then** the agent's card and the progress are shown, and the next step opens by itself once the file is checked.
2. **Given** the file cannot be read, **When** reading ends, **Then** the page says so, that nothing was changed, and offers to choose another file.
3. **Given** the "What to bring" step, **When** a connection that lacks a key is on, **Then** its field is directly under it; **When** it is switched off, **Then** the field goes and it no longer counts as missing.
4. **Given** a key is missing, **When** the person presses Continue, **Then** they stay on the step, the first missing field has the focus and says how to go on.
5. **Given** the Review step, **When** they press Create agent, **Then** the agent is created with exactly what the summary lists; **When** they press Edit settings, **Then** the full settings open and their changes come back to the summary.

---

### User Story 4 - A Home That Feels Like a Chat (Priority: P1)

A person opens Vizier and sees a greeting, their agents' faces, and the message box where every chat keeps it. Things that wait for them show as quiet lines, not as a headline. Someone with no agent yet can import one as their first. [h1–h4]

**Why this priority**: Home is the first screen of every visit, and first run has no way to bring in an agent from another install.

**Independent Test**: Open Home with nothing waiting, with two things waiting, and with no agents, on a wide screen and a phone, and compare with the mockup.

**Acceptance Scenarios**:

1. **Given** nothing waits, **When** Home opens, **Then** it shows the greeting, the faces and the message box at the foot, and nothing else in the page.
2. **Given** agents wait for the person, **When** Home opens, **Then** the greeting stays, each waiting agent has an amber dot, and one line each says who, what and what to do.
3. **Given** an agent has failed, **When** Home opens, **Then** its dot is red, and pressing its face opens its chat, which says why.
4. **Given** the person chose an agent, **When** they send a message, **Then** a new conversation with that agent opens with the message sent, and the message box does not change place.
5. **Given** no agent exists and a model provider is connected, **When** Home opens, **Then** Import stands beside Guided and Custom.
6. **Given** a phone, **When** Home opens, **Then** New and Import are the last tiles after the faces.

---

### User Story 5 - Share an App as a File (Priority: P1)

A person exports an app as one file and someone else, or the same person on another computer, imports it. Data stays behind unless the exporter asks for it. The importer sees what the app can do before adding it. [a2–a4]

**Why this priority**: Apps cannot leave the computer they were made on today. Everything else about sharing apps depends on it.

**Independent Test**: Export an app without data, import it under another account, and confirm it opens with empty tables. Repeat with data and confirm the rows and files are there.

**Acceptance Scenarios**:

1. **Given** an app with a saved version, **When** the person chooses Export app, **Then** a small dialog says what goes and what stays, with "Data and files" switched off.
2. **Given** they switch data on, **When** they read the dialog, **Then** it says anyone with the file can read their rows and files, and shows the larger size.
3. **Given** an app file, **When** it is imported, **Then** the page shows its name and icon, its tools, whether data is in it, and a notice to check who gave them the file, before anything of it runs.
4. **Given** that page, **When** the person picks a driver and presses Add app, **Then** a new app at version 1 is on the rail and opens.
5. **Given** the same file is imported twice, **When** both are added, **Then** there are two separate apps, and neither changed an existing one.

---

### User Story 6 - Start an App by Saying What It Should Do (Priority: P2)

A person chooses New app, picks which agent builds it and describes it. The agent starts at once and suggests a name and icon. [a5, a6]

**Why this priority**: Today a name and icon are asked for before the person has said what they want.

**Independent Test**: Create an app from one sentence, without naming it, and confirm it is being built under a fitting name.

**Acceptance Scenarios**:

1. **Given** the person chooses New app, **When** the page opens, **Then** it asks what the app should do, shows the agents who can build it, and has a message box.
2. **Given** they send a description, **When** the app opens, **Then** the description is the first message of its chat and the agent is working on it.
3. **Given** the person has not named the app, **When** the agent suggests a name and icon, **Then** the app takes them.
4. **Given** the person has set the name or icon, **When** the agent suggests another, **Then** what the person set stays.

---

### User Story 7 - Give an App Its Own Face (Priority: P2)

A person chooses an app's icon from a larger, searchable set, or uploads a picture of their own. [a10–a12]

**Why this priority**: Forty icons run out quickly, and apps on the rail look alike.

**Independent Test**: Find an icon by a word that is not its name and save it. Then upload a photo, crop it, and confirm it fills the app's tile on the rail.

**Acceptance Scenarios**:

1. **Given** the app's menu, **When** the person chooses Name and icon, **Then** they can change both in one dialog.
2. **Given** the icons, **When** they search for "recipe", **Then** icons about cooking are found.
3. **Given** they upload a picture, **When** they crop it to a square and save, **Then** it is shown wherever the app's icon was.
4. **Given** an app with a picture, **When** they pick an icon or the first letter, **Then** the picture is let go of.
5. **Given** a file that is not a supported picture, **When** they choose it, **Then** the dialog says which kinds work and keeps the current icon.

---

### User Story 8 - Know What Each Version Changed (Priority: P2)

A person opening an app's versions reads what each one changed, in one line. [a7]

**Why this priority**: The list shows only times today, so choosing an earlier version is a guess.

**Independent Test**: Ask the driver for two changes and confirm the list describes each.

**Acceptance Scenarios**:

1. **Given** the driver saves a version, **When** the person opens Versions, **Then** its line says what changed, with its number and time.
2. **Given** a version saved before this feature, **When** it is listed, **Then** it shows its number and time and no invented text.

---

### User Story 9 - Try Things Without Risk (Priority: P2)

A person duplicates an app to experiment on the copy, and is offered an export before removing an app for good. [a1, a8, a9]

**Why this priority**: Removal cannot be undone, and there is no safe way to try a large change.

**Independent Test**: Duplicate an app with its data, change the copy, and confirm the original is unchanged. Then open Remove, choose Export first, and confirm the app is still there after saving.

**Acceptance Scenarios**:

1. **Given** an app with a saved version, **When** the person duplicates it, **Then** they can set the copy's name and whether data goes along, which is on.
2. **Given** the copy exists, **When** either app changes, **Then** the other does not.
3. **Given** the Remove dialog, **When** they choose Export first, **Then** the export dialog opens with data switched on, and the app is not removed afterwards.

---

### User Story 10 - An App With Its Own Sidebar (Priority: P3)

An app that has several pages or lists puts its navigation in a sidebar like an agent's. The app says what is in it, and Vizier draws it, so the app's window holds only its content. [s1–s3]

**Why this priority**: It makes larger apps practical, but it is the biggest part and every other story works without it.

**Independent Test**: Ask a driver for an app with an overview and categories. Confirm the sidebar lists them, that pressing one changes the page, and that a category added in the page appears without reopening the app.

**Acceptance Scenarios**:

1. **Given** an app that describes a sidebar, **When** it opens, **Then** the sidebar shows the app's name and menu at the top, then what the app described.
2. **Given** the sidebar, **When** the person presses a row, types in its search, changes its context or a filter, or presses its main action, **Then** the app's page is told and shows the result.
3. **Given** the app's data changes, **When** its page describes the sidebar again, **Then** rows, numbers and the current row change in place.
4. **Given** an open sidebar, **When** the person shuts it from the rail, **Then** the page takes its room, the app's menu is in the page's header, and the app opens that way next time.
5. **Given** an app that describes none, **When** it opens, **Then** it looks as it does today.
6. **Given** a phone-sized window, **When** the person presses the menu button, **Then** the app's sidebar is in the drawer above Home and Settings, and choosing a row closes the drawer.

### Edge Cases

**Choosing a file**

- Several files are dropped or chosen at once: none is imported, and the person is told to choose one.
- The person may not create agents: agent files are refused with that reason. Where neither kind may be imported, Import is not shown, and a dragged file lights nothing.
- Apps are not available (a web browser, web access or the server edition): Import takes agent files only and is named for that; an app file is answered with "Apps are part of the desktop app".
- A file was made by a newer Vizier: an agent file follows today's rule; an app file that needs something this version lacks is refused, naming the version.
- The person is in the middle of another import: they are asked before it is replaced.

**App files**

- The file is damaged, was altered, or holds paths or contents an app may not have: it is refused whole and nothing is added.
- The file is over the limits an app has here: it is refused, naming the limit.
- The computer runs out of room part way: nothing is left behind.
- No agent can be the driver: the app can still be added, and its chat asks for a driver, as it does when a driver is deleted.
- A change is staged but not saved when the app is exported or duplicated: only the saved, running version goes.
- An earlier version is running: that version's page goes, with the tables as they are now.
- A test run is on: the real app's data goes, never the test's copy.
- The app is locked: it can be exported and duplicated. The copy, and an imported app, start unlocked.

**Home**

- More than three things wait (two on a phone): the rest are behind "N more".
- One agent only: its face is left out, as today; on a phone New and Import are still shown.
- What waits cannot be loaded: the line that says so today stays.

**New app and icons**

- The chosen agent cannot be reached after the description was sent: the draft stays with the description in its chat and a way to send it again.
- The agent never suggests a name: the draft stays "Untitled app".
- An app names an icon this Vizier does not have: its first letter is shown.

**Sidebar**

- The page has not loaded yet: the last known sidebar is shown and cannot be pressed until the page is ready.
- The page fails or describes something invalid: the app's name and menu stay usable, and the driver is told what was wrong.
- The app describes more than is allowed: what is over the limit is left out, and the driver is told.
- The window is too narrow for the sidebar, the page and the chat: the page keeps its least width, and the sidebar is the first to give way.
- A test run is on: the sidebar belongs to the page being tested.

## Requirements *(mandatory)*

### Functional Requirements

**Rail and import entry**

- **FR-001**: The rail MUST show two separate dashed tiles after the apps: plus (New) and Import, each only to people who may use it.
- **FR-002**: The plus dialog MUST offer only what is made here: a new agent, a new app, and opening a project, each where available. It MUST NOT offer importing.
- **FR-003**: Import MUST open the system's file window directly and decide between agent and app from the file's content, not only its name.
- **FR-004**: A file held over the window MUST light Import. Where a chat or an app takes dropped files itself, today's split between the page and the rail MUST stay.
- **FR-005**: Everywhere in Vizier, importing MUST carry the arrow pointing down and exporting the arrow pointing up. Saving an ordinary file keeps the arrow pointing down.

**Exporting an agent**

- **FR-006**: Export MUST be one screen listing everything the file will hold, with the same starting choices as today, and MUST be possible in one press.
- **FR-007**: Each group MUST open its own list, with today's search and paging for long ones.
- **FR-008**: The screen MUST show distinct working, saved and failed states, and MUST keep every choice through all of them.
- **FR-009**: This feature MUST NOT change what an agent file contains. Files exported before it MUST still import.

**Importing an agent**

- **FR-010**: Import MUST have two steps after the file is read: What to bring, and Review. Receiving the file is a state, not a step.
- **FR-011**: A connection's missing keys MUST be asked for directly under it, only while it is being brought. The same holds for a missing model, secrets and collections the file needs.
- **FR-012**: The page MUST say how many things are left to set up, and Continue MUST lead to the first one missing.
- **FR-013**: Review MUST be a summary whose lines lead back to where each was chosen, with the full settings one press away.
- **FR-014**: The agent's card MUST stay beside both steps where there is room.

**Home**

- **FR-015**: Home MUST show, in this order, the greeting, the agents' faces, what waits, and the message box at the foot in the same place and width as in a chat.
- **FR-016**: What waits MUST be at most three lines (two on a phone), each with the agent, the matter and the action; the rest MUST be one press away.
- **FR-017**: A waiting agent's face MUST have an amber dot and a failed one a red dot, and both MUST be said in words to assistive technology.
- **FR-018**: Home MUST NOT show the line to resume the last conversation, the link to the chosen agent's chat, or a New agent button in the corner.
- **FR-019**: First run MUST offer Import beside Guided and Custom, and importing there MUST end in the new agent's chat.
- **FR-020**: On a phone, New and Import MUST follow the faces, and the list of apps MUST stay.

**Exporting and importing an app**

- **FR-021**: A person MUST be able to export any app that has a saved version to one file ending in `.vzapp`.
- **FR-022**: The file MUST hold the running version: its page and files, tools, tables' structure, name, icon or picture, and description. It MUST hold rows and kept files only if the person switched that on, which MUST be off by default except from Remove.
- **FR-023**: The file MUST NOT hold conversations, the driver, the account, earlier versions, the app's place on the rail, or its lock.
- **FR-024**: Importing MUST show, before any part of the app runs, its name and icon, its tools with their descriptions, whether data is in it, and a notice to check where it came from.
- **FR-025**: Importing MUST always add a new app at version 1 and MUST NOT change an existing one.
- **FR-026**: An imported app MUST be held to every restriction and limit of an app made here, including those on its page, its tables and its files. Its contents MUST be checked against them before the app is added.
- **FR-027**: Importing MUST be all or nothing.
- **FR-028**: Exporting and importing an app MUST work while the server cannot be reached; only choosing a driver may need it.

**New app**

- **FR-029**: New app MUST open a page asking what the app should do, with the choice of agent and a message box, and MUST NOT require a name.
- **FR-030**: Sending MUST make the draft, open it, and send the description as the first message of its chat.
- **FR-031**: The building agent MUST be asked to give a fitting name and icon, and MUST be able to until the person sets their own. A name or icon set by the person MUST NOT be replaced by an agent unless the person asks for it in the chat.
- **FR-032**: Add to rail, from a page drawn in a chat, MUST keep asking for a name, with the same icon choice as FR-033.

**Name and icon**

- **FR-033**: The icon choice MUST offer at least 100 built-in icons in named groups, including every icon offered today, the app's first letter, and a search that also matches related words.
- **FR-034**: A person MUST be able to use their own PNG, JPG or WebP picture, cropped to a square first.
- **FR-035**: A picture MUST be shown everywhere an app's icon is, MUST be kept with the app on its computer, and MUST go along when the app is exported or duplicated.
- **FR-036**: Agents MUST be able to choose only built-in icons, and MUST know which there are.
- **FR-037**: The app's menu MUST name this choice "Name and icon".

**Versions, duplicating and removing**

- **FR-038**: Each saved version MUST carry one short line, written by the agent as it saves, saying what changed for the person. Saving MUST NOT fail only because the line is missing.
- **FR-039**: A person MUST be able to duplicate an app that has a saved version, choosing the name and whether data and files go along, which is on by default.
- **FR-040**: A duplicate MUST be a separate app at version 1 with the same driver, without conversations or earlier versions.
- **FR-041**: The Remove dialog MUST offer Export first, which MUST open the export with data on and MUST NOT remove the app.
- **FR-042**: A draft MUST NOT offer Export, Duplicate or Versions.

**App sidebar**

- **FR-043**: An app's page MUST be able to describe a sidebar, change it while it is open, and say which row is current. Having one MUST be optional.
- **FR-044**: Vizier MUST draw the sidebar. An app MUST be able to give only plain words, built-in icon names, numbers and states, never markup, styles, pictures or links that leave the app.
- **FR-045**: A sidebar MUST be able to hold: one context choice (such as a month), one search, one main action, rows, named groups of rows with an optional "add", at most two filters, a few rarely used rows at the foot, and one line of status. Each part MUST be optional.
- **FR-046**: A row MUST be able to show an icon, a label and either a quiet fact or a count that needs attention.
- **FR-047**: Every use of the sidebar MUST be told to the app's page, which decides what happens. It MUST count as the person's own press wherever a page needs one.
- **FR-048**: The top of the sidebar MUST always be drawn by Vizier from the app's name and icon, and MUST hold the app's menu, so that no app can pass for Vizier or for another app.
- **FR-049**: A sidebar MUST be able to be shut and opened with the same control as an agent's, remembered for each app. While it is shut or absent, the app's menu MUST be in the page's header.
- **FR-050**: The driver's guide MUST say when a sidebar suits an app, when it does not, and what belongs in the page instead (charts, forms, and actions on one item).
- **FR-051**: The sidebar MUST be fully usable by keyboard and with assistive technology without any work by the app.

**Throughout**

- **FR-052**: Every dialog, menu and panel added MUST have a visible way to close, and close on Escape and on a press outside.
- **FR-053**: The user documentation MUST describe the new behavior, and MUST no longer say that apps cannot be exported, imported or moved.
- **FR-054**: The design rules MUST be updated with the changes this feature makes to Home, the rail, the drop target, the direction of the import and export arrows, and the app sidebar.

### Key Entities

- **Agent file**: what an agent export saves today. Unchanged.
- **App file**: one app as it can be carried: its running version, its look, and optionally its rows and kept files. Says which Vizier made it.
- **App**: gains a picture as a possible icon, and whether its name and its icon were set by the person or suggested by an agent.
- **App version**: gains one line saying what changed.
- **App sidebar description**: what an app's page says should be in its sidebar. Belongs to the open page, not to Vizier's settings. The last one is remembered so it can be shown while the page loads.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can export an agent with the starting choices with one press once the Export page is open, down from four today.
- **SC-002**: A person can go from pressing Import to a working agent whose connections need no keys in under one minute, not counting the time the file takes to arrive.
- **SC-003**: An app exported without data and imported on another computer opens and works in every case tested, and contains none of the exporter's rows, files, conversations or account details.
- **SC-004**: An app exported with data and imported has the same number of rows in every table, and the same kept files, byte for byte.
- **SC-005**: Every damaged, altered or over-limit app file in the test set is refused, with nothing added and no existing app changed.
- **SC-006**: A person can go from pressing New app to an agent building it with one sentence and no other field filled in.
- **SC-007**: On a typical desktop window, the message box does not move when the first message is sent from Home.
- **SC-008**: Each version saved after this feature by an agent that gave a line shows it, and each older one shows its number and time.
- **SC-009**: An app's sidebar shows a change in the app's data within one second of the page describing it, for up to 200 rows.
- **SC-010**: Every new screen matches the approved mockup's layout in the light and dark themes, and on a phone where it has a phone version.

## Assumptions

- The mockup is approved as of 2027-01-01. Its names, numbers and example app are made up.
- Apps stay part of the desktop app, and the engine still knows nothing about them.
- Nothing is published: a file is saved, and the person sends it however they like. There is no gallery, signature or update from the original.
- An imported app gets no permission its page would not have had if made here. The notice covers the remaining risk, which is what its tool descriptions say to the driver and what its page sends to the chat after a press.
- The other person's data is readable in an app file exported with data. Files are not encrypted or protected with a password.
- The cropping used for an agent's picture today is used for an app's.
- Sidebar limits start at 200 rows in total and four rows at the foot, and may be settled in planning.
- An app's conversations stay in its chat panel and never appear in its sidebar.
- Export and import of an app's whole version history is out of scope.
- Out of scope, tracked elsewhere: issues #143, #146, #149 and #283.
- Stories are built in order of priority. Story 10 depends on none of the others and comes last.
