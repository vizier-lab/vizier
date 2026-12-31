import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type HTMLAttributes, type KeyboardEvent, type PointerEvent } from "react";
import { cx } from "../../lib/cx";
import { CopyText } from "../CodeBlock/CopyText";
import { Modal } from "../Dialog/Dialog";
import { FilterTabs } from "../FilterTabs/FilterTabs";
import { IconButton } from "../IconButton/IconButton";
import { areaOf, canvasHeight, fillScale, fitScale, fitted, MOST_SCALE, panned, viewBox, zoomed, ZOOM_STEP, type Area, type View } from "./diagramView";

export type DiagramBlockProps = {
  /** The text the diagram was drawn from: what Source shows and Copy copies. */
  code: string;
  /** The drawing, as SVG markup from a renderer that escapes its input. It is inserted as it is. */
  svg: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

// The renderer (Pele) colours a drawing from these, so a theme change repaints it without redrawing.
const COLOURS = {
  "--pele-bg": "var(--vz-surface)",
  "--pele-fg": "var(--vz-text)",
  "--pele-muted": "var(--vz-text-muted)",
  "--pele-line": "var(--vz-border-hover)",
  "--pele-surface": "var(--vz-raised)",
  "--pele-surface-alt": "var(--vz-pressed)",
  "--pele-border": "var(--vz-border-hover)",
  "--pele-accent": "var(--vz-ink)",
  "--pele-critical": "var(--vz-failed)",
  "--pele-error": "var(--vz-failed)",
  "--pele-font": "var(--font-sans)",
  "--pele-font-mono": "var(--font-mono)",
  "--pele-radius": "var(--vz-radius-md)",
  "--pele-series-1": "var(--vz-chart-1)",
  "--pele-series-2": "var(--vz-chart-2)",
  "--pele-series-3": "var(--vz-chart-3)",
  "--pele-series-4": "var(--vz-chart-4)",
  "--pele-series-5": "var(--vz-chart-5)",
  "--pele-series-6": "var(--vz-agent-cyan)",
  "--pele-series-7": "var(--vz-agent-orange)",
  "--pele-series-8": "var(--vz-agent-blue)",
} as CSSProperties;

/** How far a press moves before it is a drag. */
const SLOP = 3;
/** One press of an arrow key, in screen pixels. */
const NUDGE = 40;
/** Wheel turns closer together than this are one scroll. */
const WHEEL_GAP_MS = 250;

type Shown = "diagram" | "source";

/**
 * A drawn diagram, or the source it was drawn from. The drawing is dragged to look around it, and
 * zoomed with the wheel, a pinch or the buttons. A scroll that began on the page carries on past it.
 * Full screen, the same block takes the whole window.
 */
export function DiagramBlock({ code, svg, ...rest }: DiagramBlockProps) {
  const [shown, setShown] = useState<Shown>("diagram");
  const [full, setFull] = useState(false);
  const look = { code, svg, shown, onShown: setShown };
  return (
    <>
      <Diagram {...look} onResize={() => setFull(true)} {...rest} />
      <Modal open={full} fill="window" label="Diagram, full screen" onClose={() => setFull(false)}>
        <Diagram {...look} full onResize={() => setFull(false)} />
      </Modal>
    </>
  );
}

type DiagramProps = DiagramBlockProps & {
  shown: Shown;
  onShown: (shown: Shown) => void;
  /** It has the whole window: the canvas takes the height it is given, and every scroll zooms. */
  full?: boolean;
  /** Opens it full screen, or closes it when it is. */
  onResize: () => void;
};

function Diagram({ code, svg, shown, onShown, full = false, onResize, className, ...rest }: DiagramProps) {
  const area = useMemo(() => areaOf(svg), [svg]);
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  // Null is the fitted view, so a resize keeps it fitted.
  const [moved, setMoved] = useState<View | null>(null);
  const [held, setHeld] = useState(false);

  useLayoutEffect(() => setMoved(null), [svg]);

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const read = () => setSize({ width: el.clientWidth, height: el.clientHeight });
    read();
    const resize = new ResizeObserver(read);
    resize.observe(el);
    return () => resize.disconnect();
  }, [shown]);

  const { width } = size;
  const ready = area !== null && width > 0;
  // In a reply the canvas is as tall as the drawing needs; full screen it is whatever is left.
  const canvas = { width, height: full ? size.height : ready ? canvasHeight(area, width) : 0 };
  const least = !ready ? 1 : full ? fillScale(area, canvas) : fitScale(area, width);
  const view = ready ? (moved && moved.scale >= least ? moved : moved ? { ...moved, scale: least } : fitted(area, least)) : null;
  const look = view && viewBox(view, canvas);

  useLayoutEffect(() => {
    if (look) box.current?.querySelector("svg")?.setAttribute("viewBox", look);
  }, [look, svg, shown]);

  const change = (next: (view: View, area: Area) => View) => {
    if (area && width > 0) setMoved((m) => next(m ?? fitted(area, least), area));
  };
  const zoom = (factor: number, at?: { x: number; y: number }) => change((v, a) => zoomed(v, a, canvas, least, factor, at));
  const pan = (dx: number, dy: number) => change((v, a) => panned(v, a, dx, dy));

  const now = useRef({ zoom, out: false, in: false });
  useEffect(() => {
    now.current = { zoom, out: (view?.scale ?? 1) > least * 1.001, in: (view?.scale ?? 1) < MOST_SCALE * 0.999 };
  });
  // The wheel zooms, unless it was already scrolling the page when the diagram came under it, or it
  // starts with nowhere to zoom to. Who has it is decided once per scroll, so neither takes over
  // from the other midway. React listens to the wheel passively, where the page can't be held still.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let last = -Infinity;
    let ours = false;
    const wheel = (e: WheelEvent) => {
      const inside = e.target instanceof Node && el.contains(e.target);
      const started = e.timeStamp - last > WHEEL_GAP_MS;
      last = e.timeStamp;
      if (started) ours = inside && (e.deltaY < 0 ? now.current.in : now.current.out);
      // A trackpad pinch arrives as a wheel with Ctrl, and is never a scroll.
      if (!inside || e.deltaY === 0 || !(full || ours || e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const pixels = e.deltaMode === WheelEvent.DOM_DELTA_LINE ? e.deltaY * 16 : e.deltaY;
      now.current.zoom(Math.exp(-pixels / 400), { x: e.clientX - r.left, y: e.clientY - r.top });
    };
    window.addEventListener("wheel", wheel, { passive: false, capture: true });
    return () => window.removeEventListener("wheel", wheel, { capture: true });
  }, [shown, full]);

  // The keys work at once full screen.
  useEffect(() => {
    if (full) box.current?.focus({ preventScroll: true });
  }, [full]);

  // One pointer drags; two pinch.
  const pointers = useRef(new Map<number, { x: number; y: number }>());
  const dragging = useRef(false);
  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const all = pointers.current;
    const from = all.get(e.pointerId);
    if (!from) return;
    const to = { x: e.clientX, y: e.clientY };
    const other = [...all].find(([id]) => id !== e.pointerId)?.[1];
    if (!other && !dragging.current && Math.hypot(to.x - from.x, to.y - from.y) < SLOP) return;
    if (!dragging.current) {
      dragging.current = true;
      setHeld(true);
    }
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.setPointerCapture(e.pointerId);
    all.set(e.pointerId, to);
    if (!other) return pan(to.x - from.x, to.y - from.y);
    const r = e.currentTarget.getBoundingClientRect();
    const apart = (p: { x: number; y: number }) => Math.max(1, Math.hypot(p.x - other.x, p.y - other.y));
    pan((to.x - from.x) / 2, (to.y - from.y) / 2);
    zoom(apart(to) / apart(from), { x: (to.x + other.x) / 2 - r.left, y: (to.y + other.y) / 2 - r.top });
  };
  const up = (e: PointerEvent<HTMLDivElement>) => {
    pointers.current.delete(e.pointerId);
    if (pointers.current.size > 0) return;
    dragging.current = false;
    setHeld(false);
  };

  const key = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const act = {
      "+": () => zoom(ZOOM_STEP),
      "=": () => zoom(ZOOM_STEP),
      "-": () => zoom(1 / ZOOM_STEP),
      "0": () => setMoved(null),
      ArrowLeft: () => pan(NUDGE, 0),
      ArrowRight: () => pan(-NUDGE, 0),
      ArrowUp: () => pan(0, NUDGE),
      ArrowDown: () => pan(0, -NUDGE),
    }[e.key];
    if (!act) return;
    e.preventDefault();
    act();
  };

  // Markup that is only replaced when the drawing is, so the viewBox set on it stays.
  const markup = useMemo(() => ({ __html: svg }), [svg]);
  const scale = view?.scale ?? 1;

  return (
    <div className={cx("flex min-w-0 flex-col overflow-hidden", full ? "size-full" : "rounded-md border border-border bg-surface", className)} {...rest}>
      <div className={cx("flex shrink-0 items-center justify-between gap-12", full ? "px-16 py-12" : "p-8")}>
        <FilterTabs
          aria-label="Show"
          value={shown}
          onChange={onShown}
          options={[
            { value: "diagram", label: "Diagram" },
            { value: "source", label: "Source" },
          ]}
        />
        <div className="flex items-center gap-10">
          {shown === "diagram" && (
            <div role="group" aria-label="Zoom" className="flex items-center gap-2">
              <IconButton size="sm" variant="ghost" icon="zoom-out" aria-label="Zoom out" title="Zoom out" disabled={scale <= least * 1.001} onClick={() => zoom(1 / ZOOM_STEP)} />
              <IconButton size="sm" variant="ghost" icon="restore" aria-label="Reset the view" title="Reset the view" disabled={!moved} onClick={() => setMoved(null)} />
              <IconButton size="sm" variant="ghost" icon="zoom-in" aria-label="Zoom in" title="Zoom in" disabled={scale >= MOST_SCALE * 0.999} onClick={() => zoom(ZOOM_STEP)} />
            </div>
          )}
          <CopyText quiet text={code} />
          <IconButton
            size="sm"
            variant="ghost"
            icon={full ? "close" : "maximize"}
            aria-label={full ? "Close full screen" : "Full screen"}
            title={full ? "Close full screen" : "Full screen"}
            onClick={onResize}
          />
        </div>
      </div>
      {shown === "diagram" ? (
        <div
          ref={box}
          role="group"
          tabIndex={0}
          aria-label="Diagram. Arrow keys move it, plus and minus zoom, 0 fits it."
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
          onKeyDown={key}
          className={cx(
            "overflow-hidden select-none",
            // Full screen the ring would go around the whole window.
            full ? "min-h-0 flex-1 outline-none" : "rounded-md focus-visible:-outline-offset-2",
            "[&>svg]:block [&>svg]:h-full! [&>svg]:w-full! [&>svg]:max-w-none!",
            held ? "cursor-grabbing" : "cursor-grab",
            // Fitted, a finger moving up or down scrolls the page past it; zoomed in, it looks around.
            full || scale > least * 1.001 ? "touch-none" : "touch-pan-y",
          )}
          style={{ ...COLOURS, ...(full ? { "--pele-bg": "var(--vz-panel)" } : { height: canvas.height || undefined }) }}
          dangerouslySetInnerHTML={markup}
        />
      ) : (
        <pre
          // Full screen it scrolls, so the keys have to be able to reach it.
          tabIndex={full ? 0 : undefined}
          className={cx("whitespace-pre-wrap break-words type-code-block text-soft", full ? "min-h-0 flex-1 overflow-y-auto px-24 pt-12 pb-24" : "overflow-hidden px-16 pt-4 pb-14")}
        >
          <code>{code}</code>
        </pre>
      )}
    </div>
  );
}
