import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type ActionBarProps = {
  /** Bottom: a form's Cancel / Create, floating over it. Top: an editor's breadcrumb … unsaved, Discard, Save. */
  position?: "bottom" | "top";
  start?: ReactNode;
  end?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/**
 * The actions of a page that stay in view while it scrolls (X4). At the foot they sit in a small box
 * that floats over the form, like a page's buttons in `PageBar`, and the form fades out behind it. On
 * a phone the box is as wide as the page and its buttons share a row.
 */
export function ActionBar({ position = "bottom", start, end, className, ...rest }: ActionBarProps) {
  if (position === "top")
    return (
      <div
        className={cx("sticky top-0 z-10 flex min-h-68 items-center justify-between gap-16 border-b border-border bg-sidebar px-32", className)}
        {...rest}
      >
        <div className="flex min-w-0 items-center gap-10">{start}</div>
        <div className="flex shrink-0 items-center gap-12">{end}</div>
      </div>
    );
  return (
    // Only the box takes presses: what shows through the fade beside it can still be reached.
    <div className={cx("pointer-events-none sticky bottom-0 z-10 flex justify-end pt-24 pb-16", className)} {...rest}>
      <div aria-hidden className="absolute -inset-x-8 inset-y-0 bg-gradient-to-t from-panel from-40% to-transparent" />
      <div className="surface-lifted pointer-events-auto relative flex w-full flex-wrap items-center gap-8 rounded-xl border border-transparent p-4 shadow-lift sm:w-auto sm:max-w-full sm:flex-nowrap">
        {start && <div className="flex w-full min-w-0 items-center gap-10 sm:w-auto">{start}</div>}
        <div className="flex w-full shrink-0 items-center gap-8 *:flex-1 sm:w-auto sm:*:flex-none">{end}</div>
      </div>
    </div>
  );
}
