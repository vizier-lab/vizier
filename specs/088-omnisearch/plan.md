# Implementation Plan: Omnisearch

**Branch**: `088-omnisearch` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/088-omnisearch/spec.md`

## Summary

One search box, opened by Ctrl K / ⌘K or a rail button above the theme switch, that finds agents, chats and the messages in them, memory, artifacts, skills, functions, schedules, triggers, connections, pages and commands, and opens each where it lives. Agents, pages and commands are searched in the WebUI; everything else by one core service, `service::search`, behind one route, `GET /api/v1/search`, with every result checked by the same access rules the pages use. Chat text gets a derived `message_text` table indexed by FTS5 on SQLite and `tsvector` on PostgreSQL, written with each message and backfilled in the background; memory is scanned per agent. The WebUI builds it from the design library's `Picker`, extended for groups, a scope chip and a centred dialog, and the chat learns to open at one message.

## Technical Context

**Language/Version**: Rust 2024 (workspace toolchain); TypeScript 5 / React 19 for `design/` and `webui/`

**Primary Dependencies**: existing only: `rusqlite` (bundled, FTS5), the PostgreSQL driver behind `SqlConn`, axum + utoipa in `vizier-http`, React Router 7 and Tailwind 4 in the WebUI. No new crate or npm package.

**Storage**: new table `message_text` on both backends (SQLite schema init + FTS5 table and triggers; PostgreSQL migration `0027_message_text.sql` with a generated `tsvector` and GIN index); background backfill position in `state`; Recent places in the browser's `localStorage` only

**Testing**: `cargo test -p vizier-core` (storage tests on both backends via `tests_support`, service tests for permissions and counts), `vizier-http` route tests, `tests/dummyplug_e2e.rs` (`search_*`), `just web-check` (design stories and vitest for the screen); end-to-end: dummyplug steps in [quickstart.md](quickstart.md)

**Target Platform**: the `vizier` server binary (Linux, macOS, Windows), the desktop app (in-process), the WebUI in current browsers and phones

**Project Type**: web service + web app in one Cargo/npm workspace

**Performance Goals**: local kinds within 0.1 s of a key press; server kinds within 1 s for 95% of searches on 100,000 messages across 10 agents (SC-002, SC-003)

**Constraints**: no new external service (Principle III); identical results on SQLite and PostgreSQL (FR-029); startup never waits for the backfill; the query text is content and is never logged; WebUI network access only through `webui/app/api/transport/`

**Scale/Scope**: up to ~10 agents and ~100k messages per install typical; memory up to a few thousand documents per agent; 9 server kinds, ~30 pages, 7 commands

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-checked after Phase 1 design: still passes.*

| Gate | Status | How |
|---|---|---|
| I. Lean by default | Pass | No new dependency. One table, one route, one service. `SearchSource` is a trait because nine kinds implement it today, not for a future one. |
| II. Trait-based extensibility | Pass | Each kind is a `SearchSource` registered in one constructor; no `match` on a kind string in dispatch. Backend differences are two `Dialect` methods; one `SqlStorage` implementation serves both backends. |
| III. Self-contained default | Pass | FTS5 is in bundled SQLite (already used); `tsvector` is core PostgreSQL; no extension required. |
| IV. Portability | Pass | No OS-specific code. |
| V. Unified errors & observability | Pass | `ServiceError`/`VizierError` throughout; `tracing` only; the query text stays out of logs and behind `capture_content()` in spans. |
| Lint hygiene | Planned | Zero clippy warnings in both workspaces; `just web-check`; no new token-lint findings (the 28 existing ones are untouched). |
| Comments carry the why | Planned | No spec or task ids in code comments. |
| Design before UI code | Pass | Mockup approved: `design/mockups/omnisearch.html`. Components are built in `design/` with stories before `webui/` uses them. |
| Feature flags | N/A | Not an optional channel, addon, provider or role; no new flag, no CI `changes` entry. |
| Dummyplug e2e | Planned | [quickstart.md](quickstart.md) scripts every check; automated in `tests/dummyplug_e2e.rs`. |
| Manual verification (storage migration) | Planned | Run the binary on an existing SQLite workspace and on PostgreSQL; watch the backfill finish and startup not wait. |
| Ownership fencing | Pass | `message_text` rows are written inside the already-fenced history save; the backfill writes derived rows only and advances no in-flight work, so it is unfenced by design. |
| Compatibility tracking (#82) | Planned | The backfill and its state keys get a checklist entry in #82. |

## Project Structure

### Documentation (this feature)

```text
specs/088-omnisearch/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R9
├── data-model.md        # Phase 1: table, index, search types
├── quickstart.md        # Phase 1: dummyplug end-to-end checks
├── contracts/
│   ├── http.md          # GET /api/v1/search
│   └── webui.md         # keys, scope, groups, routes opened, design props
└── tasks.md             # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── storage/
│   ├── message_text.rs              # MessageTextStorage trait: search, count by session, backfill batch
│   ├── sqlite/message_text.rs       # the one SqlStorage implementation (both backends)
│   ├── sqlite/history.rs            # save/import write message_text in the same transaction
│   ├── sqlite/session.rs            # delete_session deletes its message_text rows
│   ├── sqlite/agent.rs              # delete_agent deletes its message_text rows
│   ├── sqlite/cleanup.rs            # Cleanup's trim deletes the same rows
│   ├── sqlite/mod.rs                # schema: message_text, message_text_fts, triggers
│   ├── sql/mod.rs                   # Dialect::text_match, Dialect::text_query
│   ├── sql/sqlite.rs, sql/postgres.rs
│   └── sql/postgres/migrations/0027_message_text.sql
├── schema/history.rs                # SessionHistoryContent::searchable_text()
├── service/search/
│   ├── mod.rs                       # search(): agents in scope, sources, merge, counts, cursor
│   ├── source.rs                    # SearchSource trait + registry
│   ├── rank.rs                      # word split, match scoring, excerpts
│   └── sources/{messages,chats,memory,artifacts,skills,functions,tasks,triggers,connections}.rs
├── service/conversations.rs         # kind_of / may_list made pub(crate)
├── service/link_targets.rs          # shares readable-kind helpers with search
└── dependencies.rs                  # spawns the message_text backfill (never awaited)

crates/vizier-http/src/api/v1/search.rs   # GET /api/v1/search + OpenAPI

design/src/components/
├── Picker/Picker.tsx                # field prefix slot, onFieldKeyDown, section loading (+ stories)
├── SearchDialog/                    # centred dialog / phone sheet around an inline Picker (+ stories)
├── Shell/Rail.tsx                   # onSearch: button above the theme switch (+ story)
└── MobileTopBar/MobileTopBar.tsx    # search button (+ story)

webui/app/
├── api/endpoints/search.ts          # the only caller of /api/v1/search
├── screens/search/
│   ├── Omnisearch.tsx               # the screen: scope, modes, groups, keys, footer
│   ├── localSources.ts              # agents, pages (with keywords and access checks), commands
│   ├── pages.ts                     # the page registry
│   ├── recent.ts                    # Recent places in localStorage, per user
│   └── *.test.ts(x)
├── stores/omnisearch.ts             # open/close, initial scope
├── layouts/AppShell.tsx             # global Ctrl K / ⌘K, rail and top bar buttons
├── screens/chat/MessageList.tsx     # jump to any entry by history uid; brief mark
└── routes/chat.tsx                  # reads ?at=<uid>

tests/dummyplug_e2e.rs               # search_* end-to-end tests
docs/architecture/storage.md, webui.md   # message_text and omnisearch notes
docs/src/                            # user docs: searching
```

**Structure Decision**: The engine owns search and its permissions (`vizier-core`), `vizier-http` only shapes the route, `design/` gets the visual pieces with stories, and `webui/` composes them. This follows the workspace rule: new engine code in core, new route in http.

## Phase plan (for /speckit-tasks)

1. **Storage**: `message_text` schema on both backends, Dialect methods, writes in save/import, deletes in session/agent/Cleanup, `searchable_text()`, storage tests on both backends.
2. **Backfill**: background task, state keys, resume, `indexing` flag; #82 entry.
3. **Service**: `SearchSource` and the nine sources, ranking and excerpts, scope and counts, permission tests per access level (SC-004).
4. **Route**: `GET /api/v1/search`, OpenAPI, route tests.
5. **Design**: Picker extensions, `SearchDialog`, rail and top-bar buttons, stories in both themes.
6. **WebUI**: omnisearch screen, local sources, Recent, keys, chat `?at=` jump; vitest.
7. **Verify**: dummyplug e2e, both backends, upgrade of an existing workspace, phone width, docs.

## Complexity Tracking

No constitution violations to justify.
