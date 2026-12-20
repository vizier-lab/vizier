# Tasks: Omnisearch

**Input**: Design documents from `specs/088-omnisearch/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Included. The constitution requires dummyplug end-to-end checks for agent-observable changes, and the plan requires round-trip, quarantine and encryption tests for every converted table and permission tests for search (SC-004, SC-008).

**Organization**: Tasks are grouped by user story so each can be built and tested on its own. Engine paths are under `crates/vizier-core/src/` unless written in full.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: The user story the task belongs to (US1–US8, from spec.md)

## Phase 1: Setup

**Purpose**: Land what is already done on the branch and write down the rules the rest follows.

- [X] T001 Commit the removal of the old Ctrl K agent switcher (`webui/app/screens/shell/AgentSidebar.tsx`, `design/src/components/Shell/AgentMenu.tsx`, `design/src/components/Shell/Shell.stories.tsx`), the rail button move in `design/mockups/omnisearch.html` and the plan pointer in `CLAUDE.md`, as `refactor(webui): remove the Ctrl K agent switcher`
- [X] T002 [P] Write the columns-versus-JSON rule, the numbered migration convention for both backends and the `storage_quarantine` table into `docs/architecture/storage.md` (research R10–R12)

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: The migration runner, the searchable message text, the search service and route skeletons, and the WebUI shell every story builds on.

**⚠️ CRITICAL**: No user story work starts until this phase is complete.

### Migration runner

- [X] T003 Create the numbered migration runner in `storage/migrations/mod.rs`: SQLite records steps in `schema_migration(version, name, applied_at)` with today's initialization from `storage/sqlite/mod.rs` registered as version 0; PostgreSQL keeps its files; each step is one transaction holding a per-dialect DDL part and an optional shared Rust conversion written against `storage::sql::Connection`; steps run in order before `dependencies.rs` serves
- [X] T004 Create `storage/migrations/quarantine.rs`: the `storage_quarantine` table on both backends (SQLite in the runner, PostgreSQL `storage/sql/postgres/migrations/0027_storage_quarantine.sql`) and `quarantine(conn, source_table, row_key, data, error)` that logs table, key and error at `warn`
- [X] T005 [P] Test the runner in `storage/migrations/tests.rs` on both backends (`tests_support::testing_postgres`): an existing database is marked at version 0 without change, steps apply once in order, a failing step rolls back and leaves `schema_migration` unchanged
- [X] T006 Call the runner from `dependencies.rs` after `migrate_secrets_to_encrypted` and before any storage reader starts; on a database error, stop startup with the table name and "restore from backup or fix the database and start again"

### Searchable message text

- [X] T007 [P] Add `SessionHistoryContent::searchable_text() -> Option<(Author, String)>` in `schema/history.rs` per the data-model table (person: `Chat`, `Prompt`, `SilentRead`, audio transcripts; agent: `Response`, `AssistantMessage`; nothing else), with unit tests for every variant
- [X] T008 [P] Add `Dialect::text_match(table)` and `Dialect::text_query(words)` in `storage/sql/mod.rs`, implemented in `storage/sql/sqlite.rs` (FTS5 `MATCH` with `"word"*` joined by `AND`) and `storage/sql/postgres.rs` (`text_tsv @@ to_tsquery('simple', …)` with `word:*` joined by `&`), each word quoted so input is never syntax; unit tests for quotes, operators and unicode
- [X] T009 Migration step `m0001_history_text` in `storage/migrations/m0001_history_text.rs` (+ PostgreSQL `0028_history_text.sql`): add nullable `author` and `text` to `session_history`; SQLite `session_history_fts` external-content FTS5 (`unicode61 remove_diacritics 2`) with after-insert, after-delete and after-update-of-`text` triggers; PostgreSQL generated `text_tsv` and GIN index
- [X] T010 Write `author`/`text` from `searchable_text()` in the same insert in `save_session_history` and `import_session_history` in `storage/sqlite/history.rs`
- [X] T011 Add to `HistoryStorage` in `storage/history.rs` and implement in `storage/sqlite/history.rs`: `count_text_matches_by_session(agent_ids, words)` returning `(agent_id, channel, topic, count)` and `text_matches(sessions, words, limit)` returning uid, agent, channel, topic, timestamp, author and text, newest first
- [X] T012 Storage tests in `storage/sqlite/history_search_tests.rs` on both backends: a saved message is found by a word prefix; tool output and `Unattended` prompts are not; deleting a session, an agent or a Cleanup trim removes matches; a reaction update leaves the index unchanged
- [X] T013 Background fill of old rows in `storage/migrations/history_text_fill.rs`, spawned (never awaited) from `dependencies.rs`: batches of 500 by position, `UPDATE … SET author, text WHERE uid = ? AND text IS NULL`, position in `state` key `search.history_text_backfill`, `search.history_text_backfill_done` when finished, `info` progress logs, stop and log on error; add `history_text_indexing() -> bool`
- [X] T014 [P] Test the fill in `storage/migrations/history_text_fill_tests.rs`: rows saved before the column existed become searchable, a restart resumes from the stored position, running twice adds no duplicates

### Search service and route skeleton

- [X] T015 Create `service/search/source.rs`: the `SearchSource` trait (`kind()`, `search(ctx, agent, words, page) -> SourcePage { total, results, next }`) and `SearchContext` (principal, services, the agents in scope with their `AgentConfig`)
- [X] T016 [P] Create `service/search/rank.rs`: split words (letters and digits only, at most 8 of at most 64 characters), score whole-word above prefix and more words above fewer then newer first, build an excerpt of about 140 characters around the first match with `…` and the match ranges; unit tests
- [X] T017 Create `service/search/mod.rs`: `SearchQuery`, `SearchResult`, `SearchGroup`, `SearchResponse` (data-model.md, utoipa `ToSchema` with user-facing `///` docs); `search(s, who, query)` resolving scope (`Agent` must pass `can_view_agent`, else `Forbidden`; `All` = every agent the caller can view), returning no groups under 2 characters, calling registered sources, grouping (3 each) or paging (25, max 50) with an opaque cursor, and setting `indexing`; register sources in one constructor
- [X] T018 Make `kind_of` and `may_list` `pub(crate)` in `service/conversations.rs`, (`Readable` and `artifacts_of` stayed in `link_targets.rs`: the sources call the same permission functions directly)
- [X] T019 Create the route in `crates/vizier-http/src/api/v1/search.rs` (`GET /api/v1/search`, query parameters per `contracts/http.md`, errors mapped through the existing `ServiceError` conversion), register it in `crates/vizier-http/src/api/v1/mod.rs` and the OpenAPI doc in `crates/vizier-http/src/lib.rs` under tag `search`; the query text is never logged and span attributes carrying it stay behind `capture_content()`
- [X] T020 [P] Route tests in `crates/vizier-http/src/api/v1/search.rs` (`#[cfg(test)]`, `test_support`): 400 for a missing `q`, an unknown `kind` and a bad `cursor`; 403 for an agent the caller can't view; empty groups for a 1-character `q`

### Design and WebUI shell

- [X] T021 [P] Extend `design/src/components/Picker/Picker.tsx`: `search.prefix` slot, `onFieldKeyDown`, and `sections[].loading` showing three skeleton rows (`Skeleton`); existing callers unchanged; stories for each in `Picker.stories.tsx`, both themes
- [X] T022 [P] Create `design/src/components/SearchDialog/` (`SearchDialog.tsx`, `index.ts`, stories): centred near the top over a scrim, 600px, `surface-float`, `shadow-dialog`, 12px corners, dismissed through `useDismiss` (Escape, press outside, visible close on the sheet); below 1024px a full-screen sheet with Cancel; export from `design/src/index.ts`
- [X] T023 [P] Add `onSearch` and `searchActive` to `design/src/components/Shell/Rail.tsx`: a `RailButton` (icon `search`, label "Search", meta "Ctrl K"/"⌘K") directly above the theme button; story in `Shell.stories.tsx`
- [X] T024 [P] Add `onSearch` to `design/src/components/MobileTopBar/MobileTopBar.tsx`: a 44px search button; story
- [X] T025 Create `webui/app/api/endpoints/search.ts` (types from `contracts/http.md`, `search(q, { agent, kinds, cursor, limit, signal })` through the transport seam) and `webui/app/stores/omnisearch.ts` (open, close, toggle, initial scope from the route's `agentId`)
- [X] T026 Create `webui/app/screens/search/Omnisearch.tsx`: `SearchDialog` + `Picker` with the scope chip, field, groups from local and server sources, the footer action and hints, selection and Enter; requests 120 ms after typing stops, aborting older ones and dropping stale answers
- [X] T027 Wire it in `webui/app/layouts/AppShell.tsx`: render `Omnisearch`, a global Ctrl K / ⌘K listener that toggles it and does nothing while a modal dialog is open, the rail's `onSearch`/`searchActive` and the top bar's `onSearch`

**Checkpoint**: Search answers through the API with no sources yet; the box opens from Ctrl K, the rail and the top bar.

---

## Phase 3: User Story 1 - Find something an agent said (Priority: P1) 🎯 MVP

**Goal**: Inside an agent, typing finds chats, messages, memory and artifacts, and a message opens its chat at that message.

**Independent Test**: quickstart §1: search a word from a reply deep in an older chat, open it, and land on that message, marked.

### Tests for User Story 1

- [X] T028 [P] [US1] Service tests in `service/search/tests.rs`: one agent, chats + messages + memory + artifacts grouped with exact totals; a chat title ranks above its messages; two words both required; tool output not found
- [X] T029 [P] [US1] End-to-end `search_finds_messages_in_one_agent` in `crates/vizier-core/tests/dummyplug_e2e.rs` (quickstart setup and §1)

### Implementation for User Story 1

- [X] T030 [P] [US1] `service/search/sources/messages.rs`: counts by session, drop sessions failing `kind_of` + `may_list`, read up to 200 candidates from visible sessions, rank, page; target `chat` with `agent`, `topic`, `at`
- [X] T031 [P] [US1] `service/search/sources/chats.rs`: chat titles through the conversation rows the caller may list; target `chat`
- [X] T032 [P] [US1] `service/search/sources/memory.rs`: per-agent `memory_node` scan of title, `tags_json` and non-null content with `lower(…) LIKE ? ESCAPE '\'` per word, behind `AgentAction::ReadMemory`; storage read added to `MemoryStorage` in `storage/memory.rs`; target `memory` with bundle and path
- [X] T033 [P] [US1] `service/search/sources/artifacts.rs`: through `artifacts::list` with `q`, empty on `Forbidden`; facts: size; target `artifacts` with the name
- [X] T034 [US1] Register the four sources in `service/search/mod.rs`
- [X] T035 [US1] `webui/app/screens/search/targets.ts`: map a server `target` to a WebUI path per `contracts/webui.md` (chat, chat at message, `memory/<bundle>/<path>`, `artifacts?artifact=`), with a test
- [X] T036 [US1] Render server groups in `Omnisearch.tsx`: Chats (titles then messages), Memory, Artifacts with excerpt, bold match ranges (`HighlightMatch` extended to ranges in `design/src/components/Picker/Picker.tsx`), time fact; "Searching chats, memory and artifacts…" with section loading while pending; late groups inserted without moving the selection
- [X] T037 [US1] Open a chat at a message: read `?at=` in `webui/app/routes/chat.tsx`; in `webui/app/screens/chat/MessageList.tsx` put `data-history-uid` on replies as well as prompts, generalize `scrollToPrompt`/`onLoadThrough` to any history uid, scroll it to the reading line, mark it with a fading `surface` fill for 1.6 s (none with reduced motion), then replace the URL without `at`; an unknown uid opens at the end with no mark
- [X] T038 [P] [US1] Vitest in `webui/app/screens/chat/MessageList.jump.test.tsx` for the `?at=` jump: on page, loaded through, unknown uid
- [X] T039 [US1] States in `Omnisearch.tsx`: server failure keeps local groups and shows one line naming what failed with Try again; `indexing: true` shows "Older messages are still being added." under Chats; nothing found shows "Nothing in <agent> for “<q>”" and "search every agent"
- [X] T040 [P] [US1] Vitest in `webui/app/screens/search/Omnisearch.test.tsx`: grouping, stale answers dropped, failure line, nothing-found line

**Checkpoint**: US1 works alone: quickstart §1 passes.

---

## Phase 4: User Story 2 - Switch to anything, the way Ctrl K switched agents (Priority: P1)

**Goal**: With nothing typed, Recent then every agent; typing finds agents; the footer starts a new chat.

**Independent Test**: quickstart §7, first bullet.

- [X] T041 [P] [US2] `webui/app/screens/search/recent.ts`: Recent places in `localStorage` key `vz.search.recent.<user_id>` (10 kept, 3 shown), recorded when a chat, memory document, artifact or page is opened by any route, cleared on sign-out in `webui/app/stores/session.ts`; tests in `recent.test.ts`
- [X] T042 [P] [US2] `webui/app/screens/search/localSources.ts`: agents from `webui/app/stores/agents.ts` matched on name, id and description, with the facts "here", live dot + "working", or last used; tests
- [X] T043 [US2] Empty state and agents in `Omnisearch.tsx`: Recent then Agents; choosing an agent opens `/:agentId/chat`; the footer action "New chat with <agent>" when there is a current agent

**Checkpoint**: Ctrl K replaces the old switcher with nothing lost.

---

## Phase 5: User Story 3 - Search every agent (Priority: P1)

**Goal**: The scope chip, removed with Backspace, and cross-agent results with faces.

**Independent Test**: quickstart §2 and §3.

- [X] T044 [P] [US3] Permission tests in `service/search/permission_tests.rs` for every access level and role (owner, Chat, Collaborator, Full, `agents:view_all`, none): no result, count or group for anything the caller can't open; 403 on a foreign `agent` (SC-004)
- [X] T045 [P] [US3] End-to-end `search_across_agents_respects_access` in `crates/vizier-core/tests/dummyplug_e2e.rs` (quickstart §2–§3)
- [X] T046 [US3] Scope in `Omnisearch.tsx`: the chip from the route, Backspace on empty removes it, placeholder for every agent, chip restored on the next opening; rows show the agent's face and name when unscoped

**Checkpoint**: Searching every agent shows only what each person may open.

---

## Phase 6: User Story 8 - Upgrade without losing anything (Priority: P1)

**Goal**: Chat details, schedules, triggers and agents get real columns (and sharing its own table) once, with nothing lost and encryption intact. Independent of the search stories: storage traits and API answers are unchanged.

**Independent Test**: quickstart §5 steps 4–9 on both backends.

### Tests for User Story 8

- [X] T047 [P] [US8] Round-trip tests in `storage/migrations/conversion_tests.rs` on both backends: build each old table with real rows through today's write path, run the step, read every row back through the storage traits and compare with what was written
- [X] T048 [P] [US8] Quarantine tests in the same file: a malformed row per table lands in `storage_quarantine` with its key and error and the conversion completes
- [X] T049 [P] [US8] Encryption test in `encryption/migrate.rs` tests: an agent with encrypted `tools.shell.env.*` values converts with the envelopes unchanged, decrypts through `decrypt_agent_config`, and the plaintext scan reads `agent_config.settings`

### Implementation for User Story 8

- [X] T050 [P] [US8] Step `m0002_session_detail` (+ PostgreSQL `0029_session_detail.sql`): rebuild `session_detail` with `title`, `is_thinking`; update `storage/sqlite/session.rs` readers and writers; add title search by words for the chats source
- [X] T051 [P] [US8] Step `m0003_task` (+ `0030_task.sql`): rebuild `task` with the columns in data-model.md and `UNIQUE (agent_id, slug)`; update `storage/sqlite/task.rs`
- [X] T052 [P] [US8] Step `m0004_agent_trigger` (+ `0031_agent_trigger.sql`): rebuild `agent_trigger` with its columns, keep `settings`; update `storage/sqlite/trigger.rs`
- [X] T053 [US8] Step `m0005_agent_config` (+ `0032_agent_config.sql`): rebuild `agent_config` into columns + `settings` moving encrypted envelopes as they are, create `agent_share` from `shared_to` with foreign keys and cascade; update `storage/sqlite/agent.rs` and `storage/sqlite/share.rs` readers and writers so `AgentConfig` is returned unchanged; change the scan entry in `encryption/key.rs`
- [X] T054 [US8] Add `AgentStorage::agents_visible_to(user_id, all)` (owner or shared, or every agent) in `storage/agent.rs` / `storage/sqlite/agent.rs`, and use it in `service/search/mod.rs` for the `All` scope
- [X] T055 [US8] Replace load-and-filter readers of the converted tables with column queries (tasks by agent, triggers by kind and activity, sessions by agent) without changing results; run `storage/sqlite/fence_tests.rs` and every existing storage test on both backends

**Checkpoint**: An upgraded install lists exactly what it did before (SC-008), in under 10 s extra for 10,000 rows (SC-009).

---

## Phase 7: User Story 4 - Narrow to one kind (Priority: P2)

**Goal**: Filters with counts, "Show all N", pages of 25.

**Independent Test**: quickstart §6.

- [X] T056 [P] [US4] Service test in `service/search/tests.rs`: `kind=messages` pages of 25 with stable `total` and a cursor that ends
- [X] T057 [US4] Filter row in `Omnisearch.tsx`: All, Chats, Memory, Artifacts, Pages with counts; empty ones faint and skipped by Tab/Shift Tab; "Show all N" rows selectable; a chosen filter requests `kind` (Chats = `chats` + `messages`) and loads the next page on scroll

---

## Phase 8: User Story 5 - Run a command (Priority: P2)

**Goal**: `>` lists commands; each opens its usual page or dialog.

**Independent Test**: quickstart §7, `>new`.

- [X] T058 [P] [US5] `webui/app/screens/search/commands.ts`: New chat with <current agent>, New chat with…, New schedule for <current agent>, Create agent, Import agent, Create API key, Switch theme, each with a permission check from `webui/app/lib/access.ts` and the action it runs (the existing navigation or dialog; Switch theme through the appearance store); tests
- [X] T059 [US5] Commands mode in `Omnisearch.tsx`: `>` first replaces the chip with a faint `>` mark, lists only commands, Backspace on empty returns to search with the chip; "New chat with…" continues into an agent list

---

## Phase 9: User Story 6 - Find a page or a setting (Priority: P2)

**Goal**: Settings and agent pages found by name or keyword.

**Independent Test**: quickstart §7, `api`.

- [X] T060 [P] [US6] `webui/app/screens/search/pages.ts`: every Settings page and agent page from `webui/app/routes.ts` with its place ("Settings", "<agent> › Connections") and keywords, hidden by the same checks the sidebar and Settings menu use (`webui/app/lib/access.ts`, `webui/app/lib/permissions.ts`); a test that every registered route is either listed or deliberately excluded
- [X] T061 [P] [US6] Server sources for the remaining kinds, each registered in `service/search/mod.rs`: `sources/skills.rs` (`skills::list_agent`, `ReadMemory`), `sources/functions.rs` (`list_custom_tools`, `Functions`), `sources/tasks.rs` (schedules, `ReadTasks`, fact: next run), `sources/triggers.rs` (`ReadTasks`, fact: waiting count), `sources/connections.rs` (`integrations/effective.rs`, `Integrations`); service tests for each
- [X] T062 [US6] Pages group and the remaining server groups in `Omnisearch.tsx`, with `targets.ts` routes for skills, functions, schedules, triggers and the three Connections tabs

---

## Phase 10: User Story 7 - Search on a phone (Priority: P3)

**Goal**: A full-screen sheet from the top bar.

**Independent Test**: quickstart §7, the 390px bullet.

- [ ] T063 [US7] Sheet layout in `Omnisearch.tsx` below 1024px: `SearchDialog` sheet, Cancel, 44px rows, filters that scroll sideways inside their row only; check at 390px in light and dark (browser check left to the person who asked, 2026-12-20)

---

## Phase 11: Polish & Cross-Cutting Concerns

- [X] T064 [P] Remove the conversation list's bounded `lower(data) LIKE` message scan in `storage/sqlite/session.rs` in favor of `session_history.text` matches, keeping its results for titles and text
- [X] T065 [P] Docs: `docs/architecture/storage.md` (the converted tables, `session_history.text` and its index, the fill), `docs/architecture/webui.md` (omnisearch, `?at=`), and a user page on searching in `docs/src/`
- [X] T066 Add the #82 checklist entries: the history text fill and its two `state` keys, the old-layout readers in the four conversion steps, `storage_quarantine`
- [X] T067 `cargo clippy --workspace --all-targets` and `cargo test --workspace` at zero warnings and green, also with `cargo test -p vizier-core --no-default-features`; `just web-check` with no new token-lint findings
- [ ] T068 Run quickstart.md end to end on SQLite and on PostgreSQL, including the upgrade of real workspace copies with the before/after API diff and the 10,000-row timing (two-binary upgrade run and API diff skipped, decided 2026-12-20: the conversion tests cover old rows on both backends)
- [X] T069 After the implementation is merged-ready: post to #122 which tables 088 converted, the rule and the migration convention, and what remains; post to #82 the compatibility entries added

---

## Dependencies & Execution Order

### Phase dependencies

- **Setup (1)**: none.
- **Foundational (2)**: after Setup; blocks every story.
- **US1, US2, US3 (3–5)**: after Foundational. US2 and US3 extend `Omnisearch.tsx` after US1's rendering (T036); their other tasks are independent.
- **US8 (6)**: after Foundational (needs the runner, T003–T006); independent of US1–US3, since search reads through unchanged storage traits. T054 switches the `All` scope to the new query once T053 lands.
- **US4, US5, US6 (7–9)**: after US1. Independent of each other.
- **US7 (10)**: after US1.
- **Polish (11)**: after the stories wanted for release.

### Within stories

- Tests are written first and fail before implementation.
- Sources before their registration; service before WebUI rendering; design components before the WebUI uses them.

### Parallel opportunities

- T005, T007, T008 in parallel; T021–T024 (design) in parallel with the engine work T009–T020.
- US1: T028–T029 and the four sources T030–T033 in parallel.
- US8: the three independent table steps T050–T052 in parallel; T053 after them only if they share the runner file, otherwise in parallel.
- US8 can be built by a second person alongside US1–US3.

## Parallel Example: User Story 1

```text
Task: "Service tests in service/search/tests.rs"
Task: "End-to-end search_finds_messages_in_one_agent in crates/vizier-core/tests/dummyplug_e2e.rs"
Task: "service/search/sources/messages.rs"
Task: "service/search/sources/chats.rs"
Task: "service/search/sources/memory.rs"
Task: "service/search/sources/artifacts.rs"
```

## Implementation Strategy

### MVP first

1. Setup and Foundational.
2. US1: finding a message and opening the chat at it. Stop and run quickstart §1.
3. US2 and US3 complete the P1 search experience (Ctrl K is whole again, every agent searchable).

### Incremental delivery

1. Foundational → US1 → US2 → US3: omnisearch is usable.
2. US8: the storage conversion, verified on real workspace copies before release.
3. US4, US5, US6, then US7.
4. Polish, then the issue comments (T069).

### Notes

- Never run `cargo fmt` on the workspace; format only what you wrote.
- No `Utc::now`; timestamps through `time`.
- New UI uses `--vz-*` tokens only.
- Commit after each task or logical group, in conventional-commit form.
