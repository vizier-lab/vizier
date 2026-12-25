import { useEffect, useRef } from "react";
import { cx } from "./cx";

/** The rows of a list the composer opens while something is typed (skills, links, mentions). */
export const suggestRow = (active: boolean, touch?: boolean) =>
  cx("cursor-pointer items-center rounded-md px-8 text-left transition-colors", touch ? "min-h-44" : "min-h-32", active && "bg-pressed");

/**
 * Keeps the highlighted row in view as the arrow keys move it. It scrolls the list alone:
 * `scrollIntoView` would also move the panel around it while that is still opening.
 */
export function useActiveInView(active: number, rows: number) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = list.current;
    const row = el?.children[active] as HTMLElement | undefined;
    if (!el || !row) return;
    const pad = (el.children[0] as HTMLElement).offsetTop;
    const top = row.offsetTop - pad;
    const bottom = row.offsetTop + row.offsetHeight + pad;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (bottom > el.scrollTop + el.clientHeight) el.scrollTop = bottom - el.clientHeight;
  }, [active, rows]);
  return list;
}
