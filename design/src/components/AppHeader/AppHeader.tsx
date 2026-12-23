import type { ReactNode } from "react";
import { cx } from "../../lib/cx";

export type AppHeaderProps = {
  name: string;
  /** The app's buttons, at the right. */
  children?: ReactNode;
  className?: string;
};

/**
 * The quiet row above an app's page: the panel's own color, no rule. An app draws its screen to
 * the edges, so nothing may float over it.
 */
export function AppHeader({ name, children, className }: AppHeaderProps) {
  return (
    <header className={cx("flex h-40 shrink-0 items-center gap-2 pr-8 pl-14", className)}>
      <h1 className="m-0 min-w-0 flex-1 truncate type-ui text-muted">{name}</h1>
      {children}
    </header>
  );
}
