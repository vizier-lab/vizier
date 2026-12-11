# Research: Saved Rail Order and Folders

No `NEEDS CLARIFICATION` was left by the spec. These are the design decisions the plan rests on, each with what was weighed.

## D1. One row per person, holding the whole arrangement

**Decision**: a new table `rail_arrangement (user_id PRIMARY KEY → "user" ON DELETE CASCADE, body TEXT, updated_at TEXT)`. `body` is the arrangement as JSON. It is always read and written whole.

**Rationale**: the arrangement is small, personal, and meaningful only as a whole (an order and a grouping). One row makes a write atomic without transactions across rows, needs no position renumbering, and is the same `TEXT` column on SQLite and PostgreSQL, so the `Dialect` boundary has nothing to hide. Deleting a person deletes it by the foreign key, like `platform_link`.

**Alternatives**:
- *A row per entry with a position column.* Every move renumbers rows or needs fractional positions, and a partial write can leave a half-moved folder. Nothing queries entries individually.
- *A column on `user`.* That table is read on every request and has its own migrations; the document is rarely read and often rewritten.
- *A generic per-person key-value preferences table.* No such table exists, and nothing else needs one yet (constitution I: add the abstraction when the second use appears). Adding it later is a migration of one row type.

## D2. The shape of an entry

**Decision**: each section is a list of entries; an entry is `{type:"tile", id}` or `{type:"folder", id, tiles:[id…]}`. A tile id is an agent id in the `agents` section and an app id in the `apps` section. A folder id is chosen by the client (a `nanoid`) and is opaque to the server.

**Rationale**: a section already means "this kind", so the kind rule (spec FR-008) is structural: a folder cannot hold the other kind because it lives in one section. A stored folder id gives the UI a stable key for drag, focus and animation; deriving one from the first member would change when that member leaves. A tagged enum becomes a discriminated union in the generated OpenAPI types.

**Alternatives**: bare strings with a nested array for a folder (no stable folder key, no room to add a field); one flat list with `agent:`/`app:` prefixes as the old key did (it encoded the kind into the id and made "a folder holds one kind" a runtime check).

## D3. A small resource, `GET` and `PUT`, with a partial replace

**Decision**: `GET /auth/users/me/rail` returns the saved arrangement or `null`. `PUT` takes `{agents?, apps?}` and replaces each section it names and leaves the others as stored, in one storage transaction. See [contracts/http-rail.md](contracts/http-rail.md).

**Rationale**: after any gesture the client already holds the full ordered section, so replacing a section is the simplest correct write. The partial form exists for the one case where the client must not speak for a section: apps hidden on an install without apps must keep their stored order (spec edge case), so the client sends only `agents`. It lives under `/auth/users/me/…` beside connections, so the target is always the caller and no id appears in the path or body (spec FR-021).

**Alternatives**: a `PATCH` of operations (`move`, `group`, `ungroup`) needs a second place that knows the grouping rules and conflict handling, for no gain at this size; `PUT` of everything always would let a client without apps erase the apps order.

## D4. Concurrency: the last write wins

**Decision**: no version number or `If-Match`. A window brings in changes made elsewhere when it loads.

**Rationale**: the spec states it (two windows, most recent change wins, no error). A stale window that drags a tile sends its own view of a section and overwrites the other window's change to that section; the cost is a repeated drag, and it needs one person in two windows moving tiles within seconds of each other.

**Alternatives**: an `updated_at` precondition with a `409` and a merge or refresh on the client. It adds a conflict state to the UI and to the store for a case the spec accepts. If it turns out to bite, `updated_at` is already stored and returned, so the precondition can be added without a migration.

## D5. The server validates structure, never existence; the client prunes

**Decision**: the service rejects a malformed arrangement (rules in [data-model.md](data-model.md)) but accepts ids it does not know. It never removes an id on its own. The WebUI drops ids that are not visible (deleted agents, lost shares, apps off) when it shows the rail, and the next save of that section carries the cleaned list. The apps section is never touched while apps are off (D3).

**Rationale**: whether a tile is visible depends on the caller's access, on shares and on the apps capability, which are decisions the rail already makes per request. Pruning on the server would need a cross-person sweep from agent deletion and share removal, touching two other concerns for housekeeping nobody sees. An empty folder cannot be saved (the service rejects it), so the client removes a folder the moment it empties.

**Accepted consequence**: an agent deleted and later created again with the same id reappears where it was (and in its folder). That is harmless and arguably what the person wants.

## D6. Dragging moves from `Reorder` to pointer hit-testing

**Decision**: replace motion's `Reorder.Group/Item` in the design `Rail` with pointer-event dragging. A pure function (`railDrag.ts`) takes the pointer position, the dragged tile and the tiles' rectangles and answers `{type:"reorder", before|after, target}`, `{type:"group", target}` (a tile or a closed folder), `{type:"add", folder}` (the open folder's header) or `null`. Zones: the middle 40% of a tile groups, the outer 30% on each side reorders; an open folder's header reorders before it on its top half and adds on its bottom half; a folder, a tile of the other kind and a pending tile are never group targets. A drag starts after 5 px of movement so a click stays a click; `Escape` cancels. `motion`'s `layout` prop still animates the neighbours moving apart.

**Rationale**: `Reorder` only knows "swap with the neighbour", so it cannot express "drop onto the middle of this one" or "leave this container for that list". The mockup's playable frame was built this way and the interaction was checked in the browser. The hit test being a pure function makes every rule in the spec's stories a unit test.

**Alternatives**: a drag-and-drop library (a new dependency, constitution I); keeping `Reorder` and adding a separate "group" handle or menu (breaks the single gesture the person asked for); the HTML5 drag API (no control over the ghost, poor on touch).

**Keyboard and menus** (spec FR-017): Alt+↑/↓ keeps moving a tile within its list or its folder. A tile inside a folder gets "Move out of folder" in its right-click menu: the agent's existing menu gains the item, and an app tile, which has no menu today, gets a one-item menu (`RailTileMenu`) so the rule holds for both. A folder's menu has Ungroup only.

## D7. The store is optimistic and saves behind the scenes

**Decision**: `stores/rail.ts` replaces `stores/railOrder.ts`. It holds the arrangement, `loaded`, and the set of open folders (memory only, D9). A change updates the state at once, marks the sections dirty and schedules a save 400 ms after the last change; at most one request is in flight and a newer change waits for it, then sends the latest value. If a save fails the store tells the person (a toast) and refetches, so the rail shows what the server holds (spec FR-006). The rail's list waits for `loaded` so it never paints the default order and then jumps; a failed first load counts as loaded with no arrangement.

**Rationale**: matches spec FR-003 (immediate result, no manual save) and SC-004. Debouncing keeps a fast series of moves to one request. The refetch-on-failure rule is what makes "what you see is never different from what will be there next time" true.

**Alternatives**: save on every change (a request per frame of a drag-end storm is avoided anyway because a drag saves once at drop, but keyboard moves repeat quickly); keep a local cache as the first paint (a second copy of the truth that could disagree).

## D8. Adopting the old browser order, once

**Decision**: when `GET` returns `null` and `localStorage['vizier.rail.order']` has a value, the store converts it (agents by id, apps from `app:<id>`, via the old `splitStored`) and `PUT`s it, then removes the key. If the `PUT` fails the key stays and the next load tries again. A person who already has a saved arrangement never adopts.

**Rationale**: spec FR-004 and SC-002. The old key is per browser, not per person, so on a browser shared by two people the first one to sign in takes it. That was already true of the old order (both saw the same one), so nothing is lost that the person could rely on.

**Compatibility**: this is temporary code for #82 (remove with the key before 1.0.0), added to that checklist when built.

## D9. Open folders are view state

**Decision**: which folders are open is held in memory in the store and starts empty. It is not saved and not sent.

**Rationale**: spec FR-015 and the assumptions. A folder open on a laptop should not open on a phone, and saving it would turn every click on a chevron into a write. Remembering it across reloads can be added in the browser later without changing the document.

## D10. The phone shows the arrangement as groups

**Decision**: `useRailList` returns entries (tiles and folders) instead of two flat lists, and the phone's agent switcher sheet and Home list render a folder as a disclosure group that opens and closes, using the pattern those screens already have for groups. They offer no dragging (spec Assumptions).

## D11. The folder tile's preview

**Decision**: the tile is a 42 px square with a 2×2 grid of 15 px minis (the mockup's sizes). Agent minis draw the agent's face through a new `mini` size of `Sigil` (box 15, grid 11), so profiles (spec 077) show on folders; app minis draw the app's icon or letter. More than four members show three and a count. The badge is the sum of unread; the marker is on the folder when an open page belongs to a member and the folder is closed.

**Rationale**: one drawing path for faces (`Sigil`), so a color or style change reaches folders for free; no folder-specific art.

## D12. Where the old code goes

`lib/apps/rail.ts` (`arrange`, `splitStored`, `storedKeys`) is replaced by `lib/rail/arrangement.ts`, which keeps what is still needed (arranging visible tiles against a stored list, appending the unnamed at the end) and adds folders and the drop operations. `stores/railOrder.ts` is deleted once nothing reads it; `lib/remember.ts` stays.

## Out of this plan

Naming, coloring or sharing folders, mixed or nested folders, saving which folders are open, and a keyboard route to create a folder are named in the spec as not part of this feature.
