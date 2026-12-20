# Research: Omnisearch

What the code already has, and what this feature adds, decided before design.

## R1. Message text: a real column on `session_history`, indexed in place

**Decision**: `session_history` gains two columns, `author` (`person` / `agent`, null when the entry has no text) and `text` (the entry's plain text, null when none), written by the save path from `SessionHistoryContent::searchable_text()` in the same `INSERT`. The message body itself stays in `data` (JSON is the right home for message content and parts, R10). Each backend indexes the column in place, with no copy of the text:

- **SQLite**: an external-content FTS5 table `session_history_fts(text, content='session_history', content_rowid='rowid')`, tokenizer `unicode61 remove_diacritics 2`, kept in step by triggers on `session_history`: after insert, after delete, and `AFTER UPDATE OF text` (which only the background fill of old rows does; reaction updates touch `data` and do not fire it). FTS5 stores only its index; the text is read from `session_history` itself.
- **PostgreSQL**: `text_tsv tsvector GENERATED ALWAYS AS (to_tsvector('simple', coalesce(text, ''))) STORED` and a GIN index.

Deleting a session, an agent or Cleanup's trim deletes `session_history` rows as today, and the index follows (trigger on SQLite, the row itself on PostgreSQL): no new delete code.

What counts as text: `Request` with `Chat`, `Prompt`, `SilentRead`, or an `AudioChat`/`AudioPrompt` transcript (author `person`); `Response` text and `AssistantMessage` (author `agent`). Not: `Unattended`, `Command`, tool calls and results, checkpoints, client tool calls, legacy background reports. Side chats save no history.

**Rationale**: The text was buried in JSON beside tool output, which is why the conversation list searches it by a bounded `lower(data) LIKE` over the newest 5,000 entries. Making it a column is exactly #122's rule (a field something searches on is a column) and removes the need for a separate table holding a second copy. Both index kinds ship with their backend (Principle III).

**Alternatives considered**: A separate `message_text` table (an earlier draft of this plan: a second copy of every message's text, with its own delete paths). A trigger extracting text from the JSON (duplicates serde's shapes in SQL on two dialects). A contentless FTS index fed from Rust (works on SQLite, but leaves the text unqueryable and still needs a PostgreSQL column; the column is simpler on both).

## R2. Word matching is the same on both backends

**Decision**: The query is split into words (letters and digits; everything else is a separator, so quotes and operators are never syntax). Each word must be present, matched by its beginning: FTS5 `"word"*` joined by `AND`; PostgreSQL `to_tsquery('simple', 'word:* & …')` with each word quoted. Two new `Dialect` methods carry the difference: `text_match(table) -> String` (the `WHERE` fragment) and `text_query(words) -> String` (the bound value). The words are lower-cased in Rust; diacritics are folded on SQLite by the tokenizer and on PostgreSQL by `unaccent` only if installed — not assumed, so PostgreSQL matches accents exactly (noted in quickstart).

**Ranking** is computed in Rust over the matching rows, identically on both backends: a whole-word match scores above a prefix match, more matched words above fewer, then newer above older. Backend scores (`bm25`, `ts_rank`) are not used, so results do not differ by backend (FR-029).

**Rationale**: `Dialect` exists for fragments that cannot be written portably; this is one. Keeping ranking out of SQL keeps one behavior.

**Alternatives considered**: `LIKE '%word%'` everywhere (no index, the current slowness). Backend scores (two orders for the same data).

## R3. Memory: a portable scan, not the old FTS table

**Decision**: Memory is searched over `memory_node` (`title`, `tags_json`, `content`, rows with non-null `content`) for one agent at a time with `lower(column) LIKE ? ESCAPE '\'` per word, all words required, in Rust-ranked order. Excerpts come from `content`.

**Rationale**: The spec assumed memory's existing full-text index could be reused. It cannot: `memory_fts` indexes the pre-070 `memory` table, has no PostgreSQL counterpart, and current documents live in `memory_node`. An agent holds hundreds to a few thousand documents, so a per-agent scan is well inside the 1-second target and needs no new table. The spec's assumption is corrected to match.

**Alternatives considered**: A second FTS table for `memory_node` (more schema on two backends for a table that is small per agent; revisit if an agent's memory grows past ~20k documents). The semantic index (`search_document_index`) — needs an embedding model; out of scope.

## R4. One service, one source per kind

**Decision**: `vizier_core::service::search` answers every server kind. Each kind is a `SearchSource` implementation (`messages`, `chats`, `memory`, `artifacts`, `skills`, `functions`, `schedules`, `triggers`, `connections`) registered in one list; the service asks each source the agents it may search and merges groups. A source reuses its kind's existing service or storage read:

| Source | Reads through | Permission |
|---|---|---|
| chats | `conversations::list_where` rows (title) | `may_list` per conversation kind |
| messages | `session_history.text` and its index | `may_list` per conversation kind, by session |
| memory | `memory_node` scan (R3) | `AgentAction::ReadMemory` |
| artifacts | `artifacts::list` with `q` | the artifact service's own view check |
| skills | `skills::list_agent` | `ReadMemory` (as link targets) |
| functions | `list_custom_tools` | `AgentAction::Functions` |
| schedules, triggers | `get_task_list`, trigger service | `AgentAction::ReadTasks` |
| connections | `integrations/effective.rs` | `AgentAction::Integrations` |

`service::link_targets` already composes these per-kind reads and checks (`Readable::of`, `artifacts_of`); its helpers move to a shared place both use.

**Rationale**: Principle II: kinds vary in one behavior (find matches for one agent), so they are trait implementations registered in a constructor, not a `match` on a kind string. Authorization stays in core (CLAUDE.md), done by the same functions the pages call.

**Alternatives considered**: Extending `link_targets` (names only, one agent, different shape). Separate endpoints per kind (the client would fan out 9 requests per keystroke).

## R5. Messages across many agents, with true counts

**Decision**: For a search, the service lists the agents the person can view (`can_view_agent`), and for each the conversation kinds they may list. The message query (over `session_history.text`) returns `(agent_id, channel, topic, count)` grouped by session over the allowed agents; the service drops sessions the person may not open (`kind_of` + `may_list`, made `pub(crate)`), and sums the rest for the true count. Rows are then read only for the visible sessions, newest first, up to 200 candidates for ranking, then the page.

**Rationale**: Counts must never count what the person can't open (FR-015). Grouping by session keeps the visibility check in Rust (where the rules already live) without loading every matching row.

**Alternatives considered**: Encoding visibility in SQL (duplicates `may_list` in SQL on two dialects).

## R6. Old messages get their `text` in the background

**Decision**: Adding the two columns is instant (nullable `ALTER TABLE … ADD COLUMN` on both backends). A startup task, spawned and never awaited, then fills `author`/`text` for older rows in batches of 500 in `rowid`/`seq` order, parsing `data` with the same `searchable_text()`. Its position is kept in `state` under `search.history_text_backfill`, and `search.history_text_backfill_done` is set when finished. An `UPDATE` sets `text` only where it is null, so a crash or a second node repeats work harmlessly; on SQLite the FTS update trigger indexes each row as it is filled. A failure logs and stops; the next start resumes. While not done, search answers carry `indexing: true`. Tracked in #82.

**Rationale**: History is the one large table here; converting it before serving would make a big install start in minutes. New messages get `text` from the first start, so search works at once.

**Alternatives considered**: Converting history before serving (slow start). Filling on first search (a first search would take minutes).

## R7. HTTP: one route, two shapes

**Decision**: `GET /api/v1/search` in `vizier-http` (`api/v1/search.rs`), OpenAPI-documented, calling `service::search`. With no `kind`, it returns each kind's count and first 3 rows; with `kind`, one kind's rows in pages of 25 with a cursor. Details in `contracts/http.md`. Queries shorter than 2 characters return no server kinds. The query text is content: it is not logged, and span attributes holding it stay behind `capture_content()`.

## R8. WebUI: an extended Picker, a global key, a chat that opens at a message

**Decision**:

- **Design** (`design/`, with stories first): `Picker` gains a field prefix slot (the scope chip or the `>` mark), an `onFieldKeyDown` hook (Backspace on empty, Tab between filters) and section-level loading (a section shows skeleton rows while its items are pending). A new `SearchDialog` holds an inline `Picker` centred near the top over a scrim, on `useDismiss`; below 1024px it is a full-screen sheet with Cancel. `Rail` gains `onSearch`, a button directly above the theme switch; `MobileTopBar` gains a search button. No new color tokens.
- **WebUI**: `screens/search/` holds the omnisearch screen: the global Ctrl K / ⌘K listener in `AppShell` (ignored while a modal dialog is open; toggles), local sources (agents from the agents store, a static page registry with keywords and the same `lib/access` checks as the sidebar, a static command registry), server groups through `api/endpoints/search.ts` (the transport seam), a request per settled keystroke (120 ms) with stale responses dropped, and Recent in `localStorage` keyed by user, cleared on sign-out.
- **Chat at a message**: the chat route reads `?at=<history uid>`. `MessageList` generalizes its prompt-ruler jump (`scrollToPrompt`, `onLoadThrough`) from prompts to any entry with `data-history-uid` (replies get the attribute), loads history back to it when needed, scrolls it to the reading line and marks it for 1.6 s with a `surface` fill that fades (`motion` base; none with reduced motion), then drops `at` from the URL.

**Rationale**: Reuses the picker people already know, the existing jump-and-load path and the transport seam; nothing new of the WebUI reaches the network directly.

## R9. Removing the old switcher

**Decision**: Done on this branch before planning: the Ctrl K agent picker under the agent card and the agent menu's unused "Switch agent" row are gone. The phone's agent sheet stays; it is how phones change agent.

## R10. #122 for the tables search reads: which fields become columns

**Decision**: The rule, written into `docs/architecture/storage.md`: *a field is a column if anything filters, sorts, joins, constrains, counts or searches on it, or it names a person or an agent; a repeated relation is its own table; a structured document (JSON) is kept only for content that is open-ended by nature or is always read and written whole.* New tables never use `data TEXT`. Applied to the tables search reads, each converted entirely:

| Table | Becomes columns | Own table | Stays JSON |
|---|---|---|---|
| `session_history` | `author`, `text` (beside existing `agent_id`, `channel`, `topic`, `timestamp`, `content_type`, `seq`) | — | `data`: the entry (message content and parts, tool arguments) |
| `session_detail` | `title`, `is_thinking` | — | nothing; `data` dropped |
| `task` | `title`, `instruction`, `schedule_kind` (`cron`/`once`), `schedule_cron`, `schedule_at`, `requester_kind`, `requester_id`, `last_executed_at`, `created_at` (beside `slug`, `is_active`) | — | nothing; `data` dropped |
| `agent_trigger` | `title`, `instruction`, `requester_kind`, `requester_id`, `delivers_to`, `awaiting_approval` (beside `slug`, `kind`, `is_active`, `created_at`) | — | `settings` (per trigger kind) |
| `agent_config` | `name`, `description`, `owner_id`, `avatar_url`, `provider`, `model`, `created_at`, `updated_at` | `agent_share(agent_id, user_id, grant)`, one row per grant, foreign key to `agent_config` and `user` with cascade | `settings`: the grouped configuration (tools, limits, embedding, indexer, chunking, auto-context, retry, dream and reflection settings, profile…) |

The legacy `AgentConfig.core` field is already migrated out to `agent_core` and is not carried.

**Rationale**: #122 asks for whole tables, not stray columns beside blobs, so no table is left in two styles. These five are what search touches: history (messages), session details (chat titles), task and trigger (names and instructions), agents (name, description, and owner and shares, which decide what a person can see across agents in one query instead of loading every config).

**Alternatives considered**: Only the fields search needs, beside the blob (two styles in one table; #122 rejects it). Every field of `agent_config` as a column (dozens of nested settings nobody queries; they are read and written as one group).

## R11. A numbered migration convention for SQLite too

**Decision**: SQLite gets what PostgreSQL has: numbered, ordered migrations recorded in a `schema_migration(version, name, applied_at)` table. The existing idempotent initialization becomes migration 0 (the baseline, as it stands today), and this feature adds the first numbered ones. Each migration is a DDL step per dialect (SQLite: Rust-driven table rebuilds, since its `ALTER TABLE` cannot drop or retype columns; PostgreSQL: the next files in `storage/sql/postgres/migrations/`, `0027_…`) plus, where values have to be read out of JSON, one shared Rust conversion step written once against the backend-neutral `Connection`, so both backends convert with the same serde code. New schema changes follow this convention instead of "add a column if missing".

**Rationale**: #122 item 5, and the only way to make a table conversion ordered and recorded on SQLite. Converting in Rust (not SQL JSON functions) guarantees the result matches what the code reads today.

**Alternatives considered**: More idempotent startup code (what #122 wants gone). SQL-only conversions with `json_extract`/`jsonb` (two copies of the serde shapes, per dialect).

## R12. Converting a table: copy, check, swap, in one transaction

**Decision**: For `session_detail`, `task`, `agent_trigger` and `agent_config`: in one transaction, create the new table under a temporary name, read every old row, deserialize it with today's types, write the new row (and its `agent_share` rows), then drop the old table and rename the new one. A row that does not deserialize is copied unchanged into `storage_quarantine(source_table, row_key, data, error, quarantined_at)` and logged; it does not stop the conversion. The migration is recorded in `schema_migration` in the same transaction. A database error (disk full, connection lost) rolls the transaction back: that table is untouched, the error is logged and startup stops with the message and the backup advice, because the new code can only read the new layout. `session_history` is converted by adding columns (instant), not rebuilt; its text is filled in the background (R6).

**Rationale**: All or nothing per table (spec FR-033). Quarantine keeps every byte for repair without blocking the upgrade. This is a schema migration, not a temporary one: CLAUDE.md's "a temporary migration never blocks startup" covers data fix-ups that the old code path can live without; here the readers change with the schema, so the conversion must finish before serving, as PostgreSQL's numbered migrations already must. Those four tables hold thousands of rows at most, so the cost is seconds (SC-009). The quarantine table and its reader are tracked in #82.

**Alternatives considered**: Dual-read for a release (two read paths per table; #122 prefers a clean pre-1.0 break). Dropping bad rows (data loss). Refusing startup on a bad row (one broken row would lock the operator out).

## R13. Encryption keeps its meaning

**Decision**: Only `agent_config` among these tables holds protected values: the shell environment under `tools.shell.env.*`. Those values stay inside `settings`, still sealed as `enc:v1:…` envelopes, and move **as the envelopes they are**: the conversion never decrypts or re-encrypts. Their AAD names the table (`agent_config`), the record (`agent_id`) and the field path (`tools.shell.env.<key>`), none of which change, so `decrypt_agent_config` reads them unchanged. The plaintext scan's entry `("agent_config", "data")` becomes `("agent_config", "settings")`. The conversion runs after `migrate_secrets_to_encrypted` (it requires its marker, and an install that has not run it runs it first), so no plaintext value is ever moved. A test round-trips an agent with encrypted shell env values through the conversion on both backends.

**Rationale**: #122's riskiest part is AAD drift; keeping table name, record key and field path fixed removes it.

## R14. Storage traits stay; reads get cheaper

**Decision**: `AgentStorage`, `SessionStorage`, `HistoryStorage`, `TaskStorage` and `TriggerStorage` keep their signatures and return the same domain types, assembled from columns, `settings` and `agent_share`. Two read methods are added for search: agents a principal can view (`owner_id = ? OR EXISTS agent_share …`, plus "every agent" for roles that see all), and session titles matching words. Existing readers that loaded and parsed every row to filter (for example listing tasks by agent, triggers by kind) read columns instead, without changing behavior.

**Rationale**: #122 item 7 (no API or DTO change) and keeps the core's storage seams stable.
