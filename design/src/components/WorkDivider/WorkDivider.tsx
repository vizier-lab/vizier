import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type WorkDividerProps = {
  /** The agent that was given the work, for its sigil. */
  agentId: string;
  /** "Worked on this", "Scheduled: every Monday". */
  label: string;
  /** When it started: "10:42". */
  meta?: ReactNode;
  /** Whether the instruction below is open. */
  open?: boolean;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">;

/**
 * Marks where the agent started work nobody typed here, and opens the instruction it was given.
 * The sigil and chevron tell it from a checkpoint, which resets the context.
 */
export function WorkDivider({ agentId, label, meta, open = false, className, type = "button", ...rest }: WorkDividerProps) {
  const line = <span aria-hidden className="h-px min-w-16 flex-1 bg-border-strong" />;
  return (
    <div role="separator" aria-label={label} className={cx("flex items-center gap-12", className)}>
      {line}
      <button type={type} aria-expanded={open} className="flex min-w-0 items-center gap-8 rounded-xs text-faint hover:text-fg" {...rest}>
        <Sigil agentId={agentId} size="sm" />
        <span className="truncate type-label uppercase">{label}</span>
        {meta && <span className="shrink-0 type-mono-xs">{meta}</span>}
        <Icon name="chevron-down" size={12} className={open ? "rotate-180" : undefined} />
      </button>
      {line}
    </div>
  );
}
