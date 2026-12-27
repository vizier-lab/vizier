import type { AnchorHTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";

export type HomeRowProps = {
  agentId: string;
  title: ReactNode;
  /** Beside the title, under it on a phone: whose it is, and what about. */
  detail: ReactNode;
  /** What pressing the row is for: "Answer", "Fix". */
  action: string;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
} & Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "title">;

/** One thing on Home that waits for the person: face, what it is, and what to do about it. */
export function HomeRow({ agentId, title, detail, action, imageSrc, className, ...rest }: HomeRowProps) {
  return (
    <li className="list-none">
      <a
        className={cx(
          "group flex min-h-42 w-full items-center gap-12 rounded-md px-8 py-6 transition-colors hover:bg-surface focus-visible:outline-2 focus-visible:outline-live",
          className,
        )}
        {...rest}
      >
        <Sigil agentId={agentId} size="sm" image={imageSrc} />
        <span className="flex min-w-0 flex-1 items-baseline gap-8 max-sm:flex-col max-sm:items-stretch max-sm:gap-2">
          <span className="truncate type-body text-fg">{title}</span>
          <span className="truncate type-small text-muted">{detail}</span>
        </span>
        <span className="inline-flex h-28 shrink-0 items-center rounded-sm border border-border-strong px-10 type-ui-medium text-fg group-hover:bg-raised">
          {action}
        </span>
      </a>
    </li>
  );
}
