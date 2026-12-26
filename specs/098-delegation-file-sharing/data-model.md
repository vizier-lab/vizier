# Data Model: Passing files to subagents and consulted agents

## `subagent.outcome_files` (new column)

Nullable `TEXT` holding JSON. `NULL` on older rows and when an outcome has no files.

| Backend | Change |
|---|---|
| SQLite | `add_column_if_missing(conn, "subagent", "outcome_files", "TEXT")`, listed in #82 |
| PostgreSQL | `0035_subagent_files.sql`, registered in `migrate.rs` |

### `OutcomeFiles`

| Field | Type | Meaning |
|---|---|---|
| `files` | list of `OutcomeFile` | Recorded in the hiring conversation |
| `missing` | list of `MissingFile` | Attached by the helper but not handed over |

`OutcomeFile`: `filename` (as named in the hiring conversation), `mime_type`, `size`.
`MissingFile`: `filename` (as the helper named it), `reason`.

A value that cannot be parsed reads as empty, like `run_choice`.

## `Subagent` and `SubagentSummary`

`Subagent` gains `outcome_files`. `SubagentSummary` gains `files` and `files_missing`, filled only
while the state is `asking` or `answered` and omitted when empty.

## `session_file` (unchanged schema)

| Direction | Conversation | `sender` |
|---|---|---|
| To the helper | `row.worker_session()` | the delegating agent |
| To the delegator | `row.hiring_session` | the helper's agent (`worker_agent()`) |

`file_id` is the original upload's, except for a returned artifact, which gets a new upload.

## In memory only

- **Resolved file**: `filename`, `mime_type`, `size`, `file_id`, looked up in the sender's
  conversation.
- **`TurnEnd::Replied`**: the reply's text and its attachments.

## Transitions

| Transition | `outcome_files` | `session_file` rows |
|---|---|---|
| open → `running` | `NULL` | in the helper's conversation, after opening and before sending |
| `asking`/`answered` → `running` | kept, not shown | in the helper's conversation, after the transition and before sending |
| `running` → `asking` | the question's files | hiring conversation, same transaction |
| `running` → `answered` | the answer's files | hiring conversation, same transaction |
| `running` → `failed`/`timed_out`/`stopped` | not shown | none |

`outcome_seq`, `seen_seq` and `delivered_seq` work as before.

## Validation

- At most 10 files in one message; names repeated in one list count once.
- Every name must exist in the sender's current conversation.
- A receiving conversation never loses or replaces a file.
