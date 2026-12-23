import { motion } from "motion/react";
import { scrimMotion } from "../../lib/Motion";

/** One lap, matching `--animate-comet-run`. */
const LAP_SECONDS = 5;

/*
 * The comet's shape, in hundredths of the border's length: a solid head, a tail fading behind it
 * on an eased curve, and a short soft edge ahead of it.
 */
const HEAD = 2;
const TAIL = 40;
const FRONT = 4;
// Each step is an animated dash drawn on the main thread, which typing and a streaming reply share.
const TAIL_STEPS = 32;
const FRONT_STEPS = 6;

const tailBrightness = (d: number) => (d <= HEAD ? 1 : Math.pow(1 - (d - HEAD) / (TAIL - HEAD), 2.2));
const frontBrightness = (d: number) => Math.pow(1 - d / FRONT, 1.5);

/**
 * Dashes reaching from the head, each further than the last, with opacities that layer into the
 * given brightness: a point is covered by every dash longer than its distance from the head, so
 * each dash's opacity is solved from the brightness wanted where it is the shortest one left.
 * Nested rather than laid end to end, so no seams show between them.
 */
function nested(lengths: number[], brightness: (d: number) => number) {
  const through = lengths.map((l, i) => 1 - brightness(((i === 0 ? 0 : lengths[i - 1]) + l) / 2));
  return lengths.map((length, i) => ({ length, opacity: 1 - through[i] / (i + 1 < lengths.length ? through[i + 1] : 1) }));
}

const steps = (from: number, to: number, n: number) => Array.from({ length: n }, (_, i) => from + ((to - from) * i) / (n - 1));

/** Behind the head: dashes ending at it. Ahead: dashes starting at it. */
const BEHIND = nested(steps(HEAD, TAIL, TAIL_STEPS), tailBrightness);
const AHEAD = nested(steps(FRONT / FRONT_STEPS, FRONT, FRONT_STEPS), frontBrightness);

/**
 * A comet circling the composer's border while the agent works. Dashes along the border's own outline keep one speed and one length all the way round,
 * where a turning gradient whips round the ends of a long, low box. The stroke is centred on the
 * border box's edge and the svg is clipped to the box's rounded outline, cutting away its outer half
 * on the corners as on the sides, so it lies exactly over the 1px border and
 * its fading tail shades the border's grey into the agent's color, or into the text colour for a
 * plain agent.
 */
export function CometRing() {
  const dash = (length: number, opacity: number, behind: boolean) => (
    <rect
      key={`${behind ? "b" : "a"}${length}`}
      width="100%"
      height="100%"
      // rounded-xl, the composer box's radius.
      rx={12}
      pathLength={100}
      fill="none"
      className="animate-comet-run stroke-(--composer-light) motion-reduce:animate-none"
      strokeWidth={2}
      strokeDasharray={`${length} ${100 - length}`}
      strokeOpacity={opacity}
      // At rest (reduced motion) the head stands at the outline's start: a dash behind it starts
      // that far back. Running, the animation sets the offset, and a dash behind runs that far
      // behind in the lap; one ahead starts at the head.
      strokeDashoffset={behind ? length : 0}
      style={behind ? { animationDelay: `${(length / 100 - 1) * LAP_SECONDS}s` } : undefined}
    />
  );
  return (
    <motion.svg {...scrimMotion} aria-hidden className="pointer-events-none absolute -top-px -left-px h-[calc(100%+2px)] w-[calc(100%+2px)] [clip-path:inset(0_round_var(--vz-radius-xl))]">
      {BEHIND.map(({ length, opacity }) => dash(length, opacity, true))}
      {AHEAD.map(({ length, opacity }) => dash(length, opacity, false))}
    </motion.svg>
  );
}
