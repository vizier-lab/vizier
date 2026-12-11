# Contract: the design `Rail`

What `design/src/components/Shell/Rail.tsx` asks of its user and tells it. It stays a presentational component: it holds the drag in progress and nothing else, and it knows no grouping rule beyond what a hit test needs.

## Props that change

```ts
type RailEntry =
  | { type: "tile"; item: RailItem }                                   // an agent or app tile as today
  | { type: "folder"; id: string; tiles: RailItem[]; open: boolean }; // tiles all of one kind

type RailProps = {
  agents: RailEntry[];          // was RailAgent[]
  apps: RailEntry[];            // was RailApp[]
  onArrange?: (section: RailSection, gesture: RailGesture) => void;  // was onReorder; tiles can be moved when set
  onToggleFolder?: (folderId: string) => void;                       // open or close in place
  // unchanged: homeHref, activeAgentId, activeAppId, createChoices, agentMenu, user, …
};

type RailGesture =
  | { kind: "reorder"; key: string; target: string; place: "before" | "after" }
  | { kind: "group";   key: string; target: string }   // onto a tile: a new folder in its place
  | { kind: "add";     key: string; folder: string }   // onto a folder
  | { kind: "step";    key: string; by: -1 | 1 }       // Alt+↑ / Alt+↓
  | { kind: "leave";   key: string }                    // "Move out of folder"
  | { kind: "ungroup"; folder: string };
```

Keys are `agent:<id>`, `app:<id>` and `folder:<id>` (`railKey`). The caller applies a gesture to its arrangement (webui `lib/rail/arrangement.ts`) and passes new entries back; the component never reorders on its own, so what it draws is always the caller's state.

## Gestures

| Do | Cue while held | On drop |
|---|---|---|
| move the pointer 5 px with a tile pressed | the tile lifts (scale 1.08, shadow); its place dims | |
| over the middle 40% of a tile of the same kind (not a folder, not pending) | target ringed, a `+` on its corner | `group` |
| over the middle of a closed folder, or the bottom half of an open folder's header | the same ring and `+` | `add` |
| over the outer 30% of a tile, or the gap, or the top half of an open folder's header | a 3 px line at the place | `reorder` |
| leaving an open folder's container | the container turns dashed | `reorder` into the list at the line |
| over another kind, a pending tile or a dragged folder over any tile or folder | no cue | nothing (the drop is dropped) |
| `Escape` while dragging | the drag is cancelled | nothing |

A press that does not move 5 px is a click (opens the tile, or toggles the folder).

## The folder tile

- Closed: 42 px, `raised` fill, `border-strong` border, a 2×2 grid of 15 px minis (agents drawn by `Sigil` size `mini`; apps by their icon or first letter). More than four members: three minis and a `+N`. A badge with the sum of the members' unread; the marker when an open page belongs to a member.
- Open: a container (54 px wide, `raised` fill, 14 px radius) with a chevron button on top that closes it, and the members as ordinary tiles below. The container is dashed while a member is being dragged out.
- Tooltip: `N agents` or `N apps`. Accessible name the same, with `, N unread` when there are any. The folder tile is a button (`aria-expanded`), not a link.

## Keyboard and menus

- A focused tile moves with Alt+↑ / Alt+↓ (`step`); `aria-keyshortcuts` as today. The line is also announced in the existing live region ("Vesta moved to place 2 of 4").
- Right-click a folder: Ungroup. Right-click a tile inside a folder: its existing menu (agents) or a one-item menu (apps) with "Move out of folder". Every menu closes with a visible control, `Escape` and an outside press (`useDismiss`).
- Dragging with the keyboard alone is not offered; making a folder is pointer-only (spec Assumptions).

## Stories (Storybook, the source of truth for the component)

At rest with folders; a folder with more than four members; open folder with an active member; drag over the middle of a tile (group cue); drag over a gap (line cue); drag out of an open folder (dashed container); a pending tile among folders; both themes. A story exists for each before `webui/` uses the new props.
