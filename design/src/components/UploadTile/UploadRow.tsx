import { useCallback, useEffect, useRef, useState, type HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type UploadRowProps = {
  /** "3 files": what a screen reader hears for the row. */
  label: string;
  /** The message is waiting on a file that failed: the first such tile comes into view. */
  held?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/** The files of a message being written, as one line of UploadTiles: however many there are, the box stays as tall. */
export function UploadRow({ label, held = false, className, children, ...rest }: UploadRowProps) {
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
    if (typeof ResizeObserver === "undefined") return;
    const seen = new ResizeObserver(measure);
    seen.observe(el);
    return () => seen.disconnect();
  }, [measure, children]);

  useEffect(() => {
    const el = row.current;
    const failed = held ? el?.querySelector<HTMLElement>('[data-state="failed"]') : null;
    if (el && failed) el.scrollLeft += failed.getBoundingClientRect().left - el.getBoundingClientRect().left - 10;
  }, [held]);

  return (
    <div
      ref={row}
      role="group"
      aria-label={label}
      onScroll={measure}
      className={cx(
        "flex gap-6 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
        edges.start && edges.end ? "fade-x" : edges.start ? "fade-start" : edges.end ? "fade-end" : undefined,
        className,
      )}
      {...rest}
    >
      {children}
    </div>
  );
}
