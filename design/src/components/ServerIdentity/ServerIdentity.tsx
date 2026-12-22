import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type ServerIdentityProps = {
  /** The server's address as people know it: `team.example.com`, `home.lan:9999`. */
  host: string;
  /** One mono line under it: the version it runs ("Vizier 0.35 · API 1.0"). */
  detail?: ReactNode;
  /** A small action at the end, such as Change. */
  action?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/** Which server a step is about: its initial, its address and what it runs. */
export function ServerIdentity({ host, detail, action, className, ...rest }: ServerIdentityProps) {
  const initial = host.replace(/^\[/, "").charAt(0).toUpperCase() || "?";
  return (
    <div className={cx("flex items-center gap-10 rounded-lg border border-border bg-ground px-12 py-10", className)} {...rest}>
      <span aria-hidden className="grid size-32 shrink-0 place-items-center rounded-md border border-border bg-surface type-ui-strong text-soft">
        {initial}
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-2">
        <span className="truncate type-ui-medium text-fg">{host}</span>
        {detail && <span className="truncate type-mono-xs text-faint">{detail}</span>}
      </span>
      {action && <span className="shrink-0">{action}</span>}
    </div>
  );
}
