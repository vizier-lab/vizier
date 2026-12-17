# Research: Learning Journal and Single-stage Dreaming

Findings come from reading the code on `master` at `fc95e144`. Each decision names what it replaces.

## R1. Reflection runs in the agent's own process

**Decision**: `agent_process` (`agents/process.rs`) owns reflection. Its existing loop wakes when the agent's next chat is due and runs the reflection as a background task beside the turns, as a side chat runs today.

**Rationale**: the agent process already has the model, the tools and the knowledge of which chats are busy. Exactly one node owns an agent, so one chat is never reflected on by two nodes (FR-009), with no new message on the bus.

**Limits**: how many reflections run at once, and never two on one chat.

| | Per agent | In total |
|---|---|---|
| App | 1 | 1 |
| Server, default | 1 | 10 on each node |
| Server, set in the config file | `reflection.max_per_agent` | `reflection.max_per_node` |
| Server, set in the environment, wins over the file | `VIZIER_REFLECTION_MAX_PER_AGENT` | `VIZIER_REFLECTION_MAX_PER_NODE` |

```yaml
reflection:
  max_per_agent: 5      # default 1
  max_per_node: 10      # default 10
```

A `ReflectionConfig` in `VizierConfig`, like `subagents` and `triggers`. Both must be at least 1, and a wrong value stops the start with a message. The app builds its own config and sets both to 1 (`app/src-tauri/src/engine.rs`), so one machine, perhaps with a local model, does one at a time. The total is a semaphore in `VizierDependencies`.

The binary reads the two variables in `cli/run.rs`, as it does `VIZIER_BASE_URL`, and passes them through `RunOverrides`; core never reads them. An empty one counts as not given, and one that is not a whole number of at least 1 stops the start with a message that names it.

**In a cluster** every node takes the same `vizier.yaml`, so the variables are how one worker differs from another.
- `max_per_node` depends on the machine, and each worker counts only its own reflections. There is no total for the cluster: workers that share a provider key divide its rate limit between them.
- `max_per_agent` should be the same on every worker, because agents move between them. A difference breaks nothing, since one worker runs an agent at a time.
- Nodes that run no agents ignore both.

With one at a time an agent handles about 120 chats an hour, and with 5 about 600, if a reflection takes 30 seconds (assumed, not measured). Beyond that, learning falls behind but nothing is lost: the chat that waited longest goes first, and a chat that continues while it waits still needs one reflection. When a chat has waited longer than 10 minutes, the log says how many wait and names the setting.

With more than one at once, two reflections may save the same lesson twice. The instruction to search first makes that rare, and dreams merge what is left. That is why the default is 1.

**Alternatives considered**:
- *A fixed number*: either too slow for a busy public agent, or a risk of duplicates for everyone else.
- *A setting on the agent or in Settings*: it depends on the server and its provider's limits, which its operator knows. It can be added later.
- *The scheduler dispatches reflections, as it does dreams*: needs a new request kind, a second owner for the same row and a way to tell the scheduler what is busy.

## R2. A stored due time, and one wake-up per agent

**Decision**: one `learning_progress` row per chat holds how far it was reflected on and when it is next due.

| Event | Effect on `due_at` |
|---|---|
| A turn the agent took part in ends | now + 3 minutes |
| A checkpoint is saved (automatic, `/checkpoint`, `/lobotomy`) | now |
| A reflection starts | cleared |
| A reflection succeeds | kept if a turn set it meanwhile; now if part of the chat is still left; otherwise empty |
| A reflection fails | now + 1 minute, then + 5 minutes; empty after the third failure in a row, until the chat is active again |
| The provider refuses because of a rate limit | now + 5 minutes; not counted as a failure |

**Saving it**: the due time is written in the transaction that finishes the turn, so a crash cannot come between the two. The caller decides whether the turn counts and passes the time to `finish_turn`. Messages the agent only read do not count, so a group that keeps talking without it does not hold off the reflection on its last turn. They are read the next time it takes part.

**Waking up**: the loop keeps one `next_due` in memory and sleeps until then. It is read once at startup, moved earlier when a nearer due time is saved, and read again after each check. An idle agent makes no queries. This is safe because only the owner writes these rows.

**The check**: take the due chats, longest waiting first.
1. Skip a chat with a running or queued turn (`session_is_busy`), or with an open detached script or worker. Look again in 30 seconds. A chat with a checkpoint after its last reflected row is not skipped, since the stretch to read is already closed.
2. If the agent or the node is at its limit, look again when one of the agent's own reflections ends, or in 10 seconds.
3. Claim the row under the agent's fence, then start.

**Rationale**: three minutes stays under the five minutes after which common providers drop a cached prompt. The write is one more statement in a transaction that a turn makes anyway.

**Alternatives considered**:
- *Polling every 30 seconds*: about 33 queries a second for 1,000 agents, nearly all of them finding nothing.
- *Only in memory*: every restart or move to another node loses the chats that wait. Finding them again means comparing the history of each chat with what was reflected on.

**A change to the spec**: an unanswered question no longer keeps a chat from being quiet. A person may never answer one, and then nothing in that chat would ever be learned. Reading the chat does not disturb the question.

## R3. One reflection reads up to the next checkpoint

**Decision**: the stretch to learn from starts after the last reflected row and ends at the first checkpoint after it, or at the newest row. The model is given the conversation from the checkpoint before that stretch, with its handover, up to the end of the stretch. If more is left, the chat is due again at once.

**Rationale**: this is the conversation as the agent had it (FR-007a). It always fits the context window, because automatic checkpoints keep each part below the threshold. Rows are ordered by `session_history.seq`, not by time, so two rows in one millisecond cannot be split wrongly.

**The marker**: the final instruction says up to which message the chat was already reflected on (its time and first words). Nothing is inserted into the conversation itself, because that would break the cached prompt from that point on.

A stretch in which the agent did not take part (only messages it read silently) is left until it does (FR-014).

## R4. The prompt is the chat's own prompt

**Decision**: system prompts, tool definitions, pruning and replayed history are built exactly as for the next turn of that chat (as `side_chat` does), followed by one reflection instruction. The agent's chat model is used.

**Rationale**: the prefix is identical, so the provider can serve it from its cache. Agents call tools from sandboxed scripts, so the tool definitions the model sees do not change with what a script may reach. Limiting reflection therefore costs no cache.

**Limit**: a message may choose another model for itself. Reflection on such a chat uses the agent's own model and finds no cache.

## R5. Reflection gets the dream's tools

**Decision**: one shared list, renamed `LEARNING_TOOL_NAMES`, for reflections and dreams, plus `memory_edit`. A new channel `VizierChannelId::Reflection(Box<VizierSession>)`, with the reflection id as topic, carries the limit, the usage activity and the author of each change. `ToolContext::in_dream` becomes `in_learning` where it stands for this limit.

**Rationale**: the list already allows what FR-010 and FR-012 need (memory, skills, functions, scheduling, reading and keeping the chat's files) and already leaves out sending messages, asking questions, shell, addons and MCP (FR-013). Keeping files and scheduling follow-ups moved here because only reflection reads the chat now. "Leave new skills to the dream" is an instruction, not a lock.

**Alternatives considered**: a second, smaller list. Rejected: two lists to keep in step, for limits the user does not want.

## R6. Who writes the journal entry

**Decision**: the engine, not a tool. The model ends with two short lists, `Learned` and `Noticed`. The engine saves the entry from them and from the changes it recorded itself.

| Changes recorded | Lists | Result |
|---|---|---|
| none | empty, or a reply without the headings | no entry |
| none | at least one statement | entry |
| some | any | entry; without a `Learned` list, its text is "Changed N things" |

Changes are recorded where they happen, in a `learning_change` row: for memories and functions in the same transaction as their revision, for skills and tasks right after the save.

**Rationale**: an entry cannot be forgotten by the model, and its links cannot name a change that was not made (FR-016). The same rows lead from a memory's version back to its entry (FR-032b), so no column is added to the revision tables.

The entry and the progress are saved in one fenced transaction. A crash before it leaves the chat due under the **same** reflection id, so the retry is told what it already changed (FR-008, SC-003).

## R7. Dreaming becomes one stage

**Decision**: `DreamScheduler` loads the unreviewed entries written before the cycle began, oldest first, in batches of at most 40 entries or 24,000 characters. Each batch is one turn on the dream channel with the new stage `Review`. When a batch's turn answers, its entries are marked reviewed by this cycle. The first batch that fails ends the cycle and leaves the rest unreviewed.

- **Nothing to review**: the schedule's anchor still moves, so a dream skipped at 3:00 does not start at 10:00 when the first entry appears.
- **Dream now** and `/dream` count unreviewed entries before they start, and say so when there are none.
- **A failed cycle** saves a dream journal entry marked as failed. Today a failure is only visible because an extraction has no consolidation.
- **Removed**: both old prompts, the checkpoint of every chat before a dream, `extraction_source`, `write_dream_journal` (no script could reach it) and `read_dream_journal`, replaced by `read_learning_journal`. The removed names go in `RETIRED_TOOL_NAMES`.
- **Kept**: the stage values `extraction` and `consolidation`, so old journal entries and usage rows still read.
- **Status**: `DreamStatus` is `Idle` or `Reviewing`. A stored old value already falls back to `Idle`.

**A side effect**: the results of scheduled tasks and triggers reach memory only when a dream looks at their runs. A dream still can, but it now runs only when a chat left something to review. An agent that only runs tasks and never chats therefore stops dreaming. This follows from FR-024; reflecting on task and trigger runs is out of scope and could be added later.

Running out of steps counts as success: the dream answers with what it has, and repeating the same batch every night would not end better.

## R8. Editing one piece of a memory

**Decision**: `memory_edit(bundle?, path, old_text, new_text)`. It goes through `write_memory_inner`, which is given either a whole body or an edit and resolves the edit inside its transaction, under the agent lock. Title and tags stay. Text must match exactly and occur once.

**Rationale**: that function is the only write path, so limits, links, history and passages apply unchanged (FR-029). Resolving the edit in the transaction closes the gap between reading and writing, so a person's change in between cannot be overwritten.

## R9. Settings and upgrade

**Decision**: `AgentConfig.reflection_enabled: Option<bool>`. A stored agent without it reflects if `dream_enabled` is on (FR-031). Creating an agent stores `true` unless the request says otherwise. Saving an existing agent stores the resolved value, so turning dreams off later does not turn reflection off with it.

A `learning_since` time per agent says where reflection starts (FR-035). It is set:
- at the first start after the upgrade, to the last dream, or to now if there was none. Chats active since the last dream get a due row then, so nothing between the last dream and the upgrade is missed
- to now, each time reflection is turned on

**Rationale**: no data migration, and no conversation from a time when reflection was off is read later. The fallback and the upgrade step are added to #82.

## R10. Which chats

**Decision**: a positive list on the channel: WebUI, app, Discord, Telegram and WhatsApp conversations.

**Correction**: dreams exclude channels by name today, and the list misses consultations, so dreams do read them. They are conversations between agents, and the consulting agent reflects on its own side. The spec leaves them out, and its wording was corrected.

## R11. The Learning page

**Decision**: one list endpoint returns reflections and dreams merged, newest first, with a time cursor. The page replaces `/:agentId/dream`, which redirects and keeps its `cycle` parameter.

**Access**: as for dreams today, which the server allows to people who may edit the agent. For each entry the server checks with the existing topic access rules whether the reader may open the chat. If not, or if the chat is gone, the entry is sent with neither title nor link.

**Design**: [the mockup](../../design/mockups/learning-page.html), approved on 2026-12-17.
- Sections are days. A row leads with the first lesson, the chat below it, and opens in place. A dream is a row in the same list, marked with a moon.
- A lesson may take two lines. This is an exception to the one-line rows of `DESIGN.md`, which gets it in the same change.
- The night strip is gone. Its endpoint stays, since others may use the API.
- Config has two rows, "Learn from each chat" and "Tidy its memory in dreams". The same two are in agent creation.
- A version made by a reflection reads "After a chat" in a memory's history, and opens its entry.
- The mockup marks one change of a dream as "Merged". The server only knows updated, removed and new, so the page says those.

## R12. Testing without a real model

**Decision**: Rust tests use a scripted model, as today. For the running binary, the dummyplug protocol gets one addition: in a reflection or a dream, dummyplug answers with the newest fenced `on_reflection` or `on_dream` block it finds in the conversation or the entries. Without one it answers `Nothing to record.`

**Rationale**: reflection starts by itself, so a test has to place its script in the chat beforehand. Existing scripts keep working, as the protocol requires.

How well a model judges what is worth saving is checked with a small set of sample conversations against a live model, marked as such in the quickstart.
