# Data Model: Learning Journal and Single-stage Dreaming

Times are milliseconds since the epoch, as in the tables they join with. Both databases get the same shape: SQLite in `init_learning_schema`, PostgreSQL in migration `0025_learning_journal.sql`.

## `learning_progress`

One row per chat. Written by the agent's owner only.

| Column | Type | Meaning |
|---|---|---|
| `agent_id`, `channel`, `topic` | text | Primary key. `topic` is `''` when the session has none |
| `session` | text | The session as JSON, to address it |
| `reflected_seq` | integer, null | Last `session_history.seq` that was reflected on. Null: start at the agent's `learning_since` |
| `due_at` | integer, null | When to reflect next. Null: nothing to do |
| `running` | integer | 1 while a reflection works on it |
| `reflection_id` | text, null | Id of the stretch being worked on. Kept across retries, cleared on success |
| `attempts` | integer | Failures in a row |
| `owner_node`, `owner_token` | text, integer, null | As in every owned row |

Index: `(agent_id, due_at)` where `due_at` is not null, so chats that wait for nothing cost nothing to skip.

```text
            turn ends / checkpoint                    due and quiet
  (none) ───────────────────────────> due ─────────────────────────────> running
                                       ^                                    │
                                       ├──── failed (attempts < 3) ─────────┤
                                       ├──── more of the chat is left ──────┤
                                       └──── interrupted by a restart ──────┤
                                                                            v
                         idle (due_at null) <──── done, or third failure ───┘
```

**Rules**
- Claiming, finishing, failing and releasing call `check_fence` on the agent's scope in their own transaction, with one test each in `fence_tests.rs`.
- `due_at` after a turn is written in the same transaction as `finish_turn`.
- `reflected_seq` moves only in the transaction that finishes a reflection.
- When an agent process starts, rows of that agent still marked `running` go back to due without counting a failure. A drain or a stop releases its row the same way.
- A new turn resets `attempts`. A rate limit does not raise it.
- Deleting a chat deletes its row in `delete_session`. Deleting an agent deletes all of its rows.

## `learning_entry`

One row per reflection that learned or noticed something.

| Column | Type | Meaning |
|---|---|---|
| `id` | text | Primary key: the reflection id |
| `agent_id` | text | |
| `session` | text | The chat as JSON. Stays when the chat is deleted |
| `learned` | text | JSON list of short statements |
| `noticed` | text | JSON list of short statements |
| `created_at` | integer | |
| `reviewed_by` | text, null | The dream cycle that reviewed it |
| `reviewed_at` | integer, null | |

Indexes: `(agent_id, created_at)`, and `(agent_id, created_at)` where `reviewed_by` is null.

**Rules**
- Never edited. Only `reviewed_by` and `reviewed_at` change, once, under the `control` fence.
- Not deleted with its chat. Deleted with its agent.

## `learning_change`

What a reflection changed, recorded where the change is made.

| Column | Type | Meaning |
|---|---|---|
| `reflection_id` | text | The entry's id. The entry may not exist yet |
| `agent_id` | text | |
| `kind` | text | `memory`, `function`, `skill`, `task` |
| `action` | text | `created`, `updated`, `deleted` |
| `bundle` | text | For a memory; otherwise `''` |
| `name` | text | Memory path, function, skill or task name |
| `seq` | integer | The revision, for a memory or function; otherwise 0 |
| `at` | integer | |

Primary key: `(reflection_id, kind, bundle, name, seq, action)`. Index: `(agent_id, kind, bundle, name, seq)`, which leads from a version to its entry.

## Changed types

| Type | Change |
|---|---|
| `VizierChannelId` | `+ Reflection(Box<VizierSession>)`, slug `REFLECTION__{chat slug}`. Not a chat: excluded from conversation lists, session tools and dreams |
| `RevisionTrigger` | `+ Reflection`, stored as `reflection` |
| `RevisionOrigin` | `+ reflection: Option<String>`, used to write `learning_change`, not stored on the revision |
| `CustomToolActor` | `+ Reflection { reflection_id }`, stored in the existing actor columns |
| `UsageActivity` | `+ Reflection`, appended |
| `DreamStage` | `+ Review`. `Extraction` and `Consolidation` are only read (#82) |
| `DreamStatus` | `Idle` or `Reviewing { started_at, cycle_id, total_entries, reviewed_entries }` |
| `DreamJournalEntry` | `+ failed: bool`, default false |
| `AgentConfig` | `+ reflection_enabled: Option<bool>` |

## Keys in `state`

| Key | Meaning |
|---|---|
| `learning_since:{agent_id}` | Nothing before this time is reflected on. Deleted with the agent |
| last dream time (existing) | Now only the anchor of the schedule. The `last_dream` shown to people comes from the newest dream journal entry |
