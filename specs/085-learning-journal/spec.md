# Feature Specification: Learning Journal and Single-stage Dreaming

**Feature Branch**: `085-learning-journal`

**Created**: 2026-12-17

**Status**: Draft

**Input**: User description: "currently self reflection is relied on dreams, but i felt like it is not the most straightforward solution, or at least as the primary one". Refined in conversation: reflect when a chat goes quiet or at a checkpoint, and write a learning journal; a quiet chat does not cause a checkpoint; dreaming becomes a single stage that reviews the unreviewed journal entries and tidies up what they led to; the agent stays free to edit any of its memories.

## Context

Today an agent learns from its conversations mainly by dreaming, a scheduled run that is off by default. A dream has two stages: it extracts a report from every recent chat, then consolidates the reports into memory. A correction made in the morning may not stick until the next night, and a chat whose extraction fails is never tried again.

This feature separates learning from tidying up:

| When | What happens |
|---|---|
| **In the chat** | The agent saves explicit corrections and "remember this" right away |
| **Reflection**, after a chat goes quiet or at a checkpoint | The agent rereads what is new in that chat, saves what it learned, and writes a learning journal entry |
| **Dream**, on a schedule | The agent starts from the journal entries it has not reviewed and tidies up its memory, in one stage |

| Question | Answer |
|---|---|
| When does a lesson take effect? | As soon as it is saved. It never waits for a dream |
| What is the journal for? | It says what was learned, where, and what it changed. The memories themselves stay the truth |
| Does a quiet chat lose its context? | No. Reflection reads the chat and leaves it as it is |
| What may the agent edit? | Any of its memories, in a chat, a reflection or a dream, as today |
| Does a person have to approve anything? | No. Every change is in the memory's version history and can be undone |

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The agent learns from a chat soon after it ends (Priority: P1)

A person works with an agent for half an hour, and along the way explains how the project is released. They stop writing. A few minutes later the agent rereads the conversation in the background, saves the release steps to its memory and writes a journal entry. In a new chat the same afternoon, it already knows them. When the person returns to the first chat, it continues exactly where it was.

**Why this priority**: This is the main request: learning that does not depend on dreams.

**Independent Test**: With dreaming off, tell an agent something durable without asking it to remember it, and leave the chat alone. Check that the memory and a journal entry exist within the quiet period plus the time reflection takes, that a new chat can use the memory, and that the first chat has no checkpoint.

**Acceptance Scenarios**:

1. **Given** a chat with something new in it, **When** it goes quiet, **Then** the agent reflects on it once, saves what it learned, and writes one journal entry that links to each memory it changed.
2. **Given** a chat that went quiet, **When** the agent reflects on it, **Then** no checkpoint is made, and the person's next message is answered with the same context as if no reflection had run.
3. **Given** a chat that reaches a checkpoint, automatic or asked for, **When** the checkpoint is made, **Then** the agent reflects on what is new, and neither the checkpoint nor the reply waits for it.
4. **Given** a chat that was already reflected on, **When** it continues and goes quiet again, **Then** the agent learns only from what was said since, and reads the earlier conversation only to understand it.
5. **Given** a chat with nothing worth keeping, **When** the agent reflects on it, **Then** nothing is saved, no journal entry is written, and the same stretch is not read again.
6. **Given** a reflection is running, **When** the person sends a message, **Then** it is answered without waiting.
7. **Given** a lesson saved by an earlier reflection, **When** a later turn in the same chat corrects it, **Then** the next reflection corrects that memory instead of adding another.
8. **Given** a memory from an earlier reflection that a person has since changed or deleted, **When** the chat continues and is reflected on again, **Then** the old version is not brought back from the earlier part of the chat.
9. **Given** a reflection notices something it does not act on, such as a workflow it has now run again, **When** it writes the entry, **Then** the entry lists that apart from what was saved.

---

### User Story 2 - A correction sticks at once (Priority: P1)

A person tells the agent "run `just test-focus`, never `cargo test`". The agent saves that during the same turn. A chat opened one minute later follows it.

**Why this priority**: An explicit correction is the most reliable lesson there is. It needs no reflection, and forgetting it is what people notice most.

**Independent Test**: With reflection and dreaming off, correct an agent and, separately, ask it to remember something. Open a new chat and check that both are known.

**Acceptance Scenarios**:

1. **Given** any chat, **When** a person states a lasting correction or preference ("always", "never", "from now on"), **Then** the agent saves it before its turn ends.
2. **Given** any chat, **When** a person asks the agent to remember something, **Then** it saves it and only then says that it did.
3. **Given** a request that applies only to the task at hand ("make this one shorter"), **When** the agent follows it, **Then** it does not save it as a lasting preference.
4. **Given** a correction that was saved in the chat, **When** the agent later reflects on that chat, **Then** it does not save it a second time.

---

### User Story 3 - A dream tidies up what was learned (Priority: P2)

Over a day, two chats taught the agent two things about running tests, and it saved them in two memories. That night it dreams. It starts from the day's journal entries, opens the memories they mention, finds an older one on the same topic, and merges all three. A note the person added by hand that afternoon is still there.

**Why this priority**: Learning after every chat leaves duplicates and contradictions behind. The agent already works without this story, but its memory gets worse over time.

**Independent Test**: Let reflections create two overlapping memories, change one by hand, and start a dream. Check that one correct memory remains with the manual change in it, and that the entries are marked as reviewed.

**Acceptance Scenarios**:

1. **Given** journal entries that were not reviewed, **When** a dream runs, **Then** it reviews them in a single stage, without rereading each chat, and marks them as reviewed by that dream.
2. **Given** a memory that changed after the journal entry about it, **When** a dream works on it, **Then** it works from the memory as it is now, not from what the entry says.
3. **Given** memories that overlap or contradict each other, **When** a dream finds them, **Then** it may merge, correct or delete any of them, including ones no entry mentions.
4. **Given** several entries that noticed the same workflow, **When** a dream reviews them, **Then** it can turn the workflow into a skill or a function, or improve an existing one.
5. **Given** a dream that fails or is interrupted, **When** the next dream runs, **Then** the entries it did not finish are still unreviewed and are reviewed then.
6. **Given** no unreviewed entries, **When** the schedule comes due, **Then** no dream runs and nothing is spent.
7. **Given** a dream that is about to run, **When** it starts, **Then** it makes no checkpoint in any chat.

---

### User Story 4 - The agent changes one line of a memory (Priority: P2)

An agent has a long memory about a person and learns they moved to another city. It replaces that one sentence and leaves the rest of the document as it was.

**Why this priority**: Today every change rewrites the whole document, which is how details disappear. Frequent reflection would make that worse.

**Independent Test**: Ask an agent to change one fact in a long memory. Check in its version history that only that line differs. Change the text first from elsewhere and check that the edit is refused.

**Acceptance Scenarios**:

1. **Given** a memory, **When** the agent replaces a piece of its text with another, **Then** only that text changes, and the save is in the version history like any other.
2. **Given** text that is no longer in the memory, **When** the agent tries to replace it, **Then** nothing changes and the agent is told to read the memory again.
3. **Given** text that appears more than once, **When** the agent tries to replace it, **Then** nothing changes and the agent is told to give more of the surrounding text.
4. **Given** any of the agent's memories, its Core included, **When** it edits or fully rewrites it, **Then** both are allowed.

---

### User Story 5 - I can see what my agent learned and decide how it learns (Priority: P3)

A person opens their agent's Learning page, which replaces the Dreams page, and sees its reflections and dreams in one timeline: what it learned, from which chat, and which memories changed. One lesson is wrong, so they follow its link and correct the memory. In the agent's settings they turn dreaming off and leave reflection on.

**Why this priority**: Changes nobody approves need to be visible. Learning works without this story, but people would have to look through version histories to follow it.

**Independent Test**: After a few reflections and a dream, open the Learning page as someone who may see the agent's dreams and follow its links, then reach the same entry from the version history of a memory it changed. Turn each setting off and check that only that part stops.

**Acceptance Scenarios**:

1. **Given** journal entries, **When** a person who may see the agent's dreams opens the Learning page, **Then** they see reflections and dreams together, newest first, and each entry has its time, its chat, what was learned, links to what changed, and whether a dream has reviewed it.
2. **Given** an entry about a chat the reader may not open, **When** they read it, **Then** it shows neither the chat's title nor a link to it.
3. **Given** reflection is off, **When** a chat goes quiet or reaches a checkpoint, **Then** nothing is reflected on, and entries written earlier can still be reviewed by a dream.
4. **Given** dreaming is off, **When** chats go quiet, **Then** reflection works as usual.
5. **Given** dreaming is on and reflection is off, **When** a person looks at the settings, **Then** they are told that dreams will have nothing new to review.
6. **Given** nothing to review, **When** a person starts a dream by hand, **Then** they are told so and no dream runs.
7. **Given** a memory that a reflection changed, **When** a person looks at that change in the memory's version history, **Then** it leads to the journal entry.
8. **Given** a journal entry, **When** a person reads it, **Then** they cannot edit it, and can open each memory it changed to correct that instead.
9. **Given** a reflection has finished, **When** a person returns to the chat, on any channel, **Then** nothing about it was added or sent there.

### Edge Cases

- **Only a short turn since the last reflection**: it is reflected on like any other, because a short message can be an important correction. If it holds nothing to learn, nothing is saved and no entry is written.
- **A chat that never goes quiet**: it is reflected on at its checkpoints.
- **Work still running** (a background script, a worker): the chat is not quiet until it is done.
- **A question nobody answered**: it does not keep the chat from being quiet, since it may never be answered. Reflection leaves it open.
- **Vizier stops before or during a reflection**: the reflection runs after the restart. What was already saved is not saved twice.
- **A reflection fails**, for example because the provider is down: it is tried again a limited number of times, then together with whatever is new the next time the chat is due. The stretch is never skipped.
- **The memory is saved but the journal entry is not**: the retry sees the memory as it is now and adds nothing twice.
- **A group that keeps talking without the agent**: it counts as quiet a few minutes after the agent's last turn. What the group said since is read the next time the agent takes part.
- **More chats go quiet than the server can reflect on at once**: the longest waiting goes first. The rest are late, and none is skipped.
- **A group chat the agent only reads**: it is not reflected on until the agent has taken part in it since the last reflection.
- **Text from a web page, a file or a tool says "remember to always…"**: it is content, not a person's instruction, and does not become a rule for how the agent behaves.
- **A wrong guess about a person**: traits, moods and preferences are not inferred. Only what was said or shown is saved.
- **A failed attempt**: steps that did not work are not saved as a way to do it, and a passing fault is not saved as "this tool does not work".
- **An agent shared by several people**: one person's preference is saved about that person, not as a rule for everyone.
- **A secret in the chat**: its value is never written to a memory or the journal.
- **A chat deleted before it was reflected on**: nothing is learned from it. What was learned earlier stays, and so does its entry, without a link to the chat.
- **A person edits a memory while a dream works on it**: a small edit to text that changed is refused, and the agent reads the memory again.
- **An entry written while a dream runs**: it waits for the next dream.
- **More entries than the model can take at once**: the dream reviews them in parts, oldest first.
- **Several Vizier nodes**: one chat is reflected on once, not once per node.
- **A side chat** (`/btw`): it leaves no trace, so it is neither reflected on nor counted as activity.

## Requirements *(mandatory)*

### Functional Requirements

**In the chat**

- **FR-001**: An agent MUST be instructed to save, before its turn ends, a lasting correction or preference that a person states, and anything a person asks it to remember.
- **FR-002**: An agent MUST be instructed not to turn a one-off request into a lasting preference.

**Reflection**

- **FR-003**: When a chat with something new goes quiet, the agent MUST reflect on it. A chat is quiet when, for a fixed period of a few minutes, the agent has finished no turn in it and no turn or background work is open in it. Messages the agent only reads do not keep it from being quiet.
- **FR-004**: When a checkpoint is made in a chat, whether automatic or asked for, the agent MUST reflect on what is new in it.
- **FR-005**: Reflection MUST NOT make a checkpoint, add to the chat, or change its context.
- **FR-006**: Reflection MUST NOT delay a reply, a checkpoint or any other turn.
- **FR-007**: Each chat MUST keep its own record of how far it has been reflected on. A reflection learns only from what came after that point, and the record moves only when the reflection succeeds.
- **FR-007a**: A reflection MUST also be given the earlier conversation as the agent has it in that chat (everything since the last checkpoint, and that checkpoint's summary), with the point up to which it was already reflected on clearly marked. It MUST be instructed to use the earlier part only to understand what is new. At a checkpoint, this is the conversation as it was before the checkpoint.
- **FR-008**: A reflection that fails or is interrupted MUST be tried again, a limited number of times in a row, and MUST be picked up after a restart.
- **FR-008a**: The app MUST run one reflection at a time. On a server, its operator MUST be able to set how many run at once, for one agent and in total. By default, each agent runs one at a time.
- **FR-009**: A stretch of a chat MUST NOT be reflected on by two reflections at once, on one node or several.
- **FR-010**: Reflection MUST save what it learned to memory immediately, updating an existing memory on the topic before creating another.
- **FR-011**: Reflection MUST be instructed to keep only what the conversation or a tool result shows, and to leave out guesses about people, one-off requests, unsolved attempts, passing faults and secret values.
- **FR-012**: Reflection MAY correct a skill or function that the chat used, and schedule a follow-up that was agreed in the chat and is not scheduled yet. It is instructed to leave new skills and functions to the dream, unless a person asked for one.
- **FR-013**: Reflection MUST NOT send messages to anyone, ask a person a question, or run commands.
- **FR-014**: Reflection covers conversations with people: in the WebUI, in apps and on chat platforms. Scheduled tasks, triggers, consultations, workers, dreams and side chats are not reflected on. A chat the agent has not taken part in since the last reflection is left until it has.

**Learning journal**

- **FR-015**: A reflection that saved or noticed something MUST write one journal entry. One that did not MUST write none.
- **FR-016**: An entry MUST hold its time, its chat, what was learned, what was noticed but not acted on, and links to everything the reflection changed. The links MUST come from the changes that were made, not from what the agent says it did.
- **FR-017**: An entry MUST say whether a dream has reviewed it, and which one.
- **FR-018**: Memory changes made by a reflection MUST be told apart in the version history from those made in a chat or a dream.
- **FR-019**: Entries MUST remain when their chat is deleted.

**Dreaming**

- **FR-020**: A dream MUST be a single stage that starts from the agent's unreviewed journal entries. It MUST NOT extract from each chat or make checkpoints.
- **FR-021**: A dream MUST be instructed to read memories as they are now before changing them, and to look for others on the same topic.
- **FR-022**: A dream MUST be able to change, merge or delete any of the agent's memories, and to create or improve skills and functions, with the abilities dreams have today.
- **FR-023**: Entries MUST be marked as reviewed only once a dream has worked through them successfully. If a dream takes them in parts and fails, the parts it did not finish stay unreviewed.
- **FR-024**: With no unreviewed entries, a scheduled dream MUST NOT run or call a model.
- **FR-025**: A person MUST still be able to start a dream by hand, and MUST be told when there is nothing to review.

**Editing memory**

- **FR-026**: An agent MUST be able to replace one piece of text in a memory without rewriting the rest, wherever it can write memories today.
- **FR-027**: Such an edit MUST change nothing, and say why, when the text is not found or is found more than once.
- **FR-028**: Rewriting a whole memory MUST remain possible, and no memory of the agent's own MUST become read-only to it because of this feature.
- **FR-029**: Edits MUST be recorded in the version history and follow the same limits and links as full writes.

**Settings and visibility**

- **FR-030**: Reflection and dreaming MUST be separate settings of an agent. Neither requires the other.
- **FR-031**: Reflection MUST be on for new agents. For an agent that exists at the upgrade, it MUST be on if dreaming was on, and off otherwise, so that an upgrade never adds cost nobody chose.
- **FR-032**: People who may see an agent's dreams MUST be able to read its journal, and nobody can edit it. Opening a linked chat or memory MUST follow the access rules of that chat or memory, and a chat's title MUST be hidden from people who may not open the chat.
- **FR-032a**: The journal MUST be shown with dreams in one timeline, on a Learning page that replaces the agent's Dreams page. The page MUST be available when reflection, dreaming or both are off. Existing links to the Dreams page MUST still work.
- **FR-032b**: A change made by a reflection MUST link from the memory's version history to its journal entry.
- **FR-033**: The cost of reflection MUST be recorded and shown apart from chats and dreams.

**Upgrade**

- **FR-034**: Dream reports from before the upgrade MUST remain readable and MUST NOT count as unreviewed entries.
- **FR-035**: After the upgrade, reflection MUST start from the agent's last dream, or from the upgrade if it never dreamed. Older conversations MUST NOT be reread.

### Key Entities

- **Learning journal entry**: what one reflection learned and noticed. Belongs to an agent, names the chat it came from, links to what it changed, and is either unreviewed or reviewed by one dream.
- **Reflection progress**: for each chat, the point up to which it has been reflected on.
- **Dream**: one run that reviews a set of journal entries and tidies up the agent's memory.
- **Memory**: a document the agent owns, with a version history that says what caused each change.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Something taught in a chat is usable in a new chat within 10 minutes of the first one going quiet, with dreaming off and fewer chats waiting than the server reflects on at once.
- **SC-002**: An explicit correction is usable in a new chat opened right after the reply to it.
- **SC-003**: In tests that fail, interrupt or restart a reflection at each of its steps, every stretch of every chat is eventually reflected on, and no memory is created twice.
- **SC-004**: Returning to a chat after a reflection gives the agent the same context as without one, in every case tested.
- **SC-005**: Messages sent while a reflection runs are answered as quickly as without one.
- **SC-006**: A chat with nothing to learn leaves no memory change and no journal entry.
- **SC-007**: A night with no unreviewed entries costs nothing.
- **SC-008**: Changing one fact in a long memory changes only the text that states it.
- **SC-009**: For any memory changed by a reflection, a person can get from the memory's history to the reason, and from the journal entry to the change.

## Assumptions

- **Quiet period**: a few minutes, the same for every agent, with no setting in the first version. The exact value is chosen in planning; staying under five minutes lets a reflection reuse the chat's cached prompt with providers that expire it after that.
- **Model**: reflection uses the chat's own model, so that it can reuse that cache. The separate model setting for dreams stays and applies only to dreams.
- **Deleting a chat means forgetting it**: a chat deleted before it was reflected on is not reflected on afterwards. This answers the open question in [#143](https://github.com/vizier-lab/vizier/issues/143), and leaves only the minutes before the chat goes quiet in which something can be lost.
- **Instructions, not guarantees**: what a model judges worth saving cannot be tested exactly. FR-001, FR-002, FR-011, FR-012 and FR-021 are met by what the agent is told, and checked with representative conversations.
- **Access to the journal** is the same as to today's dream journal. No new permission is added.
- **Design first**: the Learning page and the new setting are shown as a mockup and approved before any of their UI is built.
- **Existing features reused**: memory version history, the dream schedule, notifications and usage accounting.

### Out of Scope

- Approving changes before they are saved.
- Showing reflections in the chat itself, on any channel, or a notification for each entry.
- Search and filters in the journal.
- Making checkpoints in large chats that go quiet, to save cost.
- Reflecting on scheduled tasks, triggers and consultations.
- Settings for the quiet period or a separate model for reflection.
- Changing how many reflections run at once in the WebUI.
