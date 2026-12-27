import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type Stat = {
  label: ReactNode;
  value: ReactNode;
  /** Mono sub-line: "+12% vs previous 30 days". */
  sub?: ReactNode;
  /** Failed: the value in ember (failed turns). */
  tone?: "default" | "failed";
};

export type StatGroupProps = {
  stats: Stat[];
  /** `strip` shows each figure on a small display. `plain` has none: figures on the page, parted by space. */
  variant?: "strip" | "plain";
} & HTMLAttributes<HTMLDListElement>;

/**
 * Figures side by side (X11): label, value, sub-line. Where they can't all have 160px they wrap
 * into rows.
 */
export function StatGroup({ stats, variant = "strip", className, ...rest }: StatGroupProps) {
  const plain = variant === "plain";
  return (
    <dl
      className={cx(
        plain ? "m-0 flex flex-wrap gap-x-48 gap-y-16" : "m-0 grid grid-cols-[repeat(auto-fit,minmax(160px,1fr))] gap-x-8 gap-y-16",
        className,
      )}
      {...rest}
    >
      {stats.map((s, i) => (
        <div key={i} className={cx("flex min-w-0 flex-col", plain ? "gap-4" : "gap-6")}>
          <dt className={cx("type-small", plain ? "text-muted" : "text-faint")}>{s.label}</dt>
          <dd className={cx("m-0 type-title", !plain && "truncate rounded-md well px-12 py-8 font-mono tabular-nums shadow-well", s.tone === "failed" ? "text-failed" : "text-fg")}>{s.value}</dd>
          {s.sub && <dd className="m-0 type-mono-xs text-faint">{s.sub}</dd>}
        </div>
      ))}
    </dl>
  );
}
