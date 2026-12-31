import { MARK_ROWS } from "../../brand/Mark/geometry";
import { PORTRAIT_SIZE } from "../AgentPortrait/AgentPortraits";

/** Between two dots; the first is half of it from the left edge. */
const PITCH = 20;
/** How far the first row is from the top, and which row and column the mark starts at. */
const TOP = 8;
const MARK_AT = 2;
const COLUMNS = PORTRAIT_SIZE.width / PITCH;
const ROWS = Math.ceil((PORTRAIT_SIZE.height - TOP) / PITCH);

/** A dot of the mark, and one of the field around it, at rest. */
export const MARK_DOT = 6.25;
export const FIELD_DOT = 1.7;
/** Past half a cell's diagonal, so neighbours have joined and nothing is left between them. */
export const JOINED = 14.6;

const GROW_MS = 420;
const FIELD_WAIT_MS = 90;
const PER_CELL_MS = 34;

export type Dot = { x: number; y: number; mark: boolean; /** Cells from the middle of the mark. */ far: number };

/** The back of the card: the mark on the same grid as the field around it. */
export const DOTS: Dot[] = Array.from({ length: ROWS * COLUMNS }, (_, i) => {
  const [row, column] = [Math.floor(i / COLUMNS), i % COLUMNS];
  const cell = MARK_ROWS[row - MARK_AT]?.[column - MARK_AT];
  return {
    x: column * PITCH + PITCH / 2,
    y: row * PITCH + TOP,
    mark: cell === "#" || cell === "*",
    far: Math.hypot(column - MARK_AT - 3.5, row - MARK_AT - 3.5),
  };
});

/** How large a dot's opening is `ms` after the face began to show: the mark's first, then outwards. */
export function openingOf(dot: Dot, ms: number): number {
  const p = Math.min(1, Math.max(0, (ms - (dot.mark ? 0 : FIELD_WAIT_MS) - dot.far * PER_CELL_MS) / GROW_MS));
  if (p === 0) return 0;
  const from = dot.mark ? MARK_DOT : FIELD_DOT;
  return from + (1 - (1 - p) ** 3) * (JOINED - from);
}

/** When the last dot has joined its neighbours. */
export const OPEN_MS = Math.max(...DOTS.map((d) => (d.mark ? 0 : FIELD_WAIT_MS) + d.far * PER_CELL_MS)) + GROW_MS;
