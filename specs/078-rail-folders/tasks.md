---
description: "Task list for saved rail order and folders"
---

# Tasks: Saved Rail Order and Folders

**Input**: Design documents from `specs/078-rail-folders/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/http-rail.md](contracts/http-rail.md), [contracts/ui-rail.md](contracts/ui-rail.md), [quickstart.md](quickstart.md), [mockups/rail-folders.html](mockups/rail-folders.html)

**Tests**: included. The constitution requires an end-to-end check for an HTTP/WebUI change, and the spec's rules (every drop zone, every operation, the validation rules, the revert on a failed save) are only provable by tests. The pure pieces (hit test, arrangement operations) carry most of them so each spec scenario is one test.

**Organization**: grouped by user story. The saved document, the API and the drag foundation are shared by every story, so they are Foundational. Each story phase then adds the behavior that story is about.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1 to US4, as in the spec
- Paths are from the repository root. `design/` is built (with a story) before `webui/` uses it. Never run `cargo fmt` on the workspace; format only what you write. `legacy/` is not touched.

---

## Phase 1: Setup

- [X] T001 Re-read `docs/architecture/storage.md`, `docs/architecture/webui.md` and `docs/architecture/apps.md` (the rail order line) and keep their rules: one `SqlStorage` through the `Dialect` boundary, PostgreSQL schema changes as ordered files, authorization in `vizier_core::service`, only `webui/app/api/transport/` may call `fetch`, every popover has a visible close plus `Escape` plus outside press (`useDismiss`), no new `--vz-*` color token without a role. Nothing to change; this is the checklist the later tasks are reviewed against.

---

## Phase 2: Foundational (blocks every story)

**Purpose**: the arrangement exists as saved data with an API, the WebUI can load and save it optimistically, and the design `Rail` takes entries and drags by pointer. After this phase the rail looks and behaves as today (tiles only, same order) but its order is already saved in the database.

### Engine: storage and service

- [X] T002 [P] Create `crates/vizier-core/src/storage/rail.rs` with `RailArrangement { agents, apps }`, `RailEntry` (`#[serde(tag = "type", rename_all = "snake_case")]`: `Tile { id }`, `Folder { id, tiles }`), both `#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]`, and the `RailStorage` trait: `get_rail(user_id) -> Result<Option<RailArrangement>>` and `update_rail(user_id, agents: Option<Vec<RailEntry>>, apps: Option<Vec<RailEntry>>) -> Result<RailArrangement>` (data-model.md). Doc comments say why, briefly.
- [X] T003 Create `crates/vizier-core/src/storage/sqlite/rail.rs`: `init_rail_schema` (`CREATE TABLE IF NOT EXISTS rail_arrangement (user_id TEXT PRIMARY KEY REFERENCES "user"(user_id) ON DELETE CASCADE, body TEXT NOT NULL, updated_at TEXT NOT NULL)`) and `impl RailStorage for SqlStorage`: `get_rail` parses `body`; `update_rail` reads the row (or an empty arrangement), replaces the given sections, writes `body` and `updated_at` (`crate::time::stored_now()`) in one transaction (`INSERT … ON CONFLICT(user_id) DO UPDATE`), returns the result. No fenced write: this is not in-flight work. Call `rail::init_rail_schema(conn)?` next to `platform_link::init_platform_link_schema` in `crates/vizier-core/src/storage/sqlite/mod.rs` and add `mod rail;` there.
- [X] T004 [P] Create `crates/vizier-core/src/storage/sql/postgres/migrations/0022_rail_arrangement.sql`: the same table with `TEXT COLLATE "C"` on `user_id` and `updated_at`, like `0018_platform_links.sql`.
- [X] T005 Wire the concern in `crates/vizier-core/src/storage/mod.rs`: `pub mod rail;`, add `rail::RailStorage` to the `VizierStorageProvider` supertrait list and to the `use` of storage traits, and `impl rail::RailStorage for VizierStorage` delegating to `self.0` (same shape as the `PlatformLinkStorage` block). Depends on T002, T003.
- [X] T006 [P] Storage tests in `crates/vizier-core/src/storage/sqlite/rail_tests.rs` (declare with `#[cfg(test)] #[path = "rail_tests.rs"] mod tests;` as `platform_link.rs` does): nothing saved reads `None`; `update_rail` with only `agents` leaves a stored `apps` untouched and the reverse; a second call replaces, it does not append; `[]` empties a section; a folder entry round-trips; deleting the user deletes the row. Run `cargo test -p vizier-core rail`.
- [X] T007 Create `crates/vizier-core/src/service/rail.rs` with `RailResponse { arrangement: Option<RailArrangement> }`, `RailUpdate { agents: Option<Vec<RailEntry>>, apps: Option<Vec<RailEntry>> }` (both with the `utoipa` derive), `get(services, principal)` and `update(services, principal, body)`. `update` refuses a body naming no section (`ServiceError::Invalid`, 422, code `rail_empty_update`) and validates each given section against the data-model rules (a tile id once per section, folder ids unique and `[A-Za-z0-9_-]{1,64}`, no empty folder, tile ids 1–128 chars without control characters, at most 1000 entries and 1000 tiles per folder, 256 KiB body), answering `rail_invalid` with the one-line reason; storage failure uses `fail("Failed to save the rail", e)`. The user id is always `principal.user_id`. Register `pub mod rail;` in `crates/vizier-core/src/service/mod.rs`.
- [X] T008 [P] Service tests (in `crates/vizier-core/src/service/rail.rs` `#[cfg(test)]`): each rule of the data model has a test that returns `rail_invalid` with its message; a folder of one tile is accepted; unknown ids are accepted; `{}` is `rail_empty_update`; two people's arrangements never mix (alice's `update` is invisible to bob's `get`).

### HTTP

- [X] T009 Create `crates/vizier-http/src/api/v1/rail.rs` with `get` and `put` handlers, `#[utoipa::path]` on each (`/auth/users/me/rail`), calling `service::rail` through `auth::services` as `connections.rs` does; mount both on one route in `crates/vizier-http/src/api/v1/mod.rs` (`pub mod rail;` and `.route("/auth/users/me/rail", get(rail::get).put(rail::put))` with the same guard layer as `/auth/users/me/connections`); add the two paths and the schemas `RailArrangement`, `RailEntry`, `RailResponse`, `RailUpdate` to the OpenAPI list in `crates/vizier-http/src/lib.rs`.
- [X] T010 [P] Handler tests in `crates/vizier-http/tests/rail.rs` (in the style of `tests/agent_profile.rs`: real router, two signed-in people): `GET` is `{"arrangement": null}` first; `PUT` agents only then `PUT` apps only keeps both; `PUT {}` is `422 rail_empty_update`; the six invalid bodies of quickstart section 3 are `422 rail_invalid`; bob never sees alice's arrangement; no token is `401`; the same through the desktop dispatcher (`tests/desktop_principal.rs` shows how).

### WebUI data layer

- [X] T011 Regenerate `webui/app/api/schema.d.ts` from the OpenAPI document (the repo's existing generation step; do not hand-edit) and add `webui/app/api/endpoints/rail.ts` with `getRail()` and `putRail(update)` over `../client` and the generated types, like `endpoints/connections.ts`. Depends on T009.
- [X] T012 [P] Create `webui/app/lib/rail/arrangement.ts` (pure, no store, no DOM): the `Entry` types matching the API, `arrange(stored, visible, order)` (drop tiles not visible, drop emptied folders, append visible tiles the section does not name to the end outside every folder, with nothing saved agents by name and apps in the given order, no folders), and `sectionKey(entry)` (`agent:<id>`, `app:<id>`, `folder:<id>`). Tests in `webui/app/lib/rail/arrangement.test.ts` for each of those rules (spec edge cases "tile the arrangement does not name" and "an agent or app in a folder goes away").
- [X] T013 Create `webui/app/stores/rail.ts` (replaces `stores/railOrder.ts`): state `{ arrangement, loaded, open: Set<string> }`; `load()` (`getRail`, a failure counts as loaded with `null`); `apply(section, next)` updates state at once, marks the section dirty and schedules one `putRail` 400 ms after the last change, with a single request in flight and the latest value sent after it; a failed save shows a toast (`stores/toasts.ts`, "Couldn't save the rail") and `load()`s again so the rail shows what the server holds; `toggleFolder(id)` on the in-memory `open` set only. Call `load()` where the other stores load after sign-in (`webui/app/layouts/AppShell.tsx`). Tests in `webui/app/stores/rail.test.ts` with a fake transport: optimistic change shows before the save; two quick changes make one request; a failed save reverts to the server's arrangement and toasts; a section left out of an update is not sent; `open` is never sent.

### Design: drag foundation

- [X] T014 [P] Create `design/src/components/Shell/railDrag.ts`, a pure hit test: `hit({ pointer, dragged, tiles })` over tile rectangles returns `{ type: "reorder", target, place }`, `{ type: "group", target }`, `{ type: "add", folder }` or `null`, with the zones and exclusions of contracts/ui-rail.md (middle 40% groups, outer 30% reorders, an open folder's header top half before and bottom half add, never group a folder, another kind or a pending tile, never target itself or the last tile's own folder). Tests in `design/src/components/Shell/railDrag.test.ts`, one per row of that table.
- [X] T015 Rework `design/src/components/Shell/Rail.tsx` to take `RailEntry[]` for `agents` and `apps` and report `onArrange(section, gesture)` (contracts/ui-rail.md), replacing `Reorder.Group/Item` with pointer events: a drag starts after 5 px, `touch-action: none`, the ghost lifts (scale 1.08, `shadow-lift`), the source dims, a 3 px line cue shows a `reorder` place, `Escape` cancels, a click that did not drag still navigates, `motion`'s `layout` animates neighbours. Alt+↑/↓ emits a `step` gesture and keeps the live-region message. Tiles only for now: a `folder` entry renders in T021 and T025. Export `RailEntry`, `RailGesture`, `railKey` from `design/src/components/Shell/index.ts`. Depends on T014.
- [X] T016 [P] Update the Rail stories in `design/src/components/Shell/Shell.stories.tsx` for the new props: at rest, a drag over a gap with the line cue, a pending tile among tiles; both themes. Depends on T015.

**Checkpoint**: foundation ready. The binary starts, creates the table, and `GET/PUT /auth/users/me/rail` work (`cargo test -p vizier-core rail`, `cargo test -p vizier-http --test rail`, `cd design && npm test -- railDrag`, `cd webui && npm test -- rail`).

---

## Phase 3: User Story 1 - The rail order follows me everywhere (Priority: P1) 🎯 MVP

**Goal**: a person's agent and app order is saved with their account and is the same in every browser and the desktop app; the old browser-only order is adopted once.

**Independent Test**: quickstart sections 1 and 2: reorder two agents in one browser, open another browser as the same person, see the new order; a different person on the same install sees their own; an old `vizier.rail.order` is adopted once.

- [X] T017 [P] [US1] Add the reorder and step operations to `webui/app/lib/rail/arrangement.ts`: `reorder(section, key, target, place)` and `step(section, key, by)` over tiles (a step moves one place within the section), returning a new section and doing nothing (returning the same value) for a no-op drop. Tests in `webui/app/lib/rail/arrangement.test.ts`: moving before and after, a drop on itself changes nothing and reports no change, a step stops at the ends, the unnamed tiles keep their end-of-section place.
- [X] T018 [P] [US1] Add `adoptOldOrder(raw)` to `webui/app/lib/rail/arrangement.ts` (the old `splitStored` and `storedKeys`: agents by bare id, apps from `app:<id>`, skipping `app:proposed`), and the adoption step to the store in `webui/app/stores/rail.ts`: when `getRail` returns `null` and `localStorage['vizier.rail.order']` is set, `putRail` the converted order then remove the key; if the `putRail` fails keep the key for the next load; with an arrangement already saved never adopt. Tests in `webui/app/lib/rail/arrangement.test.ts` and `webui/app/stores/rail.test.ts` (quickstart section 2, three rows). Add the entry for this temporary code to the checklist of issue #82 (`gh issue comment`/edit is the user's to run; list the exact line in the PR description and leave a `// #82` note beside the code).
- [X] T019 [US1] Wire `webui/app/screens/shell/ShellRail.tsx` to the store: build each section's entries with `arrange(...)` from the visible agents, pending agents and apps (apps only when `appsOn`; when apps are off send only `agents` so the stored apps are kept), wait for `loaded` before showing tiles, and apply `onArrange` gestures `reorder` and `step` through the store. Remove the `useRailOrder` use. Depends on T013, T015, T017.
- [X] T020 [US1] Retire the old code: delete `webui/app/stores/railOrder.ts` and `webui/app/lib/apps/rail.ts` (and its test) once nothing imports them; point `webui/app/screens/shell/useRailList.ts` (the phone's lists) at the store's arrangement with the same `arrange`, tiles only for now, and confirm `webui/app/screens/shell/AgentSwitcherSheet.tsx` and `webui/app/screens/home/MobileHome.tsx` still compile and show the saved order. Depends on T019.

**Checkpoint**: User Story 1 works alone: order follows the person, the old order is adopted, other people unaffected. Verify quickstart sections 1 and 2.

---

## Phase 4: User Story 2 - I make a folder by dragging one tile onto another (Priority: P1)

**Goal**: dropping a tile on the middle of another of the same kind makes a folder in the target's place, with a cue before the drop, and it is saved.

**Independent Test**: quickstart section 3: ring and `+` before the drop, one folder tile with both faces after, no name asked, still there after a reload; no cue over the other kind or a busy tile.

- [X] T021 [P] [US2] Add a `mini` size to `design/src/brand/Sigil/Sigil.tsx` (box 15, grid 11, radius 4; see `SIZES`) with a case in `Sigil.test.ts`/`Sigil.stories.tsx`, and create `design/src/components/Shell/RailFolder.tsx` with the **closed** folder tile per contracts/ui-rail.md: 42 px, `raised` fill, `border-strong` border, a 2×2 grid of 15 px minis (agents through `Sigil size="mini"` so profiles show, apps by icon or first letter), three minis and `+N` above four, the unread badge as the sum, the marker prop, a `button` with `aria-expanded={false}` and an accessible name like `4 agents, 3 unread`. Export it from `design/src/components/Shell/index.ts`.
- [X] T022 [US2] In `design/src/components/Shell/Rail.tsx` render a closed `folder` entry with `RailFolder`; show the group cue (ring and a `+` on the target, no line) when `railDrag` answers `group`, and emit the `group` gesture on drop. Stories in `design/src/components/Shell/Shell.stories.tsx`: at rest with folders, a folder of more than four, the group cue, a pending tile that cannot be grouped; both themes. Depends on T015, T021.
- [X] T023 [P] [US2] Add `group(section, key, target)` to `webui/app/lib/rail/arrangement.ts`: a new folder with a fresh `nanoid` id takes the target's place holding target then dragged tile; the dragged tile leaves its old place (and its old folder, removing it if emptied); grouping a folder, another kind or itself is a no-op. Tests in `webui/app/lib/rail/arrangement.test.ts` for each spec scenario of Story 2 (1, 3, 4, 5).
- [X] T024 [US2] Handle the `group` gesture in `webui/app/screens/shell/ShellRail.tsx` (call `group`, apply to the store) and build folder entries (id, tiles as `RailItem`s, `open` from the store) for the rail. Quickstart section 3. Depends on T022, T023.

**Checkpoint**: User Stories 1 and 2 work: reorder and make a folder, saved and reloaded.

---

## Phase 5: User Story 3 - I open a folder and use what is in it (Priority: P1)

**Goal**: a folder opens in place, its tiles behave exactly as outside a folder, and the closed folder summarizes unread and the open page.

**Independent Test**: quickstart section 4: open a folder, open a member, see the marker on the member, close the folder, see the marker on the folder; badge sum; tooltip; the member's menu; a five-agent folder shows `+2`; reload closes it.

- [X] T025 [US3] Add the **open** state to `design/src/components/Shell/RailFolder.tsx` and `Rail.tsx`: a 54 px `raised` container with a chevron button on top (`aria-label="Close folder"`) and the members below as ordinary tiles (same `agentTile`/`appTile` rendering, so marker, unread, busy dot and the agent right-click menu come along), `onToggleFolder(id)` on the tile and on the chevron, a tooltip `N agents`/`N apps`, the marker on the closed folder when `activeAgentId`/`activeAppId` is a member, and each member's own badge once open. Stories: open folder with an active member, closed folder holding the active page, folder with unread inside; both themes. Depends on T022.
- [X] T026 [US3] In `webui/app/screens/shell/ShellRail.tsx` pass `open` from the store's set and `onToggleFolder` to `toggleFolder`; make sure `hiddenPages` and every other member prop are built for tiles inside folders exactly as outside. Depends on T025, T024.
- [X] T027 [P] [US3] Phone: render a folder as a disclosure group in `webui/app/screens/shell/AgentSwitcherSheet.tsx` and `webui/app/screens/home/MobileHome.tsx` (reuse the groups those screens already draw), fed by `useRailList` in `webui/app/screens/shell/useRailList.ts`, which now returns entries (tiles and folders) instead of two flat lists; no dragging there. Group open state uses the same in-memory `open` set. A small test in `webui/app/screens/shell/useRailList.test.ts` for the entries it returns (folders kept, invisible tiles dropped). Depends on T020.

**Checkpoint**: User Stories 1–3 work: this is the first release a person would want (saved order and usable folders).

---

## Phase 6: User Story 4 - I rearrange my folders (Priority: P2)

**Goal**: add to a folder, reorder inside, drag out, ungroup, and a folder that empties disappears; everything the pointer can do the keyboard and menus can, except creating a folder.

**Independent Test**: quickstart section 5: add, reorder inside, drag out (dashed container, line), a folder dropped on a tile does nothing, Alt+↓ inside a folder, Ungroup, last tile out removes the folder, `Escape` cancels.

- [X] T028 [P] [US4] Add `add`, `leave`, `ungroup` and `remove(section, id)` to `webui/app/lib/rail/arrangement.ts`, and make `reorder` and `step` work inside a folder: `add` appends (leaving its old folder; an emptied folder is removed), `leave` puts the tile just after its folder, `ungroup` splices the folder's tiles into its place in order, `remove` takes a tile out wherever it is and removes an emptied folder, a one-tile folder stays. Tests in `webui/app/lib/rail/arrangement.test.ts` for each Story 4 scenario (1–8) and the empty and one-tile rules.
- [X] T029 [US4] In `design/src/components/Shell/Rail.tsx` add the drop onto a closed folder and an open folder's header (`add`), reordering between members (line cue inside the container), the dashed container while a member is dragged out of it (`reorder` into the list), `step` inside a folder, and the right-click menus: a folder's `Ungroup`, a one-item "Move out of folder" menu for app tiles in a folder (new `design/src/components/Shell/RailTileMenu.tsx`, closes with a visible control, `Escape` and an outside press through `useDismiss`) and the same item added to `design/src/components/Shell/RailAgentMenu.tsx` for agents in a folder (emits `leave`). Stories for the add cue, the leaving container and the menus; both themes. Depends on T025.
- [X] T030 [US4] Handle the new gestures (`add`, `leave`, `ungroup`, folder-aware `reorder` and `step`) in `webui/app/screens/shell/ShellRail.tsx` through the store. Quickstart section 5. Depends on T028, T029.

**Checkpoint**: all four stories work.

---

## Phase 7: Polish and cross-cutting concerns

- [X] T031 [P] Edge cases from the spec in `webui/app/stores/rail.test.ts` and `webui/app/lib/rail/arrangement.test.ts`: a tile deleted or unshared while in a folder (and an emptied folder) drops out and the next save carries the cleaned section; apps off keeps the stored apps section untouched and a later `appsOn` brings the folder back; a failed save reverts and toasts; a drop on itself saves nothing; a window's later write wins without an error.
- [X] T032 [P] Docs: update `docs/architecture/apps.md` and `docs/architecture/webui.md` (the rail order is no longer the browser's own: `rail_arrangement`, `/auth/users/me/rail`, `stores/rail.ts`, `lib/rail/arrangement.ts`, the pointer drag and `railDrag.ts`, folders), `docs/architecture/storage.md` (the table and its concern), and add a short user page under `docs/src/` (arranging the rail, making and using folders, one kind per folder, they follow you between devices) linked from the docs index like its neighbours.
- [X] T033 Verification: `cargo clippy --workspace --all-targets` at zero warnings on Linux/WSL, `cargo test --workspace`, `cargo test -p vizier-core --no-default-features` still builds (the new concern is feature-free), `just web-check` with no new `lint:tokens` findings. Run `just run`: the table is created on an existing SQLite database; start against PostgreSQL if available and check migration `0022` applies; `vizier storage migrate` copies `rail_arrangement`.
- [ ] T034 Run the whole [quickstart.md](quickstart.md) against a running binary with the dummyplug agents (sections 1 to 6, including the `{…}` proof that an agent in a folder runs as before and the phone width), in light and dark, and compare with [mockups/rail-folders.html](mockups/rail-folders.html). Record anything that differs from the mockup and fix it or update the mockup.
- [ ] T035 Open the PR with a conventional-commit title (`feat(webui): save the rail order and group tiles into folders`), the quickstart results in the description, and the #82 checklist line for the adopted browser order.

---

## Dependencies and order

- Phase 1 → Phase 2 → stories. Inside Phase 2: T002 → T003/T004 → T005 → T006; T007 → T008; T005 and T007 → T009 → T010 and T011; T012 and T013 after T011; T014 → T015 → T016. The engine, the WebUI data layer and the design foundation are three independent lanes until the story phases join them.
- **US1** needs T013, T015, T017, T018. **US2** needs US1's wiring (T019) and the group pieces. **US3** needs US2's folder tile. **US4** needs US3's open state. The order P1 → P1 → P1 → P2 is also the delivery order; US1 alone is a shippable increment (saved order, no folders).
- The pure operations (T017, T018, T023, T028) share one file, `lib/rail/arrangement.ts`; they are marked `[P]` against other lanes, not against each other.

## Parallel opportunities

- Phase 2 lanes: {T002–T010 engine and HTTP} ∥ {T012 pure arrangement} ∥ {T014 hit test}; T004 and T006 and T008 and T010 are tests or SQL that run beside their implementation.
- Phase 3: T017 ∥ T018 (same file, different functions: coordinate) while T019 waits for them.
- Phase 4: T021 ∥ T023.
- Phase 5: T027 (phone) runs beside T025–T026.
- Phase 7: T031 ∥ T032.

## Implementation strategy

1. **MVP**: Phases 1–3. Saved, cross-device order with the old order adopted; no folder UI yet. Safe to ship alone behind nothing: the rail looks the same.
2. **Folders**: Phases 4–5 (all P1). Ship together; a folder you can make but not open is not releasable.
3. **Rearranging**: Phase 6, then Polish.
4. Throughout: design first (the mockup is approved), then `design/` with its stories, then `webui/`; each lane's tests run alone (`cargo test -p vizier-core rail`, `cargo test -p vizier-http --test rail`, `npm test` in `design/` and `webui/`).
