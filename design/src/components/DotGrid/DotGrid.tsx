import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

/** Seconds: one ripple, and what a dot waits per cell it is from the middle. */
const CYCLE = 1.3;
const STEP = 0.17;

/** When a dot of the 8×8 grid lights in a ripple from the middle. Negative: it is under way from the first frame. */
export function rippleDelay(i: number): string {
  return `${(Math.hypot((i % 8) - 3.5, Math.floor(i / 8) - 3.5) * STEP - CYCLE).toFixed(2)}s`;
}

/** Looks random, and is the same on every draw. */
const noise = (i: number, n: number) => {
  const v = Math.sin(i * 127.1 + n * 311.7) * 43758.5453;
  return v - Math.floor(v);
};

export type DotGridProps = {
  /** Its side in px. Under 22 the dots run together: use `DotLoader` beside a word. */
  size?: number;
  /** `ripple` for loading; `flicker` for a face that is not there yet. */
  motion?: "ripple" | "flicker";
  /** Only the lights, without the unlit dots: over a face that stays in view. */
  over?: boolean;
  /** Flicker only: the dots go out one by one, as the face takes their place. */
  leaving?: boolean;
  /** Accessible name. Decorative when omitted. */
  label?: string;
} & HTMLAttributes<HTMLSpanElement>;

/** Loading, on the 8×8 grid the agents' faces are drawn on. */
export function DotGrid({ size = 32, motion = "ripple", over, leaving, label, className, ...rest }: DotGridProps) {
  return (
    <span role={label ? "status" : undefined} aria-label={label} aria-hidden={label ? undefined : true} className={cx("inline-flex shrink-0", className)} {...rest}>
      <svg viewBox="0 0 16 16" width={size} height={size} aria-hidden>
        {Array.from({ length: 64 }, (_, i) => {
          const at = { cx: (i % 8) * 2 + 1, cy: Math.floor(i / 8) * 2 + 1, r: 0.7 };
          return (
            <g key={i} className={leaving ? "animate-dot-leave motion-reduce:animate-none motion-reduce:opacity-0" : undefined} style={leaving ? { animationDelay: `${(noise(i, 3) * 0.4).toFixed(2)}s` } : undefined}>
              {!over && <circle {...at} className="fill-unlit" />}
              <circle
                {...at}
                className={cx("fill-live opacity-0 motion-reduce:animate-none", motion === "ripple" ? "animate-dot-light" : "animate-dot-flicker")}
                style={{ animationDelay: motion === "ripple" ? rippleDelay(i) : `${(-4 * noise(i, 1)).toFixed(2)}s`, ...(motion === "flicker" ? { animationDuration: `${(1.1 + noise(i, 2)).toFixed(2)}s` } : null) }}
              />
            </g>
          );
        })}
      </svg>
    </span>
  );
}
