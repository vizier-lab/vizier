import type { AnchorHTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type HomeRowProps = {
  agentId: string;
  /** Whose it is. */
  name: string;
  title: ReactNode;
  /** What pressing the line is for: "Answer", "Fix". */
  action: string;
} & Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "title">;

/** One thing on Home that waits for the person, as a quiet line: whose, what, and what to do. */
export function HomeRow({ agentId, name, title, action, className, ...rest }: HomeRowProps) {
  return (
    <li className="max-w-full list-none">
      <a
        className={cx(
          "group flex min-h-28 max-w-full items-center gap-8 rounded-md px-10 py-6 type-small text-faint transition-colors hover:bg-surface focus-visible:outline-2 focus-visible:outline-live max-sm:min-h-42",
          className,
        )}
        {...rest}
      >
        <span data-agent={agentId} className="shrink-0">
          {name}
        </span>
        <span className="truncate text-muted group-hover:text-fg">{title}</span>
        <span className="inline-flex shrink-0 items-center gap-2 group-hover:text-fg">
          {action}
          <Icon name="chevron-right" size={13} />
        </span>
      </a>
    </li>
  );
}
