import { ease } from "./color";

export type BackdropPage = "home" | "new" | "chat";

/** How opaque the middle of a conversation is, in percent, and the share of that in a new chat and on a phone. */
const CENTER = 88;
const NEW = 0.45;
const NARROW = 0.85;
/** Half the width that stays at its most opaque: a little inside the messages' column. */
const COLUMN = 295;
const STEPS = 24;

const panel = (percent: number) => `color-mix(in srgb, var(--vz-panel) ${percent.toFixed(1)}%, transparent)`;
const steps = Array.from({ length: STEPS + 1 }, (_, i) => i / STEPS);

/** The same color behind the prompt ruler: an oval round its marks, 23px in from the right edge. */
export const RULER_SHADE = `radial-gradient(ellipse 50px 50% at calc(100% - 23px) 50%, ${steps.map((t) => `${panel(CENTER * ease(1 - t))} ${(t * 100).toFixed(1)}%`).join(", ")})`;

/** The page's own color over a background, strongest where the words are and easing away. Null on Home. */
export function shadeOf(page: BackdropPage, narrow: boolean): string | null {
  if (page === "home") return null;
  const [from, to] = narrow ? [70, 250] : [84, 360];
  // It also sinks into the page's color under the message box.
  const foot = `linear-gradient(0deg, ${steps.map((t) => `${panel(97 * (1 - ease(t)))} ${Math.round(from + (to - from) * t)}px`).join(", ")})`;
  if (page === "new") {
    const inner = narrow ? 0.5 : 0.3;
    const stops = steps.map((t) => `${panel(CENTER * NEW * ease(1 - t))} ${((inner + (1 - inner) * t) * 100).toFixed(1)}%`);
    return `${foot}, radial-gradient(ellipse ${narrow ? "150% 62%" : "46% 56%"} at 50% 44%, ${stops.join(", ")})`;
  }
  if (narrow) return `${foot}, linear-gradient(${panel(CENTER * NARROW)}, ${panel(CENTER * NARROW)})`;
  const side = (t: number) => `max(0px, 50% - ${COLUMN}px) * ${t.toFixed(3)}`;
  const left = steps.map((t) => `${panel(CENTER * ease(t))} calc(${side(t)})`);
  const right = steps.map((t) => `${panel(CENTER * ease(t))} calc(100% - ${side(t)})`).reverse();
  return `${foot}, linear-gradient(90deg, ${[...left, ...right].join(", ")})`;
}
