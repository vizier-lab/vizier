import { useEffect, useId, useRef, useState, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useAgentColors } from "../../lib/useSchemeColors";
import { PORTRAIT_SIZE } from "../AgentPortrait/AgentPortraits";
import { DOTS, FIELD_DOT, MARK_DOT, OPEN_MS, openingOf } from "./dots";

/** How large the card is while it is held; its words are drawn for this size. */
export const HELD_SCALE = 0.6;

const REACH = 110;
const LAP_MS = 2280;
const RING_CELLS = 12;

export type AgentFileCardProps = {
  /**
   * Held: over a place that takes it. Reading: let go of, and being sent and checked. Failed: no
   * agent came out of it. Read: `portrait` is known.
   */
  state: "held" | "reading" | "failed" | "read";
  /** Held: what letting go does, and what is taken. */
  label?: ReactNode;
  hint?: ReactNode;
  /** Held: where it is over the window, each from 0 to 1. The light on it moves with it. */
  at?: { x: number; y: number };
  /** Read: the agent's `AgentPortrait`. */
  portrait?: ReactNode;
  /** Read: the face comes through the dots, once. Otherwise it is simply there. */
  arriving?: boolean;
  onArrived?: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

const still = () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

/**
 * An agent's file as a card, before and after it is known whose it is: its back is the mark on a
 * field of dots, and the agent's portrait shows through those same dots, which grow until they join.
 * The size of a portrait; a held one is shown at `HELD_SCALE`.
 */
export function AgentFileCard({ state, label, hint, at, portrait, arriving = false, onArrived, className, ...rest }: AgentFileCardProps) {
  const opening = state === "read" && arriving;
  return (
    <div data-no-portrait className={cx("relative h-336 w-240 shrink-0", className)} {...rest}>
      {(state !== "read" || opening) && <Back state={state} at={at} />}
      {state === "held" && (
        <div className="absolute inset-x-0 bottom-24 flex justify-center">
          <div className="origin-bottom text-center whitespace-nowrap" style={{ transform: `scale(${1 / HELD_SCALE})` }}>
            <p className="type-ui-strong text-fg">{label}</p>
            {hint && <p className="type-small text-muted">{hint}</p>}
          </div>
        </div>
      )}
      {state === "read" && (opening ? <Opening onOpen={onArrived}>{portrait}</Opening> : portrait)}
    </div>
  );
}

function Back({ state, at }: Pick<AgentFileCardProps, "state" | "at">) {
  const canvas = useRef<HTMLCanvasElement>(null);
  // Read for their changes: a new theme means the canvas has to be drawn again.
  const colors = useAgentColors();
  const [x, y] = [at?.x ?? 0.4, at?.y ?? 0.2];
  useEffect(() => {
    const el = canvas.current;
    const pen = el?.getContext?.("2d");
    if (!el || !pen) return;
    const { width, height } = PORTRAIT_SIZE;
    const scale = window.devicePixelRatio || 1;
    el.width = width * scale;
    el.height = height * scale;
    const ink = getComputedStyle(el).color;
    // Further than the card itself, so the light also comes and goes.
    const light = { x: x * width * 1.25 - 30, y: y * height * 0.9 - 20 };
    const started = performance.now();
    const moving = state === "reading" && !still();
    let frame = 0;
    const draw = (now: number) => {
      pen.setTransform(scale, 0, 0, scale, 0, 0);
      pen.clearRect(0, 0, width, height);
      pen.fillStyle = ink;
      const ring = moving ? (((now - started) / LAP_MS) % 1) * RING_CELLS - 1 : -Infinity;
      for (const dot of DOTS) {
        const near = state === "held" ? Math.max(0, 1 - Math.hypot(dot.x - light.x, dot.y - light.y) / REACH) : 0;
        const lit = Math.max(0, 1 - Math.abs(ring - dot.far) / 1.5);
        // The field goes out above the words.
        const quiet = state === "held" ? Math.min(1, Math.max(0, (250 - dot.y) / 60)) : 1;
        let radius = dot.mark ? MARK_DOT + near * 1.1 - (moving ? (1 - lit) * 0.9 : 0) : FIELD_DOT + near * 2.1 + lit * 1.7;
        let alpha = dot.mark ? 0.92 : (0.2 + near * 0.45 + lit * 0.35) * quiet;
        if (state === "failed") [radius, alpha] = dot.mark ? [MARK_DOT / 2, 0.34] : [FIELD_DOT, 0.14];
        if (alpha <= 0) continue;
        pen.globalAlpha = alpha;
        pen.beginPath();
        pen.arc(dot.x, dot.y, radius, 0, Math.PI * 2);
        pen.fill();
      }
      if (moving) frame = requestAnimationFrame(draw);
    };
    draw(started);
    return () => cancelAnimationFrame(frame);
  }, [state, x, y, colors]);
  return (
    <div aria-hidden className="absolute inset-0 overflow-hidden rounded-2xl surface-glass">
      <canvas ref={canvas} className="absolute inset-0 size-full text-fg" />
      <span className="absolute inset-0 rounded-2xl portrait-edge" />
    </div>
  );
}

/** Uncovers what is in it through the card's dots. */
function Opening({ onOpen, children }: { onOpen?: () => void; children: ReactNode }) {
  const id = useId();
  const path = useRef<SVGClipPathElement>(null);
  const [open, setOpen] = useState(false);
  const said = useRef(onOpen);
  said.current = onOpen;
  useEffect(() => {
    let frame = 0;
    const started = performance.now();
    const step = (now: number) => {
      const ms = still() ? OPEN_MS : now - started;
      [...(path.current?.children ?? [])].forEach((hole, i) => hole.setAttribute("r", String(openingOf(DOTS[i], ms))));
      if (ms < OPEN_MS) return void (frame = requestAnimationFrame(step));
      setOpen(true);
      said.current?.();
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, []);
  return (
    // Solid behind the portrait's glass, or the dots of the back would show through it.
    <div className="absolute inset-0 rounded-2xl bg-panel" style={open ? undefined : { clipPath: `url(#${CSS.escape(id)})` }}>
      <svg aria-hidden width={0} height={0} className="absolute">
        <clipPath ref={path} id={id}>
          {DOTS.map((dot) => (
            <circle key={`${dot.x}-${dot.y}`} cx={dot.x} cy={dot.y} r={0} />
          ))}
        </clipPath>
      </svg>
      {children}
    </div>
  );
}
