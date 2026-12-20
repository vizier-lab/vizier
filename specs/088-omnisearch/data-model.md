# Data Model: Omnisearch

## Stored

### `message_text` (new, both backends)

One row per history entry whose text is searchable (research R1). Derived: it can always be rebuilt from `session_history`.

| Column | Type | Notes |
|---|---|---|
| `uid` | TEXT, primary key | the `session_history.uid` |
| `agent_id` | TEXT, not null | |
| `channel` | TEXT, not null | the session's channel slug |
| `topic` | TEXT, null | as in `session_history` |
| `timestamp` | INTEGER / BIGINT, not null | milliseconds, as in `session_history` |
| `author` | TEXT, not null | `person` or `agent` |
| `body` | TEXT, not null | plain text; never empty (an entry with no text gets no row) |

Indexes: `(agent_id, channel, topic)`, `(agent_id, timestamp)`.

- **SQLite**: `message_text_fts` — FTS5, `content='message_text'`, `content_rowid='rowid'`, column `body`, tokenizer `unicode61 remove_diacritics 2`; triggers `message_text_ai` and `message_text_ad`. No update trigger: rows are never updated.
- **PostgreSQL** (`0027_message_text.sql`): `body_tsv tsvector GENERATED ALWAYS AS (to_tsvector('simple', body)) STORED`, GIN index on `body_tsv`.

**Lifecycle**

| Event | Effect |
|---|---|
| `save_session_history` of a searchable entry | row inserted in the same transaction |
| `import_session_history` (agent import) | rows inserted in the same transaction |
| `delete_session` | the session's rows deleted with its history |
| `delete_agent` | the agent's rows deleted with its history |
| Cleanup trims messages | the same uids deleted in the same statement set |
| reaction added (only update to `data`) | no change: reactions are not searched |
| backfill batch | `INSERT … ON CONFLICT (uid) DO NOTHING` |

**Searchable text** (`SessionHistoryContent::searchable_text() -> Option<(Author, String)>`):

| Entry | Author | Text |
|---|---|---|
| `Request` with `Chat`, `Prompt`, `SilentRead` | person | the text |
| `Request` with `AudioChat`/`AudioPrompt` and a transcript | person | the transcript |
| `Response` | agent | the response text |
| `AssistantMessage` | agent | the text |
| everything else | — | none |

### `state` keys (backfill, removed with #82)

| Key | Value |
|---|---|
| `search.message_text_backfill` | the last `session_history` position copied |
| `search.message_text_backfill_done` | set once every older entry is in |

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
