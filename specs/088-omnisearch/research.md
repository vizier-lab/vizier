# Research: Omnisearch

What the code already has, and what this feature adds, decided before design.

## R1. Message text: a derived table with a full-text index, written with the message

**Decision**: A new table `message_text` holds one row per searchable history entry: its `uid` (the `session_history` uid), `agent_id`, `channel`, `topic`, `timestamp`, `author` (`person` or `agent`) and `body` (the plain text). It is written in the same transaction as `save_session_history` and `import_session_history`, and deleted in the same statements that delete history (a session, an agent, Cleanup's trim). Each backend indexes `body` its own way:

- **SQLite**: an external-content FTS5 table `message_text_fts(body)` over `message_text`, kept in step by insert and delete triggers (the body is never updated), tokenizer `unicode61 remove_diacritics 2`.
- **PostgreSQL**: migration `0027_message_text.sql`: the table, a stored generated column `body_tsv tsvector GENERATED ALWAYS AS (to_tsvector('simple', body))`, and a GIN index on it.

What is searchable: `Request` entries whose content is `Chat`, `Prompt`, `SilentRead`, or the transcript of `AudioChat`/`AudioPrompt`; `Response` entries' text; `AssistantMessage` (mid-turn text). Not: `Unattended` (a machine's prompt), `Command`, tool calls and results, checkpoints, client tool calls, legacy background reports. Side chats save no history, so they are never indexed.

**Rationale**: The text lives inside each entry's JSON, mixed with tool output. Today the conversation list searches it by `lower(data) LIKE` over the agent's newest 5,000 entries (`storage/sqlite/session.rs`), which is slow, bounded, and matches tool output and JSON keys. A plain-text column fixes all three and gives each backend an index it ships with (FTS5 is in bundled SQLite, already used by `memory_fts`; `tsvector` is core PostgreSQL), so Principle III holds. Writing the row in the save transaction keeps the derived table exact without a second write path; the save is already fenced, so the new row needs no fence of its own.

**Alternatives considered**: A trigger extracting text from the JSON (the entry shapes are nested Rust enums; a trigger would duplicate serde's knowledge in SQL on two dialects). Indexing `session_history.data` directly (indexes tool output and keys). An external search engine (violates Principle III). A vector index (needs an embedding model per agent; out of scope, and not what keyword search wants).

## R2. Word matching is the same on both backends

**Decision**: The query is split into words (letters and digits; everything else is a separator, so quotes and operators are never syntax). Each word must be present, matched by its beginning: FTS5 `"word"*` joined by `AND`; PostgreSQL `to_tsquery('simple', 'word:* & …')` with each word quoted. Two new `Dialect` methods carry the difference: `text_match(column) -> String` (the `WHERE` fragment) and `text_query(words) -> String` (the bound value). The words are lower-cased in Rust; diacritics are folded on SQLite by the tokenizer and on PostgreSQL by `unaccent` only if installed — not assumed, so PostgreSQL matches accents exactly (noted in quickstart).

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
| messages | `message_text` index | `may_list` per conversation kind, by session |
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

**Decision**: For a search, the service lists the agents the person can view (`can_view_agent`), and for each the conversation kinds they may list. The message query returns `(agent_id, channel, topic, count)` grouped by session over the allowed agents; the service drops sessions the person may not open (`kind_of` + `may_list`, made `pub(crate)`), and sums the rest for the true count. Rows are then read only for the visible sessions, newest first, up to 200 candidates for ranking, then the page.

**Rationale**: Counts must never count what the person can't open (FR-015). Grouping by session keeps the visibility check in Rust (where the rules already live) without loading every matching row.

**Alternatives considered**: Encoding visibility in SQL (duplicates `may_list` in SQL on two dialects).

## R6. Old messages are indexed in the background

**Decision**: A startup task, spawned and never awaited, fills `message_text` from existing history in batches of 500 by `rowid`/`seq`, remembering its position in `state` under `search.message_text_backfill` and setting `search.message_text_backfill_done` when finished. Inserts are `INSERT … ON CONFLICT DO NOTHING`, so a crash or a second node repeats work harmlessly. A failure logs and stops; the next start resumes. While not done, search responses carry `indexing: true`, which the WebUI shows as "Older messages are still being added." Tracked for removal in #82.

**Rationale**: CLAUDE.md: a temporary migration never blocks startup. New messages are indexed by the save path from the first start, so search works at once.

**Alternatives considered**: Blocking migration (slow start on large installs). Indexing lazily on first search (a first search would take minutes).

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
