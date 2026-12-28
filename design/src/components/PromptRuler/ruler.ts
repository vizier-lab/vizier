/** Space between two marks before the drum bends them together, in pixels. */
export const PITCH = 10;

/** The most marks the ruler shows; a longer conversation is thinned to this many. */
export const MAX_MARKS = 13;

/** Half of the drum's visible arc, in radians: how much the marks close up towards the ends. */
const HALF_ARC = 1.06;

/** Where slot `slot` of `count` starts, in pixels from the top. The marks sit evenly round a drum. */
export function slotTop(slot: number, count: number): number {
  const half = (count * PITCH) / 2;
  return half * (1 + Math.sin(((slot * 2) / count - 1) * HALF_ARC) / Math.sin(HALF_ARC));
}

/** The middle of a slot, where its mark is drawn. */
export const slotMiddle = (slot: number, count: number) => (slotTop(slot, count) + slotTop(slot + 1, count)) / 2;

/** How near a slot is to the front of the drum: 1 in the middle, less towards the ends. */
export const slotDepth = (slot: number, count: number) => Math.max(0, Math.cos((((slot + 0.5) * 2) / count - 1) * HALF_ARC));

/** The slot under a point `y` pixels from the ruler's top; beyond an end, the slot at that end. */
export function slotAt(y: number, count: number): number {
  let slot = 0;
  while (slot < count - 1 && slotTop(slot + 1, count) <= y) slot += 1;
  return slot;
}

/** The whole of a list as at most `max` marks, evenly thinned. `keep` always has a mark of its own. */
export function thin(total: number, keep: number, max = MAX_MARKS): number[] {
  const count = Math.min(max, total);
  if (count <= 1) return count === 1 ? [clamp(keep, 0, total - 1)] : [];
  const marks = Array.from({ length: count }, (_, i) => Math.round((i * (total - 1)) / (count - 1)));
  marks[Math.round((keep * (count - 1)) / (total - 1))] = keep;
  return marks;
}

/** The rows a search shows round the chosen one: up to `room` others, using the space an end leaves. */
export function rowsAround(total: number, at: number, room: number): { from: number; to: number } {
  const after = total - 1 - at;
  const above = Math.min(at, Math.max(Math.floor(room / 2), room - after));
  return { from: at - above, to: at + Math.min(after, room - above) };
}

export const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/** A trackpad moves one prompt for this many pixels. */
const TRACKPAD_STEP = 48;
/** One notch of a mouse wheel, as browsers report it in pixels. */
const NOTCH = 120;

/**
 * Turns wheel movement into whole prompts: one per notch of a mouse, however the device reports
 * it, while a trackpad's small deltas are summed so that they don't skip dozens.
 */
export function wheelSteps(carry: number, deltaY: number, deltaMode: number): { steps: number; carry: number } {
  if (deltaMode !== 0) return { steps: Math.sign(deltaY), carry: 0 };
  if (Math.abs(deltaY) >= 100) return { steps: Math.sign(deltaY) * Math.max(1, Math.round(Math.abs(deltaY) / NOTCH)), carry: 0 };
  // Turning back starts afresh, or the first nudge only undoes what was left over.
  const sum = Math.sign(carry) === -Math.sign(deltaY) ? deltaY : carry + deltaY;
  const steps = Math.trunc(sum / TRACKPAD_STEP);
  return { steps, carry: sum - steps * TRACKPAD_STEP };
}

/** "1,240", the way the counter writes numbers. */
export const count = (n: number) => n.toLocaleString("en-US");
