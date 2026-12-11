# Feature Specification: Saved Rail Order and Folders

**Feature Branch**: `078-rail-folders`

**Created**: 2026-12-11

**Status**: Draft

**Input**: User description: "Let's make the agent/app ordering in the rails saved in the database, and let the user make a folder of agents or apps by dragging them." Refined in discussion and a mockup: a folder has no name; a folder holds one kind only (agents or apps, never both); folders are one level deep; dropping a tile on the middle of another makes a folder, dropping between tiles reorders.

## Context

The rail is the narrow strip at the left edge: Home, a section of agent tiles, a section of app tiles, and at the foot the theme, settings and the person. A person can already drag a tile to reorder it within its section. That order is kept only in the browser they dragged in. Open the WebUI in another browser, on another computer, or in the desktop app, and the rail is back to its default order. Clearing the browser's data loses it too.

This feature does two things:

1. **The order is the person's, kept with their account.** Wherever they sign in, the rail looks the same.
2. **Tiles can be grouped into folders.** Dragging a tile onto another makes a folder of the two. A folder is a single tile on the rail that opens in place to show what is in it. It helps a person with many agents or apps keep the rail short.

A folder is just a grouping: it has no name, no color and no icon of its own, and it changes nothing about the agents or apps inside it. A folder holds agents or holds apps, never both, so the two sections and the divider between them stay as they are. A folder cannot hold another folder.

This changes how the rail looks and behaves, so per the constitution it was mocked up and reviewed before this spec: see [`mockups/rail-folders.html`](mockups/rail-folders.html) (every state, light and dark, plus a rail that can be dragged).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The rail order follows me everywhere (Priority: P1)

A person arranges their agents and apps by dragging. They open the WebUI in another browser, on another computer or in the desktop app, and find the same order.

**Why this priority**: It is the first half of the request and valuable on its own, with no folders involved. Folders are only worth building once an arrangement survives a change of browser.

**Independent Test**: Reorder two agent tiles in one browser. Open the WebUI signed in as the same person in a second browser and check the two tiles are in the new order. Check that a different person on the same install still sees their own order.

**Acceptance Scenarios**:

1. **Given** a person who moves an agent tile to the top of the agents, **When** they open the WebUI in another browser, **Then** that agent is at the top there too.
2. **Given** a person who has reordered their apps in the desktop app, **When** they open the rail from the web access address, **Then** the apps are in the same order.
3. **Given** two people on one install, **When** one rearranges the rail, **Then** the other person's rail does not change.
4. **Given** a person who has never arranged the rail, **When** they open it, **Then** agents appear by name and apps in the order they were made, as today.
5. **Given** a person who arranged the rail in this browser before this feature existed, **When** they first open the WebUI after the update, **Then** that arrangement is what they see, and it is now kept with their account, with nothing for them to do.
6. **Given** a person who creates a new agent or app, **When** it appears, **Then** it is at the end of its own section, and the rest of their arrangement is unchanged.

---

### User Story 2 - I make a folder by dragging one tile onto another (Priority: P1)

A person drags a tile and holds it over the middle of another tile of the same kind. The target tile is ringed and shows a plus, which tells them dropping here will make a folder. They let go and the two tiles become one folder tile, in the place of the tile they dropped onto.

**Why this priority**: It is the second half of the request, and the way every folder starts.

**Independent Test**: Drag an agent tile onto another agent tile. Check one folder tile replaces them, showing both small. Reload and check it is still there.

**Acceptance Scenarios**:

1. **Given** two agent tiles, **When** the person drops one on the middle of the other, **Then** they become one folder tile in the position of the tile that was dropped onto, and nothing asks them to name it.
2. **Given** a tile held over the middle of another, **When** the person has not yet let go, **Then** the target is ringed with a plus before anything changes, and moving away without letting go changes nothing.
3. **Given** a tile held between two tiles, or over the top or bottom edge of one, **When** the person lets go, **Then** it is reordered to that place, not grouped, and a line showed that place beforehand.
4. **Given** an agent tile, **When** the person drags it over an app tile or into the apps section, **Then** no folder cue appears, and letting go leaves the agent in the agents section where the line showed.
5. **Given** an agent that is still being created, **When** the person tries to drag it, **Then** it does not move, as today.
6. **Given** a folder was just made, **When** the person reloads or opens another browser, **Then** the folder is there, with the same two tiles.

---

### User Story 3 - I open a folder and use what is in it (Priority: P1)

A closed folder is one tile showing its first four members small, with a badge that adds up the unread replies of everything inside. Choosing it opens it in place: its members appear one under another in a quiet container, each one an ordinary tile, with an open-folder icon on top, the size of a tile, that closes it.

**Why this priority**: A folder that cannot be used is worse than none. The agent and app tiles must behave inside a folder exactly as outside it.

**Independent Test**: Make a folder of three agents. Open it, open one of the agents, and check the open tile is marked, its right-click menu works, and its unread count shows. Close the folder and check the marker moved to the folder tile.

**Acceptance Scenarios**:

1. **Given** a closed folder, **When** the person chooses it, **Then** it opens in place and its members show as full-size tiles, and the rest of the rail moves down to make room (the list scrolls as it does today when it is long).
2. **Given** an open folder, **When** the person chooses the folder icon on top, or the folder's own tile, **Then** it closes.
3. **Given** a member of an open folder, **When** the person chooses it, **Then** that agent or app opens exactly as it would from outside a folder, and its tile carries the marker for the open page.
4. **Given** an agent inside a closed folder is open, **When** the person looks at the rail, **Then** the folder tile carries the marker.
5. **Given** members with unread replies, **When** the folder is closed, **Then** its badge shows the sum, and when it is open each member shows its own.
6. **Given** a closed folder, **When** the person hovers it, **Then** a tooltip says what is inside (for example "4 agents").
7. **Given** an agent in a folder, **When** the person right-clicks it, **Then** it offers the same pages it offers outside a folder.

---

### User Story 4 - I rearrange my folders (Priority: P2)

A person adds a tile to an existing folder by dropping it on the folder, moves tiles around inside an open folder, takes a tile out by dragging it away, and undoes a folder with Ungroup.

**Why this priority**: People change their minds. Without a way out and a way in, folders would be a one-way trap, but the first three stories already deliver the value.

**Independent Test**: With a folder of three agents, drag a fourth onto it; drag one out to the main list; reorder inside; Ungroup. Check each result after a reload.

**Acceptance Scenarios**:

1. **Given** an agent tile and a folder of agents, **When** the person drops it on the folder, **Then** it joins the folder at the end.
2. **Given** an open folder, **When** the person drags a member between two others in it, **Then** it moves there, and a line showed where.
3. **Given** an open folder, **When** the person drags a member out of its container, **Then** the container shows it is being left, and on drop the tile lands in the main list where the line showed.
4. **Given** a folder, **When** the person right-clicks it and chooses Ungroup, **Then** its tiles go back into the list in the place the folder was, in their order, and the agents or apps themselves are untouched.
5. **Given** a folder of two tiles, **When** the person drags one out, **Then** the folder keeps the other, until they Ungroup it.
6. **Given** a folder, **When** its last tile is dragged out or removed, **Then** the folder is gone.
7. **Given** a folder, **When** the person drags it onto a tile or onto another folder, **Then** nothing is grouped (a folder cannot hold a folder): it is only reordered where the line shows.
8. **Given** a person using only the keyboard, **When** they focus a tile and press Alt+↑ or Alt+↓, **Then** it moves one place, as today; and a tile inside a folder has a "Move out of folder" choice in its right-click menu.

---

### Edge Cases

- **An agent or app in a folder goes away** (deleted, or the person's access to a shared agent ends): it simply drops out of the folder. A folder left with nothing disappears; a folder left with one tile stays.
- **Apps are not available** (a web access install without the desktop edition's apps): the arrangement of apps is kept untouched and the app section is not shown, as today. It is back, folders included, when apps are available again.
- **A tile the arrangement does not name** (new, or shared with the person since): it goes to the end of its section, outside every folder.
- **Two windows open at once**: the most recent change wins; neither window shows an error. A window brings in changes made elsewhere when it is next opened or reloaded.
- **A change cannot be saved** (the server is unreachable): the rail shows the new arrangement at once, keeps trying, and if it cannot save, the person is told and the rail returns to the last arrangement the server holds, so what they see is never different from what will be there next time.
- **A person with a long list**: dragging near the edge of the visible list scrolls it, as it does today.
- **The phone**: there is no rail on a phone; the agent and app lists there show the same order and the same folders (a folder as a group that opens and closes). Dragging to rearrange is not offered there, as today.
- **Dragged and dropped on itself** (picked up and put back where it was): nothing changes and nothing is saved.
- **An open folder when the person reloads**: it comes back closed, so what is open on one device does not follow them to another.

## Requirements *(mandatory)*

### Functional Requirements

**Saved order**

- **FR-001**: The system MUST keep each person's rail arrangement, the order of their agent tiles and app tiles and their folders, with their account, so that it is the same in every browser, on every device and in the desktop app.
- **FR-002**: A person's arrangement MUST be theirs alone: another person's changes never move it, including on a shared agent, and a person without one sees the default order (agents by name, apps in the order they were made).
- **FR-003**: A change to the arrangement MUST show in the rail the moment it is made, without waiting for the save, and MUST be saved without the person doing anything.
- **FR-004**: The first time a person opens the WebUI after this feature ships, an order they had arranged in that browser MUST become their saved arrangement, once, unless they already have one saved. Nothing they had arranged is lost.
- **FR-005**: An agent or app that the arrangement does not name MUST appear at the end of its section, outside any folder. A tile it names that the person cannot see MUST be left out of the rail and MUST NOT disturb the others.
- **FR-006**: A change that cannot be saved MUST be reported to the person, and the rail MUST then show the arrangement the server holds.

**Folders**

- **FR-007**: A person MUST be able to make a folder by dropping a tile on the middle of another tile of the same kind. The new folder MUST take the place of the tile that was dropped onto, hold both, and not ask for a name.
- **FR-008**: A folder MUST hold only agents or only apps. A tile MUST NOT be grouped with a tile of the other kind, and a tile MUST NOT leave its own section.
- **FR-009**: A folder MUST NOT hold a folder.
- **FR-010**: Before a drop, the rail MUST show what the drop will do: a ring and a plus on the tile or folder it would group into, or a line at the place it would move to. A drop that would do nothing MUST show neither.
- **FR-011**: A person MUST be able to add a tile to a folder by dropping it on the folder, to reorder the tiles inside a folder, and to move a tile out of a folder into the list by dragging it away.
- **FR-012**: A person MUST be able to dissolve a folder with an Ungroup choice in its right-click menu. Its tiles MUST return to the list, in their order, in the place the folder was. Ungroup MUST NOT delete, stop or change any agent or app.
- **FR-013**: A folder with no tiles MUST NOT exist: it disappears when its last tile leaves or goes away. A folder with one tile MUST remain until it is ungrouped.
- **FR-014**: A closed folder MUST show its first four tiles small (three and a count of the rest when there are more than four), and MUST show one badge with the unread replies of everything inside it. Its tooltip MUST say what is inside.
- **FR-015**: Choosing a closed folder MUST open it in place, and choosing an open folder's tile or its folder icon MUST close it. Whether a folder is open MUST NOT be part of the saved arrangement; a folder is closed when the page loads.
- **FR-016**: The tiles of an open folder MUST behave as they do outside one: they open their agent or app, carry the marker for the open page, show their own unread count and busy state, and offer the same right-click menu. When the open page belongs to a tile inside a closed folder, the folder's tile MUST carry the marker.
- **FR-017**: Folders and the keyboard: Alt+↑ and Alt+↓ MUST still move a focused tile one place, and a tile inside a folder MUST offer "Move out of folder" in its right-click menu, so everything that can be done by dragging can be done without it.
- **FR-018**: Every popover or menu this feature adds MUST have a visible way to close, and MUST close on Escape and on a press outside it.
- **FR-019**: A tile for an agent that is still being created MUST NOT be draggable and MUST NOT be grouped.

**Elsewhere**

- **FR-020**: The lists of agents and apps on a phone MUST follow the same arrangement and show folders as groups that open and close.
- **FR-021**: Authorization for reading and changing an arrangement MUST be enforced where the arrangement is kept, not only in the WebUI, so that no client, including the desktop app and the HTTP API, can read or change another person's arrangement.

### Key Entities *(include if feature involves data)*

- **Rail arrangement**: one per person. Two ordered sections, agents and apps. Each section is an ordered list of entries, each entry a tile or a folder.
- **Tile**: a reference to one agent or one app. It appears at most once in an arrangement, either in a section's list or inside one folder.
- **Folder**: an ordered list of tiles of one kind, with no name and no other properties, and at most one folder level. It lives in the section of its kind. Whether it is open is not part of it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a person rearranges the rail, 100% of their other browsers and the desktop app show the same arrangement the next time they are opened or reloaded.
- **SC-002**: On the first open after the update, 100% of people who had arranged the rail in their browser see exactly that arrangement, with no action from them.
- **SC-003**: A person can make a folder of two tiles with a single drag, without typing anything, in under 3 seconds.
- **SC-004**: The rail shows the result of a drop within 100 ms of letting go, whatever the state of the connection.
- **SC-005**: Using only the keyboard and the right-click menu, a person can do every folder operation the mouse can: move a tile, take it out of a folder, ungroup. (Making a folder and adding to one are the exceptions: see Assumptions.)
- **SC-006**: In a usability check, a person who has never seen folders on the rail can tell from the cue, before letting go, whether a drop will group or reorder, in 9 of 10 attempts.
- **SC-007**: Opening an agent or app from inside a folder takes the same number of actions plus one (opening the folder) as from outside, and every state a tile shows outside a folder (marker, unread, busy) shows inside it.

## Assumptions

- "Person" is the signed-in user; on the desktop app the person is its owner. Arrangements are per person, never shared and never a setting of the install.
- Apps exist only in the desktop edition (and through its web access address), as today; the arrangement of apps is kept but invisible wherever apps are off.
- Making a folder and adding to a folder are done by dragging only. A keyboard route to make one is possible later; the keyboard can still move, take out and ungroup (FR-017), so SC-005 excludes those two.
- Folders are not named, colored, iconed or shared; mixing agents and apps in one folder, folders within folders, pinning, hiding tiles, and sorting by name or by recent use are not part of this feature.
- A folder of one tile is allowed because the person made it by dragging a tile out of a larger one; only an empty folder is removed on its own.
- An open folder is closed on every page load because it is a view state, not part of the arrangement; remembering it across reloads can be added later without changing what is saved.
- The phone shows the arrangement but does not offer dragging, as today.
- The rail's size, the 66-pixel width and the 42-pixel tiles do not change; an open folder makes the rail's list longer, and the list already scrolls.
- A previous browser-only order is adopted once (FR-004) and then ignored. This is compatibility code to be listed for removal before 1.0.0 in issue #82.
- Mockup, reviewed before this spec: [`mockups/rail-folders.html`](mockups/rail-folders.html).
