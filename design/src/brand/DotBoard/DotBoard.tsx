import { useEffect, useLayoutEffect, useRef, useState, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useAgentColors, useSchemeColors } from "../../lib/useSchemeColors";
import { MARK_ROWS } from "../Mark/geometry";

export type DotBoardProps = {
  /** What the mark's star stands for is up: it lights and breathes. Otherwise it is a dot like the rest. */
  live?: boolean;
  /** Something is being waited for: rings run out from the mark. */
  busy?: boolean;
  /** The mark grows out of the field as the board appears, its star last. For a first visit only. */
  arriving?: boolean;
  /** At the top left, usually the wordmark. */
  header?: ReactNode;
  /** One line at the foot. */
  footer?: ReactNode;
  /** What stands under the mark, in a 360px column. */
  children: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

// The field's dots are 16 apart. The mark has a cell per dot, or half that when room is short.
const PITCH = 16;
const CELLS = MARK_ROWS.length;
const LARGE = PITCH * CELLS;
const SMALL = LARGE / 2;
const REACH = 120;
const RING = 60;
const LAP = 1600;
/** How long the mark takes to arrive, in seconds, and when its star does. */
const ARRIVAL = 1.55;
const STAR_AT = 1.05;
/** Space over the mark, and the most a column takes before the space grows with the window. */
const TOP = 40;
const TOP_SMALL = 24;
const COLUMN = 600;
const BETWEEN = 20;

const clamp = (n: number) => Math.min(1, Math.max(0, n));
const easeOut = (n: number) => 1 - (1 - clamp(n)) ** 4;
const still = () => window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;

/**
 * The dot board (B4): the page's inset as one field of dots with the mark drawn on it, and one column
 * of content under it. Dots light around the pointer. The mark keeps its place while the content
 * changes, and gets smaller when the content would not fit under it. Fills its container.
 */
export function DotBoard({ live = false, busy = false, arriving = false, header, footer, children, className, ...rest }: DotBoardProps) {
  const board = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const middle = useRef<HTMLDivElement>(null);
  const mark = useRef<HTMLDivElement>(null);
  const column = useRef<HTMLDivElement>(null);
  const head = useRef<HTMLDivElement>(null);
  const pointer = useRef<{ x: number; y: number } | null>(null);
  const born = useRef<number | null>(null);
  const [fit, setFit] = useState({ small: false, top: TOP });
  const [size, setSize] = useState("");
  // Read for their changes: a new theme means the canvas has to be drawn again.
  const agentColors = useAgentColors();
  const schemeColors = useSchemeColors();

  useLayoutEffect(() => {
    const measure = () => {
      const room = middle.current?.clientHeight ?? 0;
      const content = column.current?.offsetHeight ?? 0;
      if (!room) return;
      const spare = room - content - LARGE - BETWEEN * 2;
      const small = spare < TOP;
      // The same for every step of a flow, unless one needs the room.
      const top = small ? TOP_SMALL : Math.max(TOP, Math.min(spare, Math.round((room - COLUMN) / 2)));
      setFit((was) => (was.small === small && was.top === top ? was : { small, top }));
      const box = board.current!;
      setSize(`${box.clientWidth}x${box.clientHeight}x${content}`);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const seen = new ResizeObserver(measure);
    for (const el of [board.current, middle.current, column.current]) if (el) seen.observe(el);
    return () => seen.disconnect();
  }, []);

  useEffect(() => {
    const box = board.current;
    const ctx = canvas.current?.getContext?.("2d");
    if (!box || !ctx || !canvas.current || !mark.current || !column.current) return;
    if (arriving && born.current === null) born.current = still() ? -Infinity : performance.now();

    const width = box.clientWidth;
    const height = box.clientHeight;
    const scale = window.devicePixelRatio || 1;
    canvas.current.width = width * scale;
    canvas.current.height = height * scale;
    const style = getComputedStyle(box);
    const ink = style.getPropertyValue("--vz-ink");
    const unlit = style.getPropertyValue("--vz-unlit");

    let frame = 0;
    const started = performance.now();
    const moving = busy && !still();

    const draw = (now: number) => {
      const edge = box.getBoundingClientRect();
      const m = mark.current!.getBoundingClientRect();
      const c = column.current!.getBoundingClientRect();
      const cell = m.width / CELLS;
      const left = m.left - edge.left + cell / 2;
      const top = m.top - edge.top + cell / 2;
      const middleX = left + 3.5 * cell;
      const middleY = top + 3.5 * cell;
      const far = Math.hypot(width, height);
      const age = arriving && born.current !== null ? (now - born.current) / 1000 : Infinity;

      // What is written needs quiet ground: the field thins out behind the column and the wordmark.
      const quietX = c.left - edge.left + c.width / 2;
      const quietY = c.top - edge.top + c.height / 2;
      const h = head.current;
      const headWidth = h ? h.offsetWidth / 2 : 0;

      const ring = moving ? (((now - started) / LAP) % 1) * far * 0.62 : age < ARRIVAL ? easeOut((age - 0.55) / 0.95) * far * 0.7 : -1;
      const ringLight = moving ? 0.9 : clamp((ARRIVAL - age) * 1.6);

      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      ctx.clearRect(0, 0, width, height);
      const dot = (x: number, y: number, r: number, color: string, alpha: number) => {
        ctx.globalAlpha = alpha;
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
      };

      for (let x = left - Math.ceil(left / PITCH) * PITCH; x < width + PITCH; x += PITCH) {
        for (let y = top - Math.ceil(top / PITCH) * PITCH; y < height + PITCH; y += PITCH) {
          if (Math.abs(x - middleX) < m.width / 2 + cell / 2 && Math.abs(y - middleY) < m.width / 2 + cell / 2) continue;
          let here = clamp((Math.hypot((x - quietX) / (c.width / 2 + 50), (y - quietY) / (c.height / 2 + 30)) - 0.92) / 0.5);
          if (headWidth) here *= clamp((Math.hypot((x - 24 - headWidth) / (headWidth + 76), (y - 28) / 52) - 0.8) / 0.7);
          if (footer && y > height - 48) here *= 0.25;
          if (!here) continue;
          const at = pointer.current;
          let light = at ? clamp(1 - Math.hypot(x - at.x, y - at.y) / REACH) : 0;
          if (ring >= 0) light = Math.max(light, clamp(1 - Math.abs(Math.hypot(x - middleX, y - middleY) - ring) / RING) * ringLight);
          if (light > 0.02) dot(x, y, 1.2 + light * 2, ink, here * (0.28 + 0.5 * light));
          else dot(x, y, 1.2, unlit, here * 0.85);
        }
      }

      const small = (cell / PITCH) * 1.2;
      const big = cell * 0.29;
      MARK_ROWS.forEach((row, j) =>
        [...row].forEach((ch, i) => {
          const x = left + i * cell;
          const y = top + j * cell;
          if (ch === ".") {
            if (cell === PITCH) dot(x, y, small, unlit, 0.85);
            return;
          }
          // Lit, the star is an element of its own, so it can breathe without the canvas.
          if (ch === "*" && live) return;
          const grown = easeOut((age - 0.1 - (CELLS - 1 - j) * 0.07 - Math.abs(i - 3.5) * 0.015) / 0.4);
          dot(x, y, small + (big - small) * grown, grown > 0 ? ink : unlit, 1);
        }),
      );
      if (moving || age < ARRIVAL) frame = requestAnimationFrame(draw);
      else frame = 0;
    };
    draw(performance.now());

    const once = () => {
      if (!frame) frame = requestAnimationFrame(draw);
    };
    const move = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      const edge = box.getBoundingClientRect();
      pointer.current = { x: e.clientX - edge.left, y: e.clientY - edge.top };
      once();
    };
    const leave = () => {
      pointer.current = null;
      once();
    };
    const scroller = middle.current;
    box.addEventListener("pointermove", move);
    box.addEventListener("pointerleave", leave);
    scroller?.addEventListener("scroll", once);
    return () => {
      cancelAnimationFrame(frame);
      box.removeEventListener("pointermove", move);
      box.removeEventListener("pointerleave", leave);
      scroller?.removeEventListener("scroll", once);
    };
  }, [arriving, busy, live, fit, size, footer, agentColors, schemeColors]);

  const markSize = fit.small ? SMALL : LARGE;
  const cell = markSize / CELLS;
  const star = cell * 0.58;
  return (
    <div ref={board} className={cx("relative isolate flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden", className)} {...rest}>
      <canvas ref={canvas} aria-hidden className="pointer-events-none absolute inset-0 -z-10 size-full" />
      <header className="flex h-56 shrink-0 items-center px-24">
        <div ref={head} className="flex">
          {header}
        </div>
      </header>
      <div ref={middle} className="flex min-h-0 flex-1 flex-col items-center overflow-y-auto px-24 scrollbar-none">
        <div ref={mark} aria-hidden className="relative shrink-0" style={{ width: markSize, height: markSize, marginTop: fit.top, marginBottom: BETWEEN }}>
          {live && (
            <span
              className="absolute animate-pop-in motion-reduce:animate-none"
              style={{ width: star, height: star, top: (cell - star) / 2, right: (cell - star) / 2, animationDelay: arriving ? `${STAR_AT}s` : undefined }}
            >
              <span className="absolute inset-0 animate-live-glow motion-reduce:animate-none">
                <span className="absolute top-1/2 left-1/2 size-[360%] -translate-1/2 live-halo" />
                <span className="absolute inset-0 rounded-pill bg-live" />
              </span>
            </span>
          )}
        </div>
        <div ref={column} className="flex w-full max-w-360 shrink-0 flex-col">
          {children}
        </div>
        <div aria-hidden className="h-20 shrink-0" />
      </div>
      {footer && <footer className="flex h-48 shrink-0 items-center px-24">{footer}</footer>}
    </div>
  );
}
