# Implementation Plan: Saved Rail Order and Folders

**Branch**: `078-rail-folders` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/078-rail-folders/spec.md`

## Summary

The rail's order, today a localStorage array per browser (`vizier.rail.order`), becomes one document per person in the database, read and replaced through a small self-service HTTP resource. The document holds the two sections the rail already has, each an ordered list of entries; an entry is a tile (an agent or app id) or a **folder** (an id and an ordered list of tile ids). The WebUI keeps the arrangement in a store that applies a change at once and saves it behind the scenes, and adopts the old browser-only order once. The design `Rail` stops using a vertical reorder list and gets pointer-based dragging with three outcomes (reorder, group into a tile, add to a folder), a folder tile with a small preview, and an inline open state. The phone's lists show the same arrangement.

The work splits into three layers that can be built and tested alone, in this order: **storage and service** (`vizier-core`), **HTTP** (`vizier-http`), then **WebUI and design** (`design/`, `webui/`).

## Technical Context

**Language/Version**: Rust (workspace edition as is), TypeScript + React 19 (WebUI), Tailwind v4

**Primary Dependencies**: no new crate and no new npm package. `motion` (already in `design/`) keeps animating layout; the drag itself moves to plain pointer events (research D6).

**Storage**: one new table, `rail_arrangement`, on the existing `SqlStorage` (SQLite by default, PostgreSQL optional) through the shared `Dialect` boundary; a PostgreSQL migration file `0022_rail_arrangement.sql` beside the SQLite `init_*_schema`. `vizier storage migrate` discovers tables itself, so it needs no change.

**Testing**: `cargo test -p vizier-core` (storage + service tests, SQLite; the shared SQL test module covers both backends), `cargo test -p vizier-http` (handler tests with `test_support`), vitest for the pure arrangement logic and the store, Storybook stories as the visual source of truth, `just web-check`; end-to-end: dummyplug agent steps in [quickstart.md](quickstart.md) (HTTP and WebUI surface changed).

**Target Platform**: server (Linux/macOS/Windows binary), the desktop app (same engine in-process, the owner is the person), browsers

**Project Type**: Rust workspace with a React WebUI and a design-system package

**Performance Goals**: a drop shows its result in the same frame (the store is optimistic); saving is one small request, sent at most once per 400 ms of drag activity

**Constraints**: the document is at most 256 KiB and 1000 entries per section; no required external service (default build stays SQLite); no change to the rail's 66 px width or 42 px tiles; WebUI transport seam (only `webui/app/api/transport/` touches `fetch`)

**Scale/Scope**: tens of tiles per person, rarely hundreds; one row per person

## Constitution Check

*GATE: must pass before Phase 0 research. Re-checked after Phase 1 design: unchanged.*

| Gate | Verdict |
|---|---|
| I. Lean by default | Pass. One table, one resource, two methods; no new dependency; no versioning or merge machinery (last write wins, spec edge case). The pointer drag replaces `Reorder` instead of sitting beside it. |
| II. Trait-based extensibility | Pass. Storage is one new concern trait (`RailStorage`) implemented once on `SqlStorage` and delegated by `VizierStorage`, like every other concern; no branching on a type tag. |
| III. Self-contained default | Pass. SQLite default; PostgreSQL gets the matching migration file. Nothing runs outside the binary. |
| IV. Portability | Pass. No platform-specific code; the same on every OS (also per the project's "same on every OS" decision). |
| V. Errors and logging | Pass. `crate::Result` in storage, `ServiceError` in the service, `tracing` for a failed save. |
| Ownership fencing | Not applicable: the arrangement is not in-flight work (no turn, run, script or trigger), so no fenced write and no `fence_tests.rs` row. |
| Authorization in core | Pass. Enforced in `vizier_core::service::rail`; the handler only translates. A caller can only ever address its own row (the user id comes from the principal, never the path or body). |
| Storage rules | Pass. One `SqlStorage`; PostgreSQL change is an ordered migration file; text columns written through `time::stored`. |
| Time | Pass. `updated_at` is written with `time::stored_now`; no `Utc::now`. |
| Compatibility code tracked in #82 | Action: the one-time adoption of `vizier.rail.order` (WebUI) is added to #82's checklist when it lands. |
| Design before UI code | Pass. Mockup reviewed before the spec: [mockups/rail-folders.html](mockups/rail-folders.html). The component is built in `design/` with stories before `webui/` uses it. |
| WebUI rules | The new endpoint module goes in `api/endpoints/`; dismissal of the folder menu uses `useDismiss`; no new color token (folder tiles use existing roles, checked by `lint:tokens`). |
| Lint hygiene | Zero clippy warnings in the root workspace; new UI adds no token-lint findings. |
| Verification | Dummyplug e2e in quickstart; the binary is run, not only built (new table on startup). |

No violations; the Complexity Tracking table is empty.

## Project Structure

### Documentation (this feature)

```text
specs/078-rail-folders/
├── spec.md
├── plan.md              # this file
├── research.md          # decisions D1–D10
├── data-model.md        # the arrangement, its rules, the table
├── quickstart.md        # dummyplug and browser checks
├── contracts/
│   ├── http-rail.md     # GET/PUT /auth/users/me/rail
│   └── ui-rail.md       # the design Rail's props and gestures
├── mockups/rail-folders.html
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks, not created here
```

### Source Code (repository root)

```text
crates/vizier-core/src/
├── storage/
│   ├── rail.rs                    # RailArrangement, RailEntry, RailStorage trait
│   ├── mod.rs                     # + `pub mod rail`, VizierStorageProvider supertrait, VizierStorage delegate
│   ├── sqlite/rail.rs             # init_rail_schema + the SqlStorage impl
│   ├── sqlite/rail_tests.rs
│   ├── sqlite/mod.rs              # + init_rail_schema call
│   └── sql/postgres/migrations/0022_rail_arrangement.sql
└── service/
    ├── rail.rs                    # get / update with the validation rules
    └── mod.rs                     # + `pub mod rail`

crates/vizier-http/src/
├── api/v1/rail.rs                 # the two handlers
├── api/v1/mod.rs                  # + routes
└── lib.rs                         # + OpenAPI paths and schemas

design/src/components/Shell/
├── Rail.tsx                       # entries instead of two flat lists; pointer drag; folder tile
├── RailFolder.tsx                 # the closed and open folder (new)
├── railDrag.ts                    # pure hit test: pointer + tile rects -> reorder | group | add
├── railDrag.test.ts
├── Shell.stories.tsx              # + Rail stories: folders, open folder, drag cues
└── index.ts

webui/app/
├── api/endpoints/rail.ts          # getRail, putRail over the transport
├── api/schema.d.ts                # regenerated
├── lib/rail/arrangement.ts        # pure: arrange(visible, stored), drop operations, prune, adopt old order
├── lib/rail/arrangement.test.ts
├── stores/rail.ts                 # replaces stores/railOrder.ts: optimistic, debounced save, revert on failure, one-time adoption
├── stores/rail.test.ts
├── screens/shell/ShellRail.tsx    # builds entries, wires onArrange
├── screens/shell/useRailList.ts   # phone lists follow the arrangement
├── screens/shell/AgentSwitcherSheet.tsx, screens/home/MobileHome.tsx   # folders as groups
└── lib/apps/rail.ts               # retired (its pieces move to lib/rail/arrangement.ts)

docs/architecture/                 # apps.md and webui.md: the rail order is no longer the browser's own
docs/src/                          # a short user page: arranging the rail and folders
```

**Structure Decision**: follow the repository's one-way layering. Engine pieces go in `vizier-core`, the route in `vizier-http`, the component in `design/` first and then `webui/`. The pure arrangement logic lives in one WebUI module with tests, as `lib/apps/` and `lib/trail.ts` do, so the store, the rail and the phone lists share it.

## Complexity Tracking

No constitution violations to justify.
