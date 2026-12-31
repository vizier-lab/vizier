import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { cx } from "../../lib/cx";

export type SplitInsetsProps = {
  /** The page on the left. */
  children: ReactNode;
  /** The page's name; left out when something around it already names it. */
  mainLabel?: string;
  /** The panel on the right. Without it the page has the whole width; it keeps its place either way. */
  side?: ReactNode;
  sideLabel?: string;
  /** The side panel's width in px, as chosen; it is held within the limits whatever it says. */
  sideWidth?: number;
  /** Called with a new width while the handle is dragged or moved with the keyboard. */
  onSideWidthChange?: (width: number) => void;
  /** What a double press on the handle goes back to. */
  defaultSideWidth?: number;
  minSide?: number;
  minMain?: number;
  /** With no room for both at their least, the panel takes the page's place rather than squeeze it. */
  takesOver?: boolean;
  /** Whether the side panel is shown. When false it stays mounted but out of the layout. */
  sideOpen?: boolean;
  /** The handle's accessible name. */
  handleLabel?: string;
};

/** The gap between the two panels, where the handle sits. */
const GAP = 16;
/** One arrow key press. */
const STEP = 16;

/** `width` held between the side panel's least width and what leaves the page its least. */
export function clampSide(width: number, total: number, minSide: number, minMain: number): number {
  const most = Math.max(minSide, total - GAP - minMain);
  return Math.round(Math.min(Math.max(width, minSide), most));
}

/**
 * A page and a panel beside it, each its own inset, with a handle between them to resize the
 * panel: drag, or ← → Home End with the keyboard, and a double press for the default (spec 072,
 * frame F).
 */
export function SplitInsets({
  children,
  mainLabel,
  side,
  sideLabel,
  defaultSideWidth = 380,
  sideWidth = defaultSideWidth,
  onSideWidthChange = () => {},
  minSide = 320,
  minMain = 560,
  takesOver = false,
  sideOpen = true,
  handleLabel = "Resize the panel",
}: SplitInsetsProps) {
  const frame = useRef<HTMLDivElement>(null);
  const [total, setTotal] = useState(0);
  useEffect(() => {
    const el = frame.current;
    if (!el) return;
    const read = () => setTotal(el.clientWidth);
    read();
    const observer = new ResizeObserver(read);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const fit = (width: number) => (total ? clampSide(width, total, minSide, minMain) : Math.max(width, minSide));
  const width = fit(sideWidth);
  const most = fit(Number.MAX_SAFE_INTEGER);
  const beside = side != null;
  const open = beside && sideOpen;
  const alone = open && takesOver && total > 0 && total - GAP - minSide < minMain;

  const drag = useRef<{ x: number; width: number } | null>(null);
  const [dragging, setDragging] = useState(false);
  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x: e.clientX, width };
    setDragging(true);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    onSideWidthChange(fit(drag.current.width + drag.current.x - e.clientX));
  };
  const up = () => {
    drag.current = null;
    setDragging(false);
  };
  const key = (e: KeyboardEvent<HTMLDivElement>) => {
    // The handle is on the panel's left edge, so moving it left widens the panel.
    const next =
      e.key === "ArrowLeft" ? width + STEP : e.key === "ArrowRight" ? width - STEP : e.key === "Home" ? minSide : e.key === "End" ? most : undefined;
    if (next === undefined) return;
    e.preventDefault();
    onSideWidthChange(fit(next));
  };

  const panel = "relative flex min-h-0 flex-col overflow-hidden rounded-2xl surface-sheet forced-colors:border";
  return (
    // While dragging, nothing inside may take the pointer or select text: a frame would swallow it.
    <div ref={frame} className={cx("flex min-h-0 min-w-0 flex-1", dragging && "cursor-col-resize select-none [&_iframe]:pointer-events-none")}>
      <section data-inset aria-label={mainLabel} className={cx(panel, "min-w-0 flex-1", alone && "hidden!")}>
        {children}
        <Edge />
      </section>
      {open && !alone && (
        <div
          role="separator"
          tabIndex={0}
          aria-orientation="vertical"
          aria-label={handleLabel}
          aria-valuenow={width}
          aria-valuemin={minSide}
          aria-valuemax={most}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
          onDoubleClick={() => onSideWidthChange(fit(defaultSideWidth))}
          onKeyDown={key}
          className="group flex w-16 shrink-0 cursor-col-resize touch-none items-center justify-center outline-none"
        >
          <span
            aria-hidden
            className={cx(
              "h-56 w-4 rounded-pill transition-colors group-hover:bg-border-hover group-focus-visible:bg-live",
              dragging ? "bg-border-hover" : "bg-border",
            )}
          />
        </div>
      )}
      {beside && (
        <aside
          data-inset
          aria-label={sideLabel}
          className={cx(panel, !sideOpen ? "hidden!" : alone ? "min-w-0 flex-1" : "shrink-0")}
          style={!sideOpen || alone ? undefined : { width }}
        >
          {side}
          <Edge />
        </aside>
      )}
    </div>
  );
}

/** The bright upper edge, over whatever the inset holds. */
const Edge = () => <span aria-hidden className="pointer-events-none absolute inset-0 z-30 rounded-2xl sheet-edge" />;
