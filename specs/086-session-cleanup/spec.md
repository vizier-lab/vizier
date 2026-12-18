# Feature Specification: Automatic Cleanup of Old Conversations and Files

**Feature Branch**: `086-session-cleanup`

**Created**: 2026-12-18

**Status**: Draft

**Input**: User description: "currently old convo and session files will built up over time, i want a garbage collection mechanism that automatically delete those, i want it to be configurable via webui setting for app edition, and configurable via config file for server edition"

## Clarifications

### Session 2026-12-18

- Q: What are the defaults? → A: Cleanup is off by default, on new and upgraded installs alike. Nothing is deleted until the owner turns it on.
- Q: When does the first cleanup happen after it is turned on? → A: One full period later. A period of 30 days means cleanup first runs on day 30 after it was turned on, then every 30 days after that. Turning it on never deletes anything right away.
- Q: Can a person start a cleanup themselves? → A: Yes, on top of the automatic cycle: from WebUI Settings ("Clean up now") on both editions, and from a `vizier cleanup` command on a server.
- Q: Who may use cleanup in the WebUI? → A: Only people whose role has a new install-wide cleanup permission. It deletes other people's conversations, so it is not given to anyone by default except the administrator role.
- Q: What about long-lived channels (Discord, Telegram, other chat platforms, scheduled tasks, triggers, agent-to-agent)? → A: Trim them too: their messages older than the period are removed, the conversation itself stays.

## Background

Today nothing removes old conversations or the files attached to them. A conversation goes away only when a person deletes it by hand, and only WebUI and desktop chats can be deleted that way. Files built up through chat (uploads, generated images, speech, documents, script output) stay in storage until their conversation is deleted. Some files are never tied to any conversation at all (an upload that was never sent, a live-voice reply recording) and so are never removed, even by a manual delete.

On a long-running install this means storage only grows. This feature adds a cleanup, off by default, that once turned on removes what nobody has used for a set period, on a regular cycle and on demand, using the same rules a manual delete already follows.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Old conversations clean themselves up (Priority: P1)

An owner turns on conversation cleanup with a period of, say, 90 days. Nothing happens that day. On day 90, and every 90 days after, the cleanup deletes every WebUI or desktop conversation that nobody has written in for more than 90 days, together with everything a manual delete removes (its messages, its files, its pages, its share links).

**Why this priority**: This is the core ask. Conversations and their files are what builds up, and this alone stops the growth.

**Independent Test**: Turn on conversation cleanup with a 1-day period, have one conversation quiet for more than a day and one active today, advance past day 1, and confirm only the quiet one and its files are gone.

**Acceptance Scenarios**:

1. **Given** cleanup is off (the default), **When** any amount of time passes, **Then** no conversation or file is ever deleted by cleanup.
2. **Given** the owner turns on conversation cleanup with a 30-day period today, **When** days 1 to 29 pass, **Then** nothing is deleted, even conversations already quiet for a year.
3. **Given** the same, **When** day 30 arrives, **Then** cleanup runs and deletes every conversation whose last message is more than 30 days old; the next run is on day 60.
4. **Given** a run, **When** a conversation's last message is 10 days old, **Then** it is unchanged.
5. **Given** a run, **When** an old conversation has a turn still running or queued, **Then** it is skipped and considered again on the next run.
6. **Given** cleanup is on, **When** the owner turns it off, **Then** no further runs happen and the countdown is discarded; turning it back on starts a new full period.

---

### User Story 2 - Clean up now (Priority: P1)

The owner doesn't want to wait for the next cycle. In Settings they press "Clean up now". They are shown how many conversations, messages and files it will remove and how much space it frees, and confirm. The cleanup runs straight away with the current periods and they see the result. The automatic cycle keeps its own schedule.

**Why this priority**: Lets an owner reclaim space the moment they notice it, and see exactly what a period would remove before trusting the automatic cycle.

**Independent Test**: With cleanup off, set a period, press "Clean up now", check the preview counts, confirm, and verify exactly those items are gone.

**Acceptance Scenarios**:

1. **Given** periods are set, **When** the owner presses "Clean up now", **Then** they see what will be removed before anything is deleted, and nothing is deleted if they cancel.
2. **Given** the owner confirms, **When** the run finishes, **Then** they see what was removed and what was skipped, and the date of the next automatic run is unchanged.
3. **Given** cleanup is off, **When** the owner runs it now, **Then** it uses the periods shown on the page, and the automatic cycle stays off.
4. **Given** a cleanup is already running, **When** the owner presses "Clean up now", **Then** they are told one is in progress and no second run starts.

---
5. **Given** a person whose role lacks the cleanup permission, **When** they open Settings, **Then** they don't see the cleanup section, and a request to run a cleanup is refused.

---

### User Story 3 - Files expire sooner than the chat they belong to (Priority: P2)

Files take far more space than text. The owner can turn on file cleanup with its own, usually shorter, period, for example 30 days, so a chat's files are cleared once the chat has been quiet that long while the text stays. It is the existing "clear files" action on a conversation, applied automatically. Each run also removes files no conversation uses at all (uploads never sent, live-voice reply recordings, leftovers of earlier failures) that are more than a day old.

**Why this priority**: Gives most of the space back while keeping chat history readable. Independent of Story 1: an owner can clear files and keep every conversation forever.

**Independent Test**: Turn on file cleanup only, with a 1-day period; after day 1, confirm a quiet conversation's messages remain and its files are cleared the same way a manual "clear files" does.

**Acceptance Scenarios**:

1. **Given** file cleanup is on with 30 days, **When** its run comes and a conversation's last message is 31 days old, **Then** its files are removed and its messages remain.
2. **Given** a file is also used by a conversation that is kept, **When** the first conversation's files are cleared, **Then** the shared file stays.
3. **Given** a file cleanup run, **When** an upload that no message uses is more than a day old, **Then** it is removed; an upload made a few minutes ago is kept.
4. **Given** conversation and file cleanup are both on with different periods, **When** time passes, **Then** each runs on its own cycle.

---

### User Story 4 - Desktop owner sets it in Settings (Priority: P2)

On the desktop app, the owner opens Settings and finds a cleanup section: a switch and a period for conversations, a switch and a period for files, the date of each next run, the last run's result, and "Clean up now". Changes apply without restarting the app.

**Why this priority**: The desktop app has no config file the owner is expected to edit; without this, desktop owners can't use the feature.

**Independent Test**: In the desktop app, turn on file cleanup, check the shown next-run date is one period away, restart the app, and confirm the date is unchanged.

**Acceptance Scenarios**:

1. **Given** the desktop app, **When** the owner opens Settings, **Then** both switches are off by default and the page says nothing will be deleted.
2. **Given** the owner turns a cleanup on, **When** they save, **Then** the page shows its next run date, one period from now.
3. **Given** the owner changes the period of a cleanup that is on, **When** they save, **Then** the countdown restarts from now with the new period, and the page shows the new date.
4. **Given** the app is closed when a run is due, **When** it is next opened, **Then** the due run happens shortly after start.

---

### User Story 5 - Server operator sets it in the config file (Priority: P2)

On a server install, the operator turns cleanup on and sets the periods in the config file. In the WebUI, people with the cleanup permission see the settings read-only with a note that the server's configuration sets them, see the next run dates and the last result, and can use "Clean up now".

**Why this priority**: Same need as Story 4 for server installs; config-as-file is how servers are already managed.

**Independent Test**: Start a server with conversation cleanup on at 1 day; confirm nothing is deleted at start, a run happens a day later, and the WebUI shows the values read-only.

**Acceptance Scenarios**:

1. **Given** a config with no cleanup section, **When** the server starts, **Then** cleanup is off and the server starts normally.
2. **Given** the operator turns cleanup on in the config and restarts, **When** the server starts, **Then** the countdown starts then, and the first run is one period later.
3. **Given** the operator restarts without changing the cleanup settings, **When** the server starts, **Then** the countdown continues where it was; it is not reset.
4. **Given** an invalid value (zero or negative days, unknown unit), **When** the server starts, **Then** it refuses to start with a message naming the setting.
5. **Given** a server install, **When** a person with the cleanup permission opens the cleanup section in the WebUI, **Then** the values are shown but cannot be edited there, and "Clean up now" is available.

---

### User Story 6 - Operator runs cleanup from the command line (Priority: P3)

On a server, an operator with shell access to the machine runs `vizier cleanup` against the running server. With `--dry-run` it prints what a run would remove (conversations, messages, files, space) and deletes nothing. Without it, it runs the cleanup straight away, like "Clean up now", and prints the result.

**Why this priority**: Lets operators who don't use the WebUI, or who script maintenance, run and inspect cleanup. The WebUI button already covers everyone else.

**Independent Test**: Start a server with periods set, run `vizier cleanup --dry-run` and check the counts match what `vizier cleanup` then removes.

**Acceptance Scenarios**:

1. **Given** a running server with periods set, **When** the operator runs `vizier cleanup --dry-run`, **Then** it prints what would be removed and nothing is deleted.
2. **Given** the same, **When** they run `vizier cleanup`, **Then** the cleanup runs now, the result is printed, and the next automatic run is unchanged.
3. **Given** no period is set for either cleanup in the config, **When** they run `vizier cleanup`, **Then** it says there is nothing to clean up and deletes nothing.
4. **Given** no server is running, **When** they run `vizier cleanup`, **Then** it says so and exits with an error.
5. **Given** a cleanup is already running, **When** they run `vizier cleanup`, **Then** it says one is in progress and starts no second run.

---

### Edge Cases

- **Several nodes (Fleet):** a run happens once for the whole install, never on every node at once.
- **Running work:** a conversation with a running or queued turn, a running detached script or a running subagent is skipped and retried on the next run, never interrupted.
- **Learning not yet done:** a conversation whose after-chat learning has not run yet is skipped until it has, unless learning is off for that agent. What was learned from a chat is kept after the chat is deleted, as with a manual delete.
- **Shared conversations:** share links to a deleted conversation stop working, the same as with a manual delete.
- **Artifacts and apps:** files promoted to artifacts, agent memory and app files are never touched.
- **Usage records:** usage and cost history is kept.
- **Storage errors:** if a file can't be removed, the failure is logged and retried on the next run; one failure doesn't stop the rest of the run.
- **Large backlog:** a run works in bounded batches so the install stays responsive. If it hits its time budget it carries on at the next daily check rather than waiting a full period.
- **Install off at the due time:** a missed run happens shortly after the next start, once; missed cycles are not run several times over.
- **Trimmed platform channels:** after a trim, the agent no longer sees or recalls the removed messages in that channel; the messages themselves stay on Discord or Telegram, which cleanup never touches. A trimmed channel that is idle longer than the period ends up with no stored messages but is not removed.
- **A turn running in a long-lived channel:** messages older than the period are still trimmed; only the messages of the running turn are left alone.
- **Clock jumps:** a run is due once its date has passed, so a clock change shifts a run by at most the size of the jump.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Cleanup MUST be off by default on every install, new or upgraded. While it is off, nothing is deleted except by "Clean up now".
- **FR-002**: There MUST be two independent cleanups, each with an on/off switch and a period in days: conversation cleanup and file cleanup.
- **FR-003**: When a cleanup is turned on, its first automatic run MUST be one full period later, then every period after that. Turning a cleanup on MUST NOT delete anything right away.
- **FR-004**: Changing the period of a cleanup that is on MUST restart its countdown from the time of the change. Turning a cleanup off MUST discard its countdown.
- **FR-005**: The countdown MUST survive restarts. On a server, a restart with unchanged settings MUST keep the countdown; a changed setting counts as a change made at that start.
- **FR-006**: A run of conversation cleanup MUST delete every WebUI or desktop conversation whose last message is older than the period, removing exactly what a manual delete of that conversation removes today.
- **FR-007**: Conversations that are one long stream rather than separate chats (Discord, Telegram and other chat-platform channels, scheduled tasks, triggers, agent-to-agent) MUST NOT be deleted as a whole; a run of conversation cleanup MUST instead remove their messages older than the period, together with what hangs off those messages (reactions, platform message links, files only those messages use). Newer messages stay and the conversation keeps working.
- **FR-008**: A run of file cleanup MUST clear the files of every conversation whose last message is older than the period, with the same result as the existing manual "clear files" action, keeping the messages.
- **FR-009**: A run of file cleanup MUST also remove files no conversation uses that are more than 24 hours old.
- **FR-010**: Cleanup MUST NEVER remove a file still used by a conversation that is kept.
- **FR-011**: Cleanup MUST skip, and retry on the next run, any conversation with a running or queued turn, running detached script or running subagent.
- **FR-012**: Cleanup MUST NOT delete a conversation whose after-chat learning is still pending for an agent with learning on.
- **FR-013**: Cleanup MUST NOT touch artifacts, agent memory, app files, learning journal entries or usage records.
- **FR-014**: A person with the cleanup permission MUST be able to start a cleanup now. Before it runs they MUST see how many conversations, messages and files it would remove and the space it would free, and confirm. It uses the current periods for whichever kinds are set, whether or not the automatic cycle is on, and does not move the next automatic run.
- **FR-015**: Only one cleanup run MUST happen at a time across the whole install, whether started automatically or by hand.
- **FR-016**: On the desktop app, a person with the cleanup permission MUST be able to view and change both cleanups from WebUI Settings; changes take effect without a restart.
- **FR-017**: On a server, both cleanups MUST be set in the config file; the WebUI MUST show them read-only to people with the cleanup permission, with a note that the server's configuration sets them.
- **FR-018**: An invalid value in the server config MUST stop startup with a message naming the setting.
- **FR-019**: Settings MUST show, for each cleanup, whether it is on and the date of its next run, and the result of the latest run: when, whether it was automatic or manual, conversations deleted, conversations whose files were cleared, messages trimmed, files removed, space freed, items skipped and why, errors.
- **FR-020**: A run MUST work in bounded batches within a time budget; unfinished work continues at the next daily check.
- **FR-021**: A run due while the install was off MUST happen once, shortly after the next start.
- **FR-022**: Every deletion MUST be logged with the agent and conversation it belonged to.
- **FR-023**: There MUST be a new install-wide role permission for cleanup. Only holders may see the cleanup section, preview or start a run from the WebUI, and (desktop) change the settings; everyone else is refused. New installs and upgrades give it to the administrator role only; other roles get it only when an administrator adds it.
- **FR-024**: A server MUST offer a `vizier cleanup` command that talks to the running server on the same machine: `--dry-run` prints what a run would remove and deletes nothing; without it, it runs a cleanup now with the same rules and result as "Clean up now" and prints the result. It is available to whoever can already control the local server from the command line (as with stopping it), and exits with an error when no server is running or a run is already in progress.

### Key Entities

- **Cleanup settings**: install-wide; for conversations and for files, an on/off switch and a period in days. Desktop: the app's settings. Server: the config file.
- **Cleanup schedule**: for each cleanup that is on, when it was turned on or last changed and when its next run is due. Stored with the install so it survives restarts.
- **Cleanup run**: one execution; automatic, from the WebUI or from the command line, who started it if from the WebUI, start and end time, what was removed, skipped and failed, space freed.
- **Conversation**: a chat of one agent; its age is the time of its last message.
- **Conversation file**: a file linked to one or more conversations; removed only when no kept conversation still uses it.
- **Orphan file**: a stored upload or recording no conversation uses.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On an install where cleanup was never turned on, 0 conversations or files are removed by it, ever (verified by automated tests, including after upgrade).
- **SC-002**: After turning a cleanup on, 0 items are removed before one full period has passed, unless the owner runs it by hand.
- **SC-003**: Every conversation quiet for longer than the period, and not blocked by running work or pending learning, is gone after the first run that follows, and 0 conversations newer than the period or files still in use are removed.
- **SC-004**: With both cleanups on, storage used by conversations and their files stops growing on an install with steady daily activity: from one period after turning on, it stays within 10% of its level a period earlier.
- **SC-005**: An owner can find the cleanup settings, see what "Clean up now" would remove, and run it in under 1 minute without reading documentation.
- **SC-006**: A run over 10,000 old conversations does not make chat replies noticeably slower for people using the install at the same time.

## Assumptions

- "Old" means time since the conversation's last message, not since it was created.
- Periods are whole days; the automatic runs are checked once a day, so a run happens on its due day, not at an exact hour.
- Settings are install-wide, not per agent or per person.
- There is no "keep this conversation forever" pin and no trash or undo in this version; the preview before "Clean up now" and the full-period delay after turning cleanup on are the safeguards.
- On the desktop, the person running the app is the administrator and holds the cleanup permission; on a server, holders can see the settings and run a cleanup now, and only the config file changes them.
- The command line exists for servers only; the desktop app uses its Settings page.
- Cleanup reuses the manual delete and "clear files" rules, so there is one definition of deleting a conversation or its files.
- The existing fixed purges (notifications after 30 days, trigger payloads after 3 days, expired connect codes) are unchanged.
- Server log files, app snapshots and other workspace files outside conversations are out of scope.
- The settings section follows the design-first rule: mocked up and approved before UI code is written.
