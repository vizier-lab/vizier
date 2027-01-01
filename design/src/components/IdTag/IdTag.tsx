import type { ButtonHTMLAttributes } from "react";
import { cx } from "../../lib/cx";

/** The id of a requirement or a question. With `onClick` it goes to it. */
export function IdTag({ onClick, className, children, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  const look = cx("inline-flex h-18 shrink-0 items-center rounded-xs border border-border-strong px-6 type-mono-xs whitespace-nowrap text-muted", className);
  if (!onClick) return <span className={look}>{children}</span>;
  return (
    <button type="button" onClick={onClick} className={cx(look, "transition-colors hover:bg-raised hover:text-fg")} {...rest}>
      {children}
    </button>
  );
}
