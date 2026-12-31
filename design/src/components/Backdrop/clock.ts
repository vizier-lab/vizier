import { useEffect, useState } from "react";

/** Scenes start in the middle of things, and carry on from page to page: one time for all of them. */
let time = 40;
let last = 0;

export const sceneTime = () => time;

/** Moves the time on for a frame at `now` (ms). It stands still while nothing is drawn, so nothing jumps afterwards. */
export function advance(now: number): number {
  if (now > last) {
    time += Math.min(0.1, (now - last) / 1000);
    last = now;
  }
  return time;
}

/** Calls `draw` about every `every` ms while `on` and the page is in sight. */
export function onBeat(draw: () => void, every: number): () => void {
  let frame = 0;
  let drawn = 0;
  const beat = (now: number) => {
    frame = requestAnimationFrame(beat);
    if (document.hidden || now - drawn < every - 2) return;
    drawn = now;
    advance(now);
    draw();
  };
  frame = requestAnimationFrame(beat);
  return () => cancelAnimationFrame(frame);
}

const REDUCED = "(prefers-reduced-motion: reduce)";

/** Whether the device asks for less motion, kept up to date. */
export function useLessMotion(): boolean {
  const [less, setLess] = useState(() => typeof window !== "undefined" && !!window.matchMedia?.(REDUCED).matches);
  useEffect(() => {
    const query = window.matchMedia?.(REDUCED);
    if (!query) return;
    const read = () => setLess(query.matches);
    read();
    query.addEventListener("change", read);
    return () => query.removeEventListener("change", read);
  }, []);
  return less;
}
