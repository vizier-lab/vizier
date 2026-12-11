// What a dragged rail tile would do if it were dropped at a height. Pure, so every zone can be
// tested without a DOM: the rail measures its tiles and asks.

/** One place a tile could be dropped, measured. `top` and `height` are in the same space as `y`. */
export type DragTarget = {
  /** `agent:<id>`, `app:<id>` or `folder:<id>`. An open folder's header is `folder:<id>` too. */
  key: string;
  /** A tile or closed folder in the list, an open folder's header, or a tile inside an open folder. */
  type: "tile" | "folder" | "header" | "member";
  top: number;
  height: number;
  /** For a member: the key of the folder it is in. */
  parent?: string;
  /** Being created: it has no place in the order and takes no drop. */
  pending?: boolean;
};

export type Dragged = {
  key: string;
  isFolder: boolean;
  /** The folder it is in, if it is a member. */
  parent?: string;
  /** How many tiles that folder holds. */
  parentSize?: number;
};

export type Drop =
  | { type: "reorder"; target: string; place: "before" | "after" }
  | { type: "group"; target: string }
  | { type: "add"; folder: string };

/** The share of a tile's height, in the middle, where a drop groups instead of reordering. */
const GROUP_FROM = 0.3;
const GROUP_TO = 0.7;
/** How far past a tile's edge a pointer still counts as over it. */
const SLACK = 5;

/**
 * `targets` are the tiles of the dragged tile's own section, so another kind is never offered. The
 * answer is `null` when there is nothing to drop on.
 */
export function hit(y: number, dragged: Dragged, targets: readonly DragTarget[]): Drop | null {
  const candidates = targets.filter((t) => {
    if (t.key === dragged.key) return false;
    if (t.pending) return false;
    // A folder never goes inside a folder, and its own members are not a place for it.
    if (dragged.isFolder && (t.type === "member" || t.parent === dragged.key)) return false;
    // The folder a lone tile is leaving would vanish under it.
    if (dragged.parent && t.key === dragged.parent && dragged.parentSize === 1) return false;
    return true;
  });
  if (candidates.length === 0) return null;

  let over = candidates.find((t) => y >= t.top - SLACK && y <= t.top + t.height + SLACK);
  let inside = !!over && y >= over.top && y <= over.top + over.height;
  if (!over) {
    // In a gap or past the ends: the nearest tile, before or after by which side of it the pointer is.
    over = candidates.reduce((best, t) =>
      Math.abs(y - (t.top + t.height / 2)) < Math.abs(y - (best.top + best.height / 2)) ? t : best,
    );
    inside = false;
  }
  const r = (y - over.top) / over.height;
  const place = r < 0.5 ? "before" : "after";

  if (over.type === "header") return r < 0.5 ? { type: "reorder", target: over.key, place: "before" } : { type: "add", folder: over.key };
  if (over.type === "member" || dragged.isFolder) return { type: "reorder", target: over.key, place };
  if (inside && r > GROUP_FROM && r < GROUP_TO) {
    return over.type === "folder" ? { type: "add", folder: over.key } : { type: "group", target: over.key };
  }
  return { type: "reorder", target: over.key, place };
}
