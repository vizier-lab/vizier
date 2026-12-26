import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type DayDividerProps = {
  /** "Today", "Yesterday", "Mon 14 Dec". */
  children: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

/** Where a conversation goes on another day. Without lines: those are for a reset of the context. */
export function DayDivider({ children, className, ...rest }: DayDividerProps) {
  return (
    <div role="separator" aria-label={children} className={cx("py-4 text-center type-mono-xs text-faint", className)} {...rest}>
      {children}
    </div>
  );
}
