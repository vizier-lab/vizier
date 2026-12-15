import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Tooltip } from "../Tooltip/Tooltip";

export type DayBar = {
  /** "Mon, Dec 14". */
  day: string;
  value: number;
  /** The part of `value` that is picked out, drawn at the foot of the bar. */
  part?: number;
};

export type DayBarsProps = {
  days: DayBar[];
  format: (value: number) => string;
  /** What `part` is, when it is given: "Scheduled". */
  partName?: string;
  /** Under the first bar. */
  from: ReactNode;
  /** Under the last bar. */
  to: ReactNode;
  /** Between the two: "Highest day $0.31". */
  note?: ReactNode;
  /** "Estimated cost per day". */
  "aria-label": string;
} & HTMLAttributes<HTMLElement>;

/** A bar for each day (X112), with no axis: hover and focus say the day and its amount. */
export function DayBars({ days, format, partName, from, to, note, className, "aria-label": label, ...rest }: DayBarsProps) {
  const max = Math.max(...days.map((d) => d.value), 0) || 1;
  const height = (v: number) => `${Math.max(0, Math.min(100, (v / max) * 100))}%`;
  return (
    <section className={cx("flex flex-col gap-8", className)} {...rest}>
      <ul aria-label={label} className="flex h-120 gap-2 [&>li]:flex [&>li]:min-w-0 [&>li]:flex-1 [&>li>span]:w-full">
        {days.map((d) => {
          const picked = d.part === undefined ? d.value : Math.min(d.part, d.value);
          const detail = d.part === undefined || !partName ? undefined : `${partName} ${format(picked)}`;
          return (
            <li key={d.day}>
              <Tooltip label={`${d.day}, ${format(d.value)}`} detail={detail}>
                <span
                  tabIndex={0}
                  role="img"
                  aria-label={[`${d.day}, ${format(d.value)}`, detail].filter(Boolean).join(", ")}
                  className="group flex h-full w-full flex-col justify-end rounded-xs focus-visible:outline-2 focus-visible:outline-live"
                >
                  {d.value <= 0 ? (
                    <span className="h-1 shrink-0 bg-border-strong" />
                  ) : (
                    <span className="mx-auto flex min-h-2 w-full max-w-20 flex-col overflow-hidden rounded-t-xs transition-opacity group-hover:opacity-70" style={{ height: height(d.value) }}>
                      <span className="flex-1 bg-border-strong" />
                      <span className="shrink-0 bg-ink" style={{ height: `${(picked / d.value) * 100}%` }} />
                    </span>
                  )}
                </span>
              </Tooltip>
            </li>
          );
        })}
      </ul>
      <p className="flex justify-between gap-12 type-small text-faint">
        <span>{from}</span>
        {note && <span className="min-w-0 truncate">{note}</span>}
        <span>{to}</span>
      </p>
    </section>
  );
}
