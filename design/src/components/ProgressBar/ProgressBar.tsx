import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type ProgressBarProps = {
  label: ReactNode;
  /** 0–100. Omit for indeterminate (size unknown). */
  value?: number;
  state?: "running" | "done" | "failed";
  /** Under the bar: "12.4 GB of 20.0 GB · about 3 min", or what went wrong. */
  detail?: ReactNode;
  /** The bar alone, for a row that already says its numbers; `label` names it for assistive tech. */
  compact?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/** Progress with a label, value and detail. */
export function ProgressBar({ label, value, state = "running", detail, compact, className, ...rest }: ProgressBarProps) {
  const indeterminate = value === undefined && state === "running";
  // Something that failed where no amount says how far it got is a full bar, without a number.
  const stopped = value === undefined && state === "failed";
  const pct = state === "done" || stopped ? 100 : Math.max(0, Math.min(100, value ?? 0));
  const failed = state === "failed";
  return (
    <div className={cx("flex flex-col gap-8", className)} {...rest}>
      {!compact && (
        <div className="flex items-center gap-8">
          <span className={cx("min-w-0 flex-1 truncate type-ui-medium", failed ? "text-failed-text" : "text-fg")}>{label}</span>
          <span className="type-mono-sm text-faint">{state === "done" ? "Done" : indeterminate || stopped ? "" : `${Math.round(pct)}%`}</span>
        </div>
      )}
      <div
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={indeterminate || stopped ? undefined : Math.round(pct)}
        aria-label={typeof label === "string" ? label : undefined}
        className={cx("relative overflow-hidden rounded-pill bg-border-strong", compact ? "h-4" : "h-6")}
      >
        <div
          className={cx(
            "absolute inset-y-0 left-0 rounded-pill",
            failed ? "bg-failed" : state === "done" ? "bg-muted" : "bg-live",
            indeterminate && "w-1/3 animate-indeterminate motion-reduce:animate-none",
          )}
          style={indeterminate ? undefined : { width: `${pct}%` }}
        />
      </div>
      {detail && <p className={cx("type-mono-xs", failed ? "text-failed-text" : "text-faint")}>{detail}</p>}
    </div>
  );
}
