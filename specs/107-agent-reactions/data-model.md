# Data Model: Agent Reactions

## Reaction (`message_reaction`)

| Column | Notes |
|---|---|
| `history_uid` | the message; deleted with it, as today |
| `reactor_kind` | new: `person` (default, every existing row) or `agent` |
| `reactor_id` | username, platform user id, or agent id |
| `reactor_name` | display name, optional |
| `emoji` | at most 64 bytes |
| `added_at` | first add wins |

Primary key: `(history_uid, reactor_kind, reactor_id, emoji)`.

**Migration**: SQLite rebuilds the table in one transaction when `reactor_kind` is missing.
PostgreSQL `0038` adds the column and replaces the primary key. Both get an entry in #82.

`ReactionEntry` (API, frames) gains `kind`, defaulting to `person` when absent. `Reactor` gains the
same; `remove_reaction` matches on it.

## Rules

| Reactor | Target | Else |
|---|---|---|
| person | an agent's `message` or `audio_reply` | ignored, as today |
| agent | a person's `chat`, `audio_chat`, `prompt` or `audio_prompt` request in that conversation | refused |

Agent writes are fenced on `agent:{id}`. People's writes stay unfenced, as today.

## Turn state (in memory, on `ToolContext`)

- `turn_message`: uid of the person's message that started the turn, if any.
- `standing`: `(sent_at, emoji)` pairs this turn added and has not removed. Non-empty means an empty
  finish is accepted.
