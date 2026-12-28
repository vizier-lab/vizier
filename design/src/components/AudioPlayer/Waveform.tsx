import { useLayoutEffect, useRef, useState } from "react";
import { cx } from "../../lib/cx";

/** A dot and the gap after it. */
const PITCH = 4;
/** The display's own padding, both sides. */
const EDGE = 12;
/** At or under this a call is silent. */
const REST = 0.12;

/** How many of a column's five dots a level lights: one, three or all, around the middle. */
export function litDots(level: number): number {
  // Even thirds: rounding would give the middle step half the range, and speech lives there.
  return 1 + 2 * Math.min(2, Math.floor(Math.max(0, level) * 3));
}

/** `levels` stretched or squeezed to `n` bars, so the shape survives any width. */
export function resampleLevels(levels: number[], n: number): number[] {
  if (n <= 0 || levels.length === 0) return [];
  if (levels.length === n) return levels;
  return Array.from({ length: n }, (_, i) => {
    const at = n === 1 ? 0 : (i * (levels.length - 1)) / (n - 1);
    const lo = Math.floor(at);
    const hi = Math.min(levels.length - 1, lo + 1);
    return levels[lo] + (levels[hi] - levels[lo]) * (at - lo);
  });
}

/** The newest `n` levels, newest last, with silence before them while there are fewer. */
export function tailLevels(levels: number[], n: number): number[] {
  if (n <= 0) return [];
  const tail = levels.slice(-n);
  return [...Array<number>(n - tail.length).fill(0), ...tail];
}

/**
 * An audio level series (0–1) on a small dot-matrix display, five dots high, sunk into what it is
 * on. Columns before `progress` (0–1) are lit. It fills the width it is given, a column every 4px,
 * resampling `levels` to fit; with no room to grow it keeps one column per level. `live` draws a
 * microphone as it is heard: one column per level, the newest at the right, scrolling left as
 * levels arrive. `voice` says whose sound it is in a call: the agent's is live-colored, or in `color` when it has one, and silence
 * is a faint line rather than lit dots.
 */
export function Waveform({ levels, progress = 1, live, voice, color, className }: { levels: number[]; progress?: number; live?: boolean; voice?: "person" | "agent"; color?: string; className?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const fit = width ? Math.max(1, Math.floor(width / PITCH)) : levels.length;
  const columns = live ? tailLevels(levels, fit) : width ? resampleLevels(levels, fit) : levels;
  const lit = voice === "agent" ? "text-live" : "text-fg";
  return (
    <span
      aria-hidden
      // The dots never size the row: it starts at one column per level and grows into what is free.
      style={{ flexBasis: levels.length * PITCH + EDGE }}
      className={cx("flex min-w-0 shrink grow overflow-hidden rounded-sm well px-6 py-4 shadow-well", className)}
    >
      <span ref={box} className="flex min-w-0 grow justify-center overflow-hidden">
        {/* Whole cells only, so no dot is cut at the edge. The unlit dots are one background, not elements. */}
        <span className="flex h-20 shrink-0 items-center text-unlit/50 dot-cells" style={{ width: fit * PITCH }}>
          {columns.map((l, i) => {
            const on = i / columns.length < progress && !(voice && l <= REST);
            return (
              <span
                key={i}
                className={cx("w-4 shrink-0 dot-cells", on ? lit : "text-faint/60")}
                style={{ height: litDots(l) * PITCH, ...(on && voice === "agent" && color ? { color } : null) }}
              />
            );
          })}
        </span>
      </span>
    </span>
  );
}

/** A deterministic level series for stories. It is nobody's sound: never show it as a recording's. */
export function sampleLevels(n: number, seed = 7) {
  let x = seed;
  return Array.from({ length: n }, () => {
    x = (x * 9301 + 49297) % 233280;
    return 0.2 + (x / 233280) * 0.8;
  });
}
