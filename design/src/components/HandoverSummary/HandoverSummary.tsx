import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

/** What a divider opens: the handover written at a checkpoint (X31), or the instruction work was started with. */
export function HandoverSummary({ heading = "Handover summary", className, children, ...rest }: HTMLAttributes<HTMLDivElement> & { heading?: string }) {
  return (
    <div className={cx("flex flex-col gap-4 rounded-md bg-surface px-12 py-12", className)} {...rest}>
      <p className="type-ui-strong text-fg">{heading}</p>
      <div className="type-ui-para text-soft">{children}</div>
    </div>
  );
}
