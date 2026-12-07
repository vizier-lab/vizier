import { useCallback, useEffect, useRef, useState, type HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { FileCardOnSurface } from "../FileCard/FileCard";
import { Icon } from "../../icons/Icon";

export type AttachmentStripProps = {
  /** "3 files": what a screen reader hears for the row. */
  label?: string;
  /** Inside a person's bubble: the cards take the page colour to stand off it. */
  onSurface?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/**
 * Files in one row of FileCards (D69): what a person sent, what the agent made or attached. More
 * than fit scroll sideways; the edge with more to see fades, and on a pointer that can hover an
 * arrow there moves a view's width.
 */
export function AttachmentStrip({ label, onSurface = false, className, children, ...rest }: AttachmentStripProps) {
  const row = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ start: false, end: false });

  const measure = useCallback(() => {
    const el = row.current;
    if (!el) return;
    const start = el.scrollLeft > 2;
    const end = el.scrollLeft + el.clientWidth < el.scrollWidth - 2;
    setEdges((e) => (e.start === start && e.end === end ? e : { start, end }));
  }, []);

  useEffect(() => {
    const el = row.current;
    if (!el) return;
    measure();
    const seen = new ResizeObserver(measure);
    seen.observe(el);
    for (const child of Array.from(el.children)) seen.observe(child);
    return () => seen.disconnect();
  }, [measure, children]);

  const by = (direction: 1 | -1) => {
    const el = row.current;
    if (el) el.scrollBy({ left: direction * el.clientWidth * 0.8, behavior: "smooth" });
  };

  const fade = edges.start && edges.end ? "fade-x" : edges.start ? "fade-start" : edges.end ? "fade-end" : undefined;
  // Only on a pointer that hovers: a finger swipes the row.
  const arrow =
    "absolute top-24 flex size-26 items-center justify-center rounded-pill border border-border-strong bg-panel text-soft opacity-0 transition-opacity hover:text-fg group-hover/strip:opacity-100 focus-visible:opacity-100 pointer-coarse:hidden";

  return (
    <FileCardOnSurface.Provider value={onSurface}>
      <div className={cx("group/strip relative max-w-full min-w-0", className)} {...rest}>
        <div
          ref={row}
          role="group"
          aria-label={label}
          tabIndex={edges.start || edges.end ? 0 : undefined}
          onScroll={measure}
          className={cx("flex snap-x snap-proximity gap-8 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden", fade)}
        >
          {children}
        </div>
        {edges.start && (
          <button type="button" aria-label="Earlier files" onClick={() => by(-1)} className={cx(arrow, "left-4")}>
            <Icon name="chevron-left" size={13} />
          </button>
        )}
        {edges.end && (
          <button type="button" aria-label="More files" onClick={() => by(1)} className={cx(arrow, "right-4")}>
            <Icon name="chevron-right" size={13} />
          </button>
        )}
      </div>
    </FileCardOnSurface.Provider>
  );
}
