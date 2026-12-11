# Data Model: Saved Rail Order and Folders

## The arrangement

One per person. Two ordered sections.

```json
{
  "agents": [
    { "type": "tile",   "id": "nancy" },
    { "type": "folder", "id": "f_8x2kq0", "tiles": ["orion", "vesta", "kite", "moss"] },
    { "type": "tile",   "id": "shen" }
  ],
  "apps": [
    { "type": "tile",   "id": "notes" },
    { "type": "folder", "id": "f_91ab3d", "tiles": ["budget", "trips"] }
  ]
}
```

| Part | Meaning |
|---|---|
| `agents`, `apps` | the two rail sections, top to bottom. A section is `[]` when the person has no tile there. |
| tile entry | one agent (in `agents`) or one app (in `apps`), by its id. |
| folder entry | a grouping with an id the client chose and an ordered list of tile ids, all of the section's kind. It has no name and no other property. |

### Rules (enforced by the service; the WebUI keeps them by construction)

1. A tile id appears at most once in a section, as a tile entry or inside one folder.
2. A folder id appears at most once in a section; 1–64 characters of `A–Z a–z 0–9 _ -`.
3. A folder has at least one tile. A folder with one tile is valid.
4. A tile id is 1–128 characters, with no control characters. The service does not check that the agent or app exists (research D5).
5. At most 1000 entries per section, at most 1000 tiles in one folder, and the whole body at most 256 KiB.
6. A folder holds no folder: the `tiles` list is of ids, not entries, so this is structural.

Any rule broken: `422` with code `rail_invalid` and a one-line reason (contracts/http-rail.md).

### Reading it against what the person can see (client)

The rail shows `arrange(visible, stored)`:

- an entry whose tile is not visible loses that tile; a folder left empty is dropped;
- a visible tile the section does not name goes to the end of the section, outside every folder;
- with nothing saved, agents are by name and apps in the order they were made, no folders (today's default).

The stored document is not rewritten by reading. A section is rewritten, cleaned, the next time the person changes that section.

## Table

`rail_arrangement`, created by `init_rail_schema` on SQLite and by `0022_rail_arrangement.sql` on PostgreSQL.

| Column | Type | Notes |
|---|---|---|
| `user_id` | `TEXT` primary key | `REFERENCES "user"(user_id) ON DELETE CASCADE`; `COLLATE "C"` on PostgreSQL like its sibling tables |
| `body` | `TEXT NOT NULL` | the arrangement as JSON, exactly the shape above |
| `updated_at` | `TEXT NOT NULL` | `time::stored_now()` |

No other table changes. `vizier storage migrate` copies the table because it discovers tables by name.

### Operations (the `RailStorage` trait)

| Method | Behavior |
|---|---|
| `get_rail(user_id) -> Option<RailArrangement>` | `None` when the person has no row. |
| `update_rail(user_id, agents: Option<Vec<RailEntry>>, apps: Option<Vec<RailEntry>>) -> RailArrangement` | one transaction: read the row (or an empty arrangement), replace the sections given, write it back, return the result. The service has already validated what is given. |

No fenced write: the arrangement is not in-flight work.

## State transitions

Those the WebUI applies, in `lib/rail/arrangement.ts` (pure, tested one per spec scenario):

| Gesture | Result |
|---|---|
| reorder before/after a tile or folder in the same list | the tile moves; if it came from a folder it leaves it, and an emptied folder is removed |
| group onto a tile | a new folder takes the target's place and holds target then dragged tile |
| add onto a folder | appended; a tile from another folder leaves that one |
| reorder inside an open folder | moves within `tiles` |
| move a folder | reorder only (never groups) |
| Ungroup | the folder's tiles replace it in the list, in order |
| Alt+↑/↓ | one place within the current list (the section or the folder) |
| Move out of folder | the tile goes in the section just after its folder |
| a tile goes away | removed wherever it is; an emptied folder is removed |

A drop onto a tile of the other kind, onto a pending (still being created) tile, or onto the dragged tile itself is no operation and saves nothing.
