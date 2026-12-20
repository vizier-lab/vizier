# Data Model: Omnisearch

## Stored

The rule (research R10): a field is a column if anything filters, sorts, joins, constrains, counts or searches on it, or it names a person or an agent; a repeated relation is its own table; JSON only for open-ended content or a group always read and written whole. Names below are the same on both backends; types are SQLite / PostgreSQL.

### `session_history` (two new columns)

| Column | Type | Notes |
|---|---|---|
| `author` | TEXT, null | `person` or `agent`; null when the entry has no searchable text |
| `text` | TEXT, null | the entry's plain text (`SessionHistoryContent::searchable_text()`); null when none, or not filled yet for an old row |

Unchanged: `uid`, `agent_id`, `channel`, `topic`, `timestamp`, `content_type`, `data` (the entry itself stays JSON), `seq`.

Index on `text`:

- **SQLite**: `session_history_fts` — FTS5, `content='session_history'`, `content_rowid='rowid'`, column `text`, tokenizer `unicode61 remove_diacritics 2`; triggers after insert, after delete, and after update of `text`. FTS5 holds only its index.
- **PostgreSQL**: `text_tsv tsvector GENERATED ALWAYS AS (to_tsvector('simple', coalesce(text, ''))) STORED`, GIN index on `text_tsv`.

| Entry | `author` | `text` |
|---|---|---|
| `Request` with `Chat`, `Prompt`, `SilentRead` | person | the text |
| `Request` with `AudioChat`/`AudioPrompt` and a transcript | person | the transcript |
| `Response` | agent | the response text |
| `AssistantMessage` | agent | the text |
| everything else | null | null |

Lifecycle: written in the same `INSERT` by `save_session_history` and `import_session_history`; deleting a session, an agent or Cleanup's trim deletes the rows as today and the index follows; reactions update `data` only; old rows are filled by the background task (R6).

### `session_detail` (rebuilt, no `data`)

| Column | Type | Notes |
|---|---|---|
| `id` | TEXT, primary key | unchanged |
| `agent_id`, `channel`, `topic` | TEXT | unchanged |
| `title` | TEXT, not null | from `VizierSessionDetail.title` |
| `is_thinking` | INTEGER / BOOLEAN, not null, default false | |

Index `(agent_id)` kept. Title search is a per-agent `lower(title) LIKE` (small).

### `task` (rebuilt, no `data`)

| Column | Type | Notes |
|---|---|---|
| `id`, `agent_id`, `slug`, `is_active` | as today | `UNIQUE (agent_id, slug)` added |
| `title` | TEXT, not null | |
| `instruction` | TEXT, not null | |
| `schedule_kind` | TEXT, not null, `CHECK IN ('cron','once')` | |
| `schedule_cron` | TEXT, null | set when `cron` |
| `schedule_at` | INTEGER / BIGINT, null | ms; set when `once` |
| `requester_kind` | TEXT, not null, `CHECK IN ('user','agent')` | `Requester::User` / `Requester::Agent` |
| `requester_id` | TEXT, not null | the person as their channel knows them (`@dani (DiscordId: …)`, a web username), or the agent id |
| `last_executed_at` | INTEGER / BIGINT, null | ms |
| `created_at` | INTEGER / BIGINT, not null | ms, from `Task.timestamp` |

### `agent_trigger` (rebuilt, no `data`)

| Column | Type | Notes |
|---|---|---|
| `id`, `agent_id`, `slug`, `kind`, `is_active`, `created_at` | as today | |
| `title` | TEXT, not null | |
| `instruction` | TEXT, not null | |
| `requester_kind`, `requester_id` | TEXT, not null | as on `task` |
| `delivers_to` | TEXT, null | |
| `awaiting_approval` | INTEGER / BOOLEAN, not null | |
| `settings` | TEXT (JSON) | unchanged: per-kind settings, open by nature |

### `agent_config` (rebuilt, `data` → columns + `settings`)

| Column | Type | Notes |
|---|---|---|
| `agent_id` | TEXT, primary key | |
| `name` | TEXT, not null | |
| `description` | TEXT, null | |
| `owner_id` | TEXT, null | references `user(user_id)` `ON DELETE SET NULL` |
| `avatar_url` | TEXT, null | |
| `provider` | TEXT, not null | |
| `model` | TEXT, not null | |
| `created_at`, `updated_at` | INTEGER / BIGINT | ms; `created_at` from the conversion time for existing agents when unknown |
| `settings` | TEXT (JSON), not null | every other `AgentConfig` field, grouped as today; holds the encrypted `tools.shell.env.*` envelopes unchanged |

Index `(owner_id)`.

### `agent_share` (new)

| Column | Type | Notes |
|---|---|---|
| `agent_id` | TEXT | references `agent_config` `ON DELETE CASCADE` |
| `user_id` | TEXT | references `user` `ON DELETE CASCADE` |
| `grant` | TEXT | one `ShareGrant` value |

Primary key `(agent_id, user_id, grant)`; index `(user_id)`. Replaces `AgentConfig.shared_to`; `AgentConfig` is still returned with `shared_to` filled from these rows.

### `schema_migration` (new, SQLite; PostgreSQL keeps its own migration table)

`version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at INTEGER NOT NULL`. Version 0 is the baseline (today's initialization).

### `storage_quarantine` (new, both)

| Column | Type | Notes |
|---|---|---|
| `id` | INTEGER, primary key | |
| `source_table` | TEXT, not null | |
| `row_key` | TEXT, not null | the old row's primary key |
| `data` | TEXT, not null | the old row's `data`, unchanged |
| `error` | TEXT, not null | why it couldn't be read |
| `quarantined_at` | INTEGER / BIGINT, not null | |

Written only by conversions; read by nothing but an operator. Tracked in #82.

### `state` keys (backfill of old history text, tracked in #82)

| Key | Value |
|---|---|
| `search.history_text_backfill` | the last `session_history` position filled |
| `search.history_text_backfill_done` | set once every older entry is filled |

### Browser only: Recent places

`localStorage["vz.search.recent.<user_id>"]`: a list, newest first, at most 10, of `{ kind, title, agent_id?, href, at }`. Written when a place is opened, from omnisearch or by hand. Cleared on sign-out. Three are shown.

## Not stored: the search types (core service, HTTP)

### `SearchScope`

`Agent(agent_id)` or `All` (every agent the caller can view).

### `SearchKind`

`chats`, `messages`, `memory`, `artifacts`, `skills`, `functions`, `schedules`, `triggers`, `connections`. Agents, pages and commands are WebUI-only and not part of this enum. The WebUI's **Chats** filter asks for `chats` and `messages` together.

### `SearchQuery`

| Field | Rule |
|---|---|
| `q` | trimmed; split into words on anything not a letter or digit; at most 8 words of at most 64 characters; fewer than 2 characters in all returns no results |
| `scope` | as above; an agent the caller can't view is refused `403` |
| `kinds` | none = every kind, grouped; one or more = those kinds, paged |
| `cursor` | opaque, from the previous page |
| `limit` | 3 per group when grouped; 25 per page (max 50) when paged |

### `SearchResult`

| Field | Notes |
|---|---|
| `kind` | `SearchKind` |
| `id` | stable within its kind (history uid, `bundle/path`, artifact id, slug…) |
| `title` | chat title, document title, file name, skill name… |
| `agent` | `{ id, name }` of its agent |
| `excerpt` | optional: up to ~140 characters around the first match, with `…` where cut |
| `matches` | optional: `[start, end)` character ranges to show bold, in `title` or `excerpt` |
| `at` | when it was last changed or written |
| `target` | where it opens (see `contracts/webui.md`): `{ route, params }` |
| `facts` | optional kind-specific facts: an artifact's size, a schedule's next run, a trigger's `needs_person` count |

### `SearchGroup`

`{ kind, total, results: [SearchResult], next: cursor? }` — `total` counts only what the caller may open.

### `SearchResponse`

`{ groups: [SearchGroup], indexing: bool }` — `indexing` is true while old messages are still being added.

## Validation and ordering rules

- Every word must be present (in the title, excerpt source, tags or body of that kind).
- Order within a kind: a whole-word match above a prefix-only match; more words in the title above fewer; then newer first. For `chats` and `messages` together, a chat whose title matches comes before the messages in it.
- Excerpts never include text the caller couldn't read on the destination page.
