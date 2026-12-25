import { cloneElement, useId, useLayoutEffect, useRef, useState, type CSSProperties, type ReactElement, type ReactNode, type Ref } from "react";
import { createPortal } from "react-dom";
import { cx } from "../../lib/cx";

export type TooltipProps = {
  /** First line. */
  label: ReactNode;
  /** A key hint after the label: "Ctrl B". */
  shortcut?: string;
  /** A second, muted line (the context ring: "model · checkpoints automatically"). */
  detail?: ReactNode;
  side?: "top" | "bottom" | "right" | "left";
  /** Says nothing for now: what the control opens is showing. */
  quiet?: boolean;
  /** The element it describes; it gets aria-describedby. */
  children: ReactElement<{ "aria-describedby"?: string }>;
};

const GAP = 6;
const MARGIN = 8;

/** Where the bubble goes beside the anchor's box, kept inside the window. */
function place(side: NonNullable<TooltipProps["side"]>, r: DOMRect, w: number, h: number): CSSProperties {
  const clampX = (x: number) => Math.max(MARGIN, Math.min(x, window.innerWidth - w - MARGIN));
  const clampY = (y: number) => Math.max(MARGIN, Math.min(y, window.innerHeight - h - MARGIN));
  const midX = r.left + r.width / 2 - w / 2;
  const midY = r.top + r.height / 2 - h / 2;
  const at =
    side === "top"
      ? { left: clampX(midX), top: r.top - GAP - h }
      : side === "bottom"
        ? { left: clampX(midX), top: r.bottom + GAP }
        : side === "right"
          ? { left: r.right + GAP, top: clampY(midY) }
          : { left: r.left - GAP - w, top: clampY(midY) };
  return { position: "fixed", ...at, zIndex: 70 };
}

/**
 * A short label on hover or keyboard focus. Ink on ground: light-on-dark
 * in light mode, dark-on-light in dark mode. Esc hides it. Open, it is drawn on the body with
 * fixed coordinates, so a parent that clips its overflow (a card) never crops it.
 */
export function Tooltip({ label, shortcut, detail, side = "top", quiet, children }: TooltipProps) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const bubble = useRef<HTMLSpanElement>(null);
  const [pos, setPos] = useState<CSSProperties>({ position: "fixed", top: 0, left: 0, visibility: "hidden" });

  useLayoutEffect(() => {
    if (!open || quiet) return;
    const a = anchor.current;
    const b = bubble.current;
    if (a && b) setPos(place(side, a.getBoundingClientRect(), b.offsetWidth, b.offsetHeight));
    return () => setPos({ position: "fixed", top: 0, left: 0, visibility: "hidden" });
  }, [open, quiet, side, label, detail, shortcut]);

  return (
    <span
      ref={anchor}
      className="relative inline-flex min-w-0"
      onPointerEnter={() => setOpen(true)}
      onPointerLeave={() => setOpen(false)}
      onFocus={() => setOpen(true)}
      onBlur={() => setOpen(false)}
      onKeyDown={(e) => e.key === "Escape" && setOpen(false)}
    >
      {cloneElement(children, { "aria-describedby": id })}
      {open && !quiet ? (
        createPortal(
          <TooltipBubble
            ref={bubble}
            id={id}
            label={label}
            shortcut={shortcut}
            detail={detail}
            style={pos}
            className="animate-fade-in motion-reduce:animate-none"
          />,
          document.body,
        )
      ) : (
        // Kept in place while closed, so aria-describedby always names an element.
        <TooltipBubble id={id} label={label} shortcut={shortcut} detail={detail} className="hidden" />
      )}
    </span>
  );
}

/** The bubble alone, for static layouts and the catalogue. */
export function TooltipBubble({
  ref,
  id,
  label,
  shortcut,
  detail,
  className,
  style,
}: Pick<TooltipProps, "label" | "shortcut" | "detail"> & {
  ref?: Ref<HTMLSpanElement>;
  id?: string;
  className?: string;
  style?: CSSProperties;
}) {
  return (
    <span
      ref={ref}
      id={id}
      style={style}
      role="tooltip"
      className={cx(
        "pointer-events-none flex w-max max-w-280 flex-col gap-2 rounded-sm bg-ink px-10 py-6 shadow-popover",
        className,
      )}
    >
      <span className="flex items-center gap-8">
        <span className="type-small-medium text-ground">{label}</span>
        {shortcut && <kbd className="type-mono-xs text-ground opacity-60">{shortcut}</kbd>}
      </span>
      {detail && <span className="type-mono-xs text-ground opacity-70">{detail}</span>}
    </span>
  );
}
