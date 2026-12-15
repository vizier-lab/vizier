import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Tooltip } from "../Tooltip/Tooltip";

export type Night = {
  /** Memories written or revised; 0 for a night with no dream. */
  memories: number;
  /** Who the agent is changed that night: a ring around the dot. */
  core?: boolean;
  /** A dream is running now. */
  live?: boolean;
  failed?: boolean;
  /** Said on hover and focus, and to a screen reader: "Oct 20, 3 memories". */
  hint: string;
};

export type NightStripProps = {
  nights: Night[];
  /** Under the first dot: "Sep 21". */
  from: ReactNode;
  /** Under the last dot: "Next dream tonight at 03:00". */
  to: ReactNode;
  /** A press on a night that has a dream. */
  onSelectNight: (index: number) => void;
} & HTMLAttributes<HTMLElement>;

/** Grows slowly, so a night with 200 memories doesn't flatten the others. */
const size = (memories: number) => (memories <= 0 ? 5 : Math.min(16, Math.round(4 + Math.sqrt(memories) * 1.5)));

/** The last nights of dreams (X69), a dot each: the more it remembered, the larger. */
export function NightStrip({ nights, from, to, onSelectNight, className, ...rest }: NightStripProps) {
  return (
    <section aria-label={`The last ${nights.length} nights`} className={cx("flex flex-col gap-8", className)} {...rest}>
      <div className="flex [&>span]:min-w-0 [&>span]:flex-1">
        {nights.map((n, i) => {
          const none = n.memories <= 0 && !n.core && !n.live && !n.failed;
          return (
            <Tooltip key={i} label={n.hint}>
              <button
                type="button"
                aria-label={n.hint}
                aria-disabled={none || undefined}
                onClick={() => !none && onSelectNight(i)}
                className={cx("flex h-32 w-full min-w-0 items-center justify-center rounded-sm transition-colors", none ? "cursor-default" : "hover:bg-raised")}
              >
                <span
                  className={cx(
                    "shrink-0 rounded-pill",
                    n.failed ? "bg-failed" : n.live ? "bg-live" : none ? "bg-unlit" : "bg-ink",
                    n.core && "ring-1 ring-ink ring-offset-2 ring-offset-ground",
                  )}
                  style={{ width: none ? 3 : size(n.memories), height: none ? 3 : size(n.memories) }}
                />
              </button>
            </Tooltip>
          );
        })}
      </div>
      <p className="flex justify-between gap-12 type-small text-faint">
        <span>{from}</span>
        <span className="text-right">{to}</span>
      </p>
    </section>
  );
}
