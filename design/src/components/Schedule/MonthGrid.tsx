import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type MonthGridEntry = {
  key: string;
  title: string;
  /** `failed` went wrong; `past` is over and reads quieter. */
  tone?: "failed" | "past";
};

export type MonthGridDay = {
  /** Stable id, usually the ISO date. */
  key: string;
  /** The date number. */
  day: number;
  today?: boolean;
  /** The day whose runs are listed under the month. */
  selected?: boolean;
  /** A day of the neighbouring month: drawn quieter, and it can't be pressed. */
  outside?: boolean;
  /** Names the day for assistive tech: "Friday 30 October, 3 tasks". */
  name: string;
  /** The few that are named. */
  entries: MonthGridEntry[];
  /** How many more there are than `entries` names. */
  more?: number;
};

export type MonthGridProps = {
  /** Names the grid for assistive tech. */
  label: string;
  weekdays: string[];
  /** Rows of seven days. */
  weeks: MonthGridDay[][];
  onSelectDay: (key: string) => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

const DOT = "h-6 w-6 shrink-0 overflow-hidden rounded-pill indent-48 @min-[620px]:h-auto @min-[620px]:indent-0 @min-[620px]:w-full @min-[620px]:rounded-none @min-[620px]:bg-transparent @min-[620px]:type-small";

/** A month of days, each one a button. A day names what runs on it; on a phone each name is a dot. */
export function MonthGrid({ label, weekdays, weeks, onSelectDay, className, ...rest }: MonthGridProps) {
  return (
    <div role="group" aria-label={label} className={cx("@container flex flex-col", className)} {...rest}>
      <div aria-hidden className="grid grid-cols-7">
        {weekdays.map((d) => (
          <span key={d} className="px-4 pb-8 type-small text-faint @min-[620px]:px-8">
            {d}
          </span>
        ))}
      </div>
      {weeks.map((week, i) => (
        <div key={week[0]?.key ?? i} className="grid grid-cols-7 border-t border-border">
          {week.map((d) => (
            <button
              key={d.key}
              type="button"
              disabled={d.outside}
              aria-label={d.name}
              aria-current={d.today ? "date" : undefined}
              aria-pressed={d.outside ? undefined : (d.selected ?? false)}
              onClick={() => onSelectDay(d.key)}
              className={cx(
                "flex min-h-60 min-w-0 flex-row flex-wrap content-start gap-4 p-4 text-left transition-colors @min-[620px]:min-h-92 @min-[620px]:flex-col @min-[620px]:flex-nowrap @min-[620px]:p-8",
                "focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live",
                d.selected ? "bg-raised" : "enabled:hover:bg-surface",
              )}
            >
              {/* The number keeps a line of its own, so the dots on a phone start under it. */}
              <span className="flex w-full">
                <span
                  className={cx(
                    "flex h-22 min-w-22 items-center justify-center rounded-pill px-4 type-small",
                    d.today ? "bg-ink font-semibold text-ground" : d.outside ? "text-faint opacity-60" : "text-muted",
                  )}
                >
                  {d.day}
                </span>
              </span>
              {d.entries.map((e) => (
                <span
                  key={e.key}
                  className={cx(
                    DOT,
                    "truncate",
                    e.tone === "failed" ? "bg-failed text-failed-text" : e.tone === "past" ? "bg-border-hover text-faint" : "bg-ink text-soft",
                  )}
                >
                  {e.title}
                </span>
              ))}
              {d.more ? (
                <span className={cx(DOT, "bg-border-hover text-faint", d.entries.length > 0 && "hidden @min-[620px]:block")}>
                  {d.entries.length > 0 ? `${d.more} more` : d.more === 1 ? "1 task" : `${d.more} tasks`}
                </span>
              ) : null}
            </button>
          ))}
        </div>
      ))}
    </div>
  );
}
