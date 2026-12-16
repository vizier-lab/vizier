// Where a diagram is looked at from. The drawing never changes: its viewBox does, so lines and
// text stay sharp at any size.

/** The drawing's own area, from its viewBox. */
export type Area = { x: number; y: number; width: number; height: number };
/** The card's canvas, in screen pixels. */
export type Canvas = { width: number; height: number };
/** Screen pixels per unit of the drawing, and the point of it in the middle of the canvas. */
export type View = { scale: number; cx: number; cy: number };

const ROOM = 16;
const LEAST_HEIGHT = 160;
const MOST_HEIGHT = 460;
/** Full screen, a small drawing grows to fill the window, up to this. */
const MOST_FILL = 2;
export const MOST_SCALE = 4;
/** One press of a zoom button. */
export const ZOOM_STEP = 1.4;

const clamp = (n: number, low: number, high: number) => Math.min(high, Math.max(low, n));

/** The viewBox of an SVG's markup, or null when it has none to look through. */
export function areaOf(svg: string): Area | null {
  const box = /\bviewBox="([^"]+)"/.exec(svg)?.[1].trim().split(/[\s,]+/).map(Number);
  if (box?.length !== 4 || !box.every(Number.isFinite) || box[2] <= 0 || box[3] <= 0) return null;
  return { x: box[0], y: box[1], width: box[2], height: box[3] };
}

/** The scale that shows the whole drawing in a canvas this wide. A small drawing isn't blown up. */
export function fitScale(area: Area, width: number): number {
  return Math.min(1, Math.max(1, width - ROOM * 2) / area.width, (MOST_HEIGHT - ROOM * 2) / area.height);
}

/** As tall as the fitted drawing needs, within limits. */
export function canvasHeight(area: Area, width: number): number {
  return Math.max(LEAST_HEIGHT, Math.round(area.height * fitScale(area, width)) + ROOM * 2);
}

/** The scale that shows the whole drawing in a canvas of a set size, full screen. */
export function fillScale(area: Area, canvas: Canvas): number {
  const room = ROOM * 4;
  return Math.min(MOST_FILL, Math.max(1, canvas.width - room) / area.width, Math.max(1, canvas.height - room) / area.height);
}

/** The whole drawing, in the middle, at the scale that fits it. */
export function fitted(area: Area, scale: number): View {
  return { scale, cx: area.x + area.width / 2, cy: area.y + area.height / 2 };
}

/** The middle of the canvas stays on the drawing, so it can't be lost. */
function held(view: View, area: Area): View {
  return { ...view, cx: clamp(view.cx, area.x, area.x + area.width), cy: clamp(view.cy, area.y, area.y + area.height) };
}

/** Moves the drawing by this many screen pixels, as a hand would. */
export function panned(view: View, area: Area, dx: number, dy: number): View {
  return held({ ...view, cx: view.cx - dx / view.scale, cy: view.cy - dy / view.scale }, area);
}

/** Zooms with the point under `at` (the middle when left out) kept where it is, never out past `least`. */
export function zoomed(view: View, area: Area, canvas: Canvas, least: number, factor: number, at?: { x: number; y: number }): View {
  const scale = clamp(view.scale * factor, least, MOST_SCALE);
  const dx = at ? at.x - canvas.width / 2 : 0;
  const dy = at ? at.y - canvas.height / 2 : 0;
  return held({ scale, cx: view.cx + dx / view.scale - dx / scale, cy: view.cy + dy / view.scale - dy / scale }, area);
}

export function viewBox(view: View, canvas: Canvas): string {
  const width = canvas.width / view.scale;
  const height = canvas.height / view.scale;
  return [view.cx - width / 2, view.cy - height / 2, width, height].join(" ");
}
