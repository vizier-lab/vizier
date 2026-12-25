import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type HostLineProps = {
  /** The computer can't be reached: the icon turns amber. */
  offline?: boolean;
  /** "Using MacBook Pro’s web browser". */
  children: ReactNode;
} & HTMLAttributes<HTMLParagraphElement>;

/** One quiet line over the message box: whose tools this conversation uses from another device. */
export function HostLine({ offline, children, className, ...rest }: HostLineProps) {
  return (
    <p role="status" className={cx("m-0 flex items-start gap-8 type-small text-muted", className)} {...rest}>
      <Icon name="remote" size={14} className={cx("mt-2 shrink-0", offline ? "text-retrying" : "text-live")} />
      <span className="min-w-0 wrap-anywhere">{children}</span>
    </p>
  );
}
