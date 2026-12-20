# Feature Specification: Omnisearch

**Feature Branch**: `088-omnisearch`

**Created**: 2026-12-20

**Status**: Draft

**Input**: User description: "i want to add a omnisearch feature, how will it looks, what users should capable of search". Settled in discussion and on the mockup beforehand: list only (no preview pane), the v1 list of kinds, a search button on the rail plus Ctrl K / ⌘K as the only ways in (no search field in the sidebar), and the kind for files is called **Artifacts**, never "Files". Later folded in: the part of [#122](https://github.com/vizier-lab/vizier/issues/122) (replace JSON-blob rows with real schema) that covers the tables search reads: chats and their messages, chat details, schedules, triggers and agents.

## Context

Today a person who remembers "Pele said something about the Hartmann invoices" has to guess which chat it was in and scroll. Memory has its own search on its own page; skills, schedules, Settings pages and the rest are found only by knowing where they live. Ctrl K / ⌘K opens a list of agents to switch to, and nothing else.

This feature turns that Ctrl K list into **omnisearch**: one box that finds anything the person can open in Vizier and takes them straight to it.

Words used here:

- **Omnisearch**: the box itself, opened by Ctrl K / ⌘K or the search button on the rail.
- **Kind**: what a result is: an agent, a chat, a message, a memory document, an artifact, a skill, a function, a schedule, a trigger, a connection, a page, a command.
- **Scope**: whose things are searched. Either one agent (shown as that agent's **chip** in the field) or every agent the person can open.
- **Command**: an action rather than a place (new chat, create agent…), reached by typing `>`.

Per the constitution this was mocked up before this spec: [`design/mockups/omnisearch.html`](../../design/mockups/omnisearch.html) shows every state in light and dark and on a phone. Where this text and the mockup disagree, this text wins.

**Behaves like what exists.** Omnisearch is the design library's existing picker (the one Ctrl K already opens) grown to hold groups: the same field, the same full-width rows, the same bold match, the same single footer action. It closes like every popup does (Escape, a press outside, or its own close on a phone). Opening a result goes to the same page and the same state as getting there by hand.

### Storage groundwork from #122

Search needs to filter and match on things Vizier keeps inside whole-object JSON rows: a message's text, a chat's title, a schedule's or trigger's name and instructions, an agent's name, owner and who it is shared with. Rather than parse every row in code on every search, this feature gives those tables real fields, the way the newer tables already are, and does it for the whole of each table it touches (not only the fields search reads) so no table is left half in each style.

Covered here: chat messages, chat details, schedules, triggers, agents and their sharing. Every other JSON-blob table (people, roles, API keys, profiles, providers, custom providers, global settings, turns and jobs) stays as it is and stays in #122. Nobody sees any of this: every page, API answer and channel behaves as before; it shows only as search being fast and exact.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Find something an agent said (Priority: P1)

Inside Pele, a person presses Ctrl K, types "invoice", sees the message where Pele wrote about the Hartmann invoices, presses Enter and lands in that chat, scrolled to that message.

**Why this priority**: Finding words inside chats is the one thing nothing in Vizier does today, and the reason the feature exists.

**Independent Test**: In an agent with several chats, search a word that appears in one agent reply deep in an older chat. Open the result and check that the chat opens at that message and the message is marked for a moment.

**Acceptance Scenarios**:

1. **Given** a person on any page inside an agent, **When** they press Ctrl K (⌘K on a Mac) or the search button on the rail, **Then** omnisearch opens with the field focused and that agent's chip in the field.
2. **Given** omnisearch is open with a chip, **When** they type, **Then** results come only from that agent, grouped by kind (Chats, Memory, Artifacts, and the other kinds that match), each group showing its true count.
3. **Given** a word that appears in a message, **When** results show, **Then** the message's row names its chat, shows a few words either side of the match with the match in bold, and shows when it was written.
4. **Given** a chat whose title matches, **When** results show, **Then** that chat's row is ranked above the rows for messages inside it.
5. **Given** a message row is selected, **When** they press Enter or click it, **Then** omnisearch closes and the chat opens scrolled to that message, which is marked briefly and then looks like any other message.
6. **Given** a message whose chat has more history than the chat page loads at first, **When** it is opened from omnisearch, **Then** the chat still opens at that message, and scrolling up or down from it loads the rest as usual.
7. **Given** the words are in tool output only (what a tool returned, a script's text), **When** they search for them, **Then** that turn is not a result: only what the person wrote and what the agent replied are searched.

---

### User Story 2 - Switch to anything, the way Ctrl K switches agents today (Priority: P1)

A person presses Ctrl K without typing and sees the places they were recently, then their agents, exactly the list Ctrl K gave them before.

**Why this priority**: Ctrl K is in people's hands already. Replacing it must not take away what it did.

**Independent Test**: Open omnisearch with nothing typed and check that the agents are listed as the switcher lists them today, and that picking one opens its last chat.

**Acceptance Scenarios**:

1. **Given** omnisearch opens with nothing typed, **Then** it shows a Recent group (the last places the person opened from omnisearch or by hand: chats, memory documents, artifacts, pages), then an Agents group with every agent they can open.
2. **Given** an agent row, **Then** it shows the agent's face, name and id, and at the right a fact: "here" for the current agent, a live dot and "working" for an agent that is running, or when it was last used.
3. **Given** they pick an agent, **When** omnisearch closes, **Then** that agent's last chat opens, as the switcher does today.
4. **Given** they type an agent's name or id, **Then** it appears in an Agents group whatever the scope.
5. **Given** the person can create agents, **Then** nothing about creating one is lost: "Create agent" is a command (User Story 5).
6. **Given** omnisearch is open inside an agent, **Then** its footer has one action, "New chat with <agent>", which starts a new chat with that agent and closes the box. Opened from Home or Settings, the footer has no action.

---

### User Story 3 - Search every agent (Priority: P1)

Inside Pele, a person searches "lisbon", finds nothing useful, presses Backspace on the empty field to remove the Pele chip, types again and finds Mara's chat about the trip.

**Why this priority**: People remember what was said more often than who said it. Without this, a person has to guess the agent first.

**Independent Test**: With three agents, search a word that only appears in another agent's memory. Remove the chip and check the result appears with that agent's face and name.

**Acceptance Scenarios**:

1. **Given** the field shows a chip and is empty, **When** they press Backspace, **Then** the chip goes, the placeholder says the search covers every agent, and any results update.
2. **Given** omnisearch is opened from Home, Settings or any page that is not an agent's, **Then** there is no chip: the search covers every agent from the start.
3. **Given** a search across every agent, **Then** each row of a chat, message, memory document, artifact, skill, function, schedule or trigger carries the face and name of the agent it belongs to.
4. **Given** the chip was removed, **When** omnisearch is closed and opened again inside an agent, **Then** the chip is back: the scope is not remembered between openings.

---

### User Story 4 - Narrow to one kind (Priority: P2)

A person searching "invoice" gets 13 chat results, 4 memory documents and 3 artifacts. They press Tab until Memory is chosen and see all four memory documents.

**Why this priority**: The grouped view answers "is it anywhere?"; narrowing answers "show me all of them". Useful, but the grouped view already lets a person open what they see.

**Independent Test**: Search a word with more than three results in two kinds. Check that each group shows three rows and a "Show all N" row, that Tab moves through the filters, and that a filter shows every result.

**Acceptance Scenarios**:

1. **Given** results, **Then** a filter row under the field offers All, Chats, Memory, Artifacts and Pages, each with its count once known.
2. **Given** a kind with no results for this search, **Then** its filter is faint and Tab skips it.
3. **Given** a group with more than three results in All, **Then** it shows three and ends with a "Show all N" row that can be selected with the arrow keys; choosing it narrows to that kind.
4. **Given** a filter is chosen (by Tab, Shift Tab, a press on it, or "Show all"), **Then** only that kind is listed, all of it, in pages of 25 that load as the list is scrolled.
5. **Given** the kinds that have no filter of their own (agents, skills, functions, schedules, triggers, connections), **Then** they appear only under All. Chats covers both chat titles and messages; Pages covers Settings pages and an agent's own pages.
6. **Given** the total in the field's right end, **Then** it counts every result for the current scope and filter.

---

### User Story 5 - Run a command (Priority: P2)

A person types `>new` and picks "New schedule for Pele"; the usual new-schedule page opens.

**Why this priority**: A few actions are often reached for and buried a few clicks deep. Commands give them a keyboard path, but every one of them already has another way in.

**Independent Test**: Type `>` and check the list of commands; pick each and check it opens the same page or dialog as its button elsewhere.

**Acceptance Scenarios**:

1. **Given** the field, **When** they type `>` first, **Then** the chip (if any) is replaced by a faint `>` mark and the list shows commands only, filtered by what follows.
2. **Given** commands mode, **Then** the commands are: New chat with <current agent>, New chat with… (then pick an agent), New schedule for <current agent>, Create agent, Import agent, Create API key, and Switch theme. Commands that need a current agent are left out when there is none.
3. **Given** a command the person's role does not allow (for example Create agent without permission to create agents), **Then** it is not listed.
4. **Given** a command that changes something, **When** it is chosen, **Then** it opens the same dialog or page as its usual button, and nothing is changed until that dialog is confirmed. Switch theme is the one exception: it switches at once, as the rail's theme button does.
5. **Given** commands mode with an empty field after the `>`, **When** they press Backspace, **Then** they are back in search, with the chip they had before.
6. **Given** search mode, **When** the words match a command's name (for example "api key"), **Then** that command is not mixed into the results: commands are only listed after `>`. The footer's hint says how to reach them.

---

### User Story 6 - Find a page or a setting (Priority: P2)

A person types "api" and opens Settings › API keys.

**Why this priority**: Settings and an agent's pages are many and some are a menu deep. Typing a name or a word for what's on the page is faster than remembering where it is.

**Independent Test**: Type a few words that are not page names but describe one ("password", "theme", "key") and check the right pages are found.

**Acceptance Scenarios**:

1. **Given** they type a page's name or a word listed for it, **Then** the page shows in a Pages group with where it lives ("Settings", "Pele › Connections").
2. **Given** a page the person's role can't open, **Then** it is not listed.
3. **Given** they open a page result, **Then** it opens as if reached by hand; a Connections result opens on its tab (Channels, Addons or MCP).

---

### User Story 7 - Search on a phone (Priority: P3)

On a phone, a person taps the search button in the top bar and gets omnisearch as a full-screen sheet.

**Why this priority**: The WebUI must work on phones, but people search less there and every result opens pages that already work on a phone.

**Independent Test**: At 390px wide, open omnisearch from the top bar, search, narrow to a kind and open a message result.

**Acceptance Scenarios**:

1. **Given** a screen narrower than 1024px, **Then** the top bar has a search button, and it opens omnisearch as a full-screen sheet with Cancel at the right of the field.
2. **Given** the sheet, **Then** results and filters work as on a wide screen, rows are at least 44px high, and nothing scrolls sideways.
3. **Given** they press Cancel or open a result, **Then** the sheet closes.

---

### User Story 8 - Upgrade without losing anything (Priority: P1)

An operator updates a Vizier that has a year of chats, a dozen agents shared with several people, schedules and triggers. It starts, and everything is where it was.

**Why this priority**: The storage change is invisible when it works and costly when it doesn't. Losing or hiding one agent, share, schedule or chat is worse than any search feature is good.

**Independent Test**: Take a copy of a real workspace (and a PostgreSQL database), list every agent, share, chat, schedule and trigger through the API, upgrade, list again and compare. Check that an agent's shell environment values still read back and that every chat's history is unchanged.

**Acceptance Scenarios**:

1. **Given** an install on the previous version, **When** it starts on this one, **Then** every agent, every share and its access level, every chat with its title and history, every schedule and every trigger is listed exactly as before, through the WebUI, the API and the channels.
2. **Given** an agent whose shell environment holds encrypted values, **When** the upgraded install reads it, **Then** the values decrypt as before, and nothing protected is ever written unencrypted, even for a moment.
3. **Given** a stored row that the current version cannot read (left broken by an old bug or a hand edit), **When** the upgrade runs, **Then** that row is kept aside unchanged, the log names the table, the row and why, and the upgrade carries on. Nothing is silently dropped.
4. **Given** the upgrade fails partway (the disk fills, the database goes away), **When** the operator starts again, **Then** nothing was half-converted: the install is either fully on the old layout or fully on the new one for each table, and the upgrade picks up where it can.
5. **Given** a large install, **When** it starts, **Then** it serves within the usual start-up time plus the time to convert agents, chat details, schedules and triggers (seconds for thousands of rows); filling the search index for old messages happens afterwards in the background.
6. **Given** the upgrade has run, **Then** the previous version cannot be started on the same data; the release notes say to back up first.

---

### Edge Cases

- **Nothing found**: the box says where it looked ("Nothing in Pele for “hartman”"), suggests a close spelling when there is one, and offers the search across every agent when a chip is set. With no chip it suggests another word.
- **The server is slow**: what the page already knows (agents, pages, commands) shows at once; the groups the server provides (chats, memory, artifacts and the rest) show a placeholder and a line "Searching chats, memory and artifacts…" until they arrive. Results never jump under the person's selection: a group that arrives later is placed under what is selected.
- **The server fails**: what was found stays, and one line says what couldn't be searched and offers Try again. The box stays usable.
- **Typing fast**: a result list that arrives for words no longer in the field is dropped; only the latest search is shown.
- **Very short words**: with one character typed, only agents, pages and commands are searched; server kinds start from two characters.
- **Very long or odd input**: quotes, symbols and operators in the words are taken as text, never as search syntax, and never cause an error.
- **A chat that is being written in right now**: a message the agent is still streaming is found once it is finished.
- **Chats from Discord and Telegram**: their messages are found like any other, if the person can open that chat in the WebUI.
- **Consultations between agents**: not searched. They are one agent asking another, not the person's own chats.
- **Side chats (`/btw`)**: they leave no trace, so they are never found.
- **A chat or memory document deleted, or cleaned up by Cleanup**: it stops being found at once, and its messages with it.
- **A message edited, a memory document changed**: the new words are found and the old ones are not.
- **A row kept aside during the upgrade**: whatever it held does not appear anywhere until someone repairs it; the log says how many rows were kept aside per table, and the rows stay in the database for that.
- **An agent shared with a person who was since deleted**: the share is dropped with the person, as today.
- **Messages written before this feature**: the install builds the index for them in the background after the update; search works from the first start, and until the old messages are in, the Chats group says that older messages are still being added. Starting never waits for it.
- **An agent shared at a level that doesn't show its memory or files**: those kinds are not searched for that agent, and nothing hints they exist.
- **A result opened after it was deleted elsewhere**: the destination page says it is gone, as it does when reached from an old link.
- **Omnisearch opened while a dialog is open**: Ctrl K does nothing until the dialog closes.
- **Ctrl K pressed while omnisearch is open**: it closes.

## Requirements *(mandatory)*

### Functional Requirements

**Opening and closing**

- **FR-001**: Omnisearch MUST open with Ctrl K (⌘K on a Mac) from any page of the WebUI and the desktop app, and from a search button at the foot of the rail, directly above the theme switch and Settings. It MUST replace the existing Ctrl K agent switcher.
- **FR-002**: The sidebar MUST NOT get a search field for omnisearch.
- **FR-003**: Below 1024px wide, the top bar MUST have a search button that opens omnisearch as a full-screen sheet with Cancel.
- **FR-004**: Omnisearch MUST close on Escape, on a press outside it, on Ctrl K / ⌘K, on Cancel (phone) and when a result is opened. While it is open the rail's search button MUST show as pressed.
- **FR-005**: The field MUST be focused when omnisearch opens, and the first result MUST be selected; the arrow keys MUST move the selection and Enter MUST open it.

**Scope**

- **FR-006**: Opened inside an agent, the field MUST start with that agent's chip and search only that agent. Opened anywhere else, there MUST be no chip and the search covers every agent the person can open.
- **FR-007**: Backspace on an empty field with a chip MUST remove the chip. The scope MUST NOT be remembered between openings.
- **FR-008**: In a search across agents, every result that belongs to an agent MUST show that agent's face and name.

**What is searched**

- **FR-009**: Omnisearch MUST search these kinds, on these fields, and open them here:

  | Kind | Matches on | Opens |
  |---|---|---|
  | Agents | name, id, description | the agent's last chat |
  | Chats | chat title | the chat |
  | Messages | the text of the person's messages and the agent's replies | the chat, scrolled to the message, marked briefly |
  | Memory | title, content, tags | the Memory page with the document open |
  | Artifacts | file name | the artifact's preview on the Artifacts page |
  | Skills, functions | name, description | its page |
  | Schedules, triggers | name, prompt | its page |
  | Connections | channel, addon and MCP server names | Connections, on the matching tab |
  | Pages | page names and a few words listed for each page | the page |
  | Commands | command names, after `>` only | runs it (FR-021) |

- **FR-010**: Omnisearch MUST NOT search tool output, script text, attachments' contents, the learning journal, secrets (names or values), API keys, or anything in a side chat.
- **FR-011**: The kind for files MUST be called "Artifacts" everywhere in omnisearch.
- **FR-012**: Matching MUST ignore case and find a word by its beginning ("invoice" finds "invoices"); several words MUST all be present, in any order.

**Who sees what**

- **FR-013**: A result MUST appear only if the person could open it by hand right now: the agent must be theirs or shared with them, and their access level and role must let them see that kind (for example memory, artifacts, Connections or a Settings page). This MUST be decided by the same rules the pages use, in one place on the server.
- **FR-014**: A message MUST appear only if the person can open the chat it belongs to.
- **FR-015**: Counts, the total and "Nothing found" MUST be computed only over what the person may see, so they never reveal that something hidden exists.

**Results**

- **FR-016**: With nothing typed, omnisearch MUST show Recent (up to 3 of the person's last opened places on this device) and then every agent the person can open, with the same facts the switcher shows today.
- **FR-017**: With words typed, results MUST be grouped by kind, each group with its true count, at most 3 rows in All plus a selectable "Show all N" row when there are more.
- **FR-018**: Within a group, results MUST be ordered by how well they match, then by most recent. A chat whose title matches MUST rank above messages in it.
- **FR-019**: A message or memory result MUST show a short excerpt around the first match; matched words MUST be shown in bold, full text color, with no colored highlight.
- **FR-020**: A filter row MUST offer All, Chats, Memory, Artifacts and Pages with their counts; a filter with no results MUST be faint and skipped by Tab; a chosen filter MUST list all its results in pages of 25.

**Commands**

- **FR-021**: Typing `>` first MUST switch to commands: New chat with <current agent>, New chat with…, New schedule for <current agent>, Create agent, Import agent, Create API key, Switch theme. A command MUST only be listed if the person's role allows it and, where it needs one, there is a current agent. A command MUST open the same page or dialog as its usual button and change nothing before that is confirmed, except Switch theme, which switches at once.
- **FR-022**: Backspace on an empty commands field MUST return to search with the previous chip.

**Waiting, failure and nothing found**

- **FR-023**: Agents, pages and commands MUST show as soon as the person types. The other kinds MUST show a placeholder while the server searches, and MUST NOT move the selected row when they arrive.
- **FR-024**: Only the latest words' results MUST be shown; results for words no longer in the field MUST be dropped.
- **FR-025**: If the server's search fails, omnisearch MUST keep what it found, say in one line which kinds couldn't be searched, and offer Try again.
- **FR-026**: When nothing is found it MUST say where it looked, suggest a close spelling if one is known, and offer the search across every agent when a chip is set.

**Keeping the index right**

- **FR-027**: A finished message MUST be findable within a few seconds of being written. An edited message, a changed memory document or a renamed chat or artifact MUST be found by its new words and not its old ones. Anything deleted, by hand or by Cleanup, MUST stop being found when it is deleted.
- **FR-028**: Messages written before this feature MUST become searchable after the update without blocking start-up; if adding them fails, it MUST be retried at the next start. Until it is done, the Chats group MUST say that older messages are still being added.
- **FR-029**: Search MUST work the same on every supported storage (the embedded database and PostgreSQL).
- **FR-030**: Search MUST be reachable by anything that talks to Vizier's API with the person's credentials, so the desktop app and other clients get the same results under the same rules.

**Storage groundwork (#122)**

- **FR-031**: Chat messages, chat details, schedules, triggers and agents MUST be stored as named fields, with sharing as its own list of (agent, person, access) entries, so they can be filtered, sorted, matched and constrained by the database. Only content that is open-ended by nature MAY stay as a structured document: a message's body and parts, tool arguments, a trigger's settings, and an agent's grouped settings that are always read and written whole.
- **FR-032**: The change MUST be invisible: every page, API answer, export, import and channel MUST behave exactly as before for these items.
- **FR-033**: Upgrading MUST convert existing data once, each table entirely or not at all. A row that cannot be read MUST be kept aside unchanged and logged by table and key, never dropped, and MUST NOT stop the upgrade.
- **FR-034**: Encrypted values MUST stay encrypted throughout and MUST decrypt after the upgrade exactly as before.
- **FR-035**: The upgrade of agents, chat details, schedules and triggers MAY delay start-up by the time it takes; filling the message search index MUST NOT (FR-028).
- **FR-036**: The rule for when to use named fields and when a structured document, and how future storage changes are numbered and applied, MUST be written down for contributors, so new storage does not go back to whole-object rows.
- **FR-037**: Every supported storage MUST get the same change with the same result (FR-029).

### Key Entities

- **Search request**: the words, the scope (one agent or every agent), the kind filter, and the page wanted.
- **Search result**: its kind, its title, the agent it belongs to (if any), a short excerpt with where the words matched, when it was last changed, and where it opens (including, for a message, which message in which chat).
- **Result group**: a kind with its true count and its first results.
- **Message index**: what makes the words of chat messages findable, kept in step with the messages themselves.
- **Recent place**: a place the person opened lately, kept on their device only.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can go from anywhere in the WebUI to a message they remember a word of in under 10 seconds, with no more than three key presses after typing.
- **SC-002**: Agents, pages and commands appear within 0.1 seconds of a key press.
- **SC-003**: On an install with 100,000 messages across 10 agents, the server's results appear within 1 second for 95% of searches.
- **SC-004**: In checks with people of every access level, no result, count or "nothing found" message ever reveals something that person couldn't open by hand.
- **SC-005**: Everyone who used Ctrl K to switch agents can still do it with the same keys and no more steps.
- **SC-006**: Every result opens the same page in the same state as getting there by hand, checked for every kind in the table of FR-009.
- **SC-007**: An install upgraded with existing chats is usable at once, and every old message becomes findable without anyone doing anything.
- **SC-008**: On copies of real installs on both storages, an upgrade lists the same agents, shares, chats (titles and full history), schedules and triggers as before, with zero differences, and every encrypted value decrypts.
- **SC-009**: Converting 10,000 agents, chat details, schedules and triggers together adds less than 10 seconds to the first start.

## Assumptions

- The approved mockup (`design/mockups/omnisearch.html`) is the reference for layout, wording and states. Built from the design library's existing picker, extended to hold groups, filters and a footer of hints; that extension is designed in `design/` with a story before the WebUI uses it.
- Chat messages get a new full-text index on both storages, kept in step on every write and delete. Memory is searched directly: its old full-text index covers only the memory format before memory moved into the database, so it is not reused (research R3).
- Agents, pages and commands are known to the WebUI already and are searched there; every other kind is searched by the server.
- Recent places are remembered in the browser only (no new server state), up to a small number, and are cleared on sign-out.
- "Last used" for an agent and "when written" for a result are shown in the person's local time, as elsewhere.
- Who can see an agent is decided by the same rules as today; storing sharing as its own list changes only how it is looked up.
- No new permission is added: omnisearch shows only what existing permissions already let a person open.
- Building the index for old messages is a start-up task that logs and retries; if it counts as a migration it is added to the compatibility checklist in #82.
- Only the tables search reads are converted from #122; people, roles, API keys, profiles, providers, custom providers, global settings, turns and jobs stay for #122's later parts. There is no way back to the previous version on the same data; a backup before upgrading is the rollback, as for any pre-1.0 storage change.
- Out of scope for this version: a preview of the selected result, searching the learning journal, searching inside files' contents, asking an agent from the box, meaning-based (semantic) search, search syntax (quotes, `kind:` filters), and searching from Discord or Telegram.
