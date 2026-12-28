import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useAgentNameColor } from "../AgentName/AgentName";

export type TrailCallState = "done" | "running" | "failed" | "limit" | "lookup";

export type TrailCallProps = {
  /** The tool: "execute_python", "list_tool_functions". Optional when `label` says it in words. */
  name?: string;
  /** What the model said it was for. */
  intent?: ReactNode;
  /**
   * The row in plain words, in place of `name` and `intent`: a run's intent ("Check what we
   * discussed last week"), or a sentence built from what it used.
   */
  label?: ReactNode;
  /** The icon of what it used most (a CallGlyphIcon), drawn as its marker. Left out, a small dot. */
  icon?: ReactNode;
  /** How many other kinds of tool it used: drawn as `+N` before its time. */
  more?: number;
  /** "12.6s"; replaced by "running…" while it runs; lookups show none. */
  duration?: ReactNode;
  state?: TrailCallState;
  /** Calls made inside it (ScriptCalls), a notice, or a traceback, under the row. They fold away: the row opens them. */
  children?: ReactNode;
  /** Start with the details open (a failure you want seen). Default: folded. */
  defaultOpen?: boolean;
  /** The step opens something elsewhere (a worker's conversation) instead of unfolding here. */
  onOpen?: () => void;
  /** Whose step: while it runs its icon takes the agent's color. */
  agentId?: string;
} & HTMLAttributes<HTMLLIElement>;

const TONE: Record<TrailCallState, string> = {
  done: "text-faint",
  running: "text-live-text",
  failed: "text-failed",
  limit: "text-retrying",
  lookup: "text-faint",
};

/**
 * One step of a trail: the icon of what it used as its marker, its words, how many other kinds of
 * tool it used, its time and, when it has details, a chevron. Lookups read quieter: no time. A step
 * with details is a disclosure, folded by default.
 */
export function TrailCall({
  name,
  intent,
  label,
  icon,
  more,
  duration,
  state = "done",
  children,
  defaultOpen = false,
  onOpen,
  agentId,
  className,
  ...rest
}: TrailCallProps) {
  const lookup = state === "lookup";
  const agentColor = useAgentNameColor(agentId ?? "");
  const color = state === "running" ? agentColor : undefined;
  const [open, setOpen] = useState(defaultOpen);
  const inner = (
    <>
      <span
        aria-hidden
        className={cx("flex size-14 shrink-0 items-center justify-center", TONE[state])}
        style={color ? { color } : undefined}
      >
        {icon ?? <span className="size-5 rounded-pill bg-current" />}
      </span>
      {label != null ? (
        <span className="min-w-0 flex-1 truncate type-small text-muted">{label}</span>
      ) : (
        <span className="flex min-w-0 flex-1 items-center gap-10">
          {name && <span className="shrink-0 type-mono-sm text-muted">{name}</span>}
          {intent && <span className="min-w-0 truncate type-small text-muted">{intent}</span>}
        </span>
      )}
      {more ? <span className="shrink-0 type-mono-xs text-faint">+{more}</span> : null}
      {!lookup && (
        // Not every agent's color can be read at this size, so beside a colored icon the word is grey.
        <span className={cx("shrink-0 type-mono-xs", color ? "text-muted" : TONE[state])}>
          {state === "running" ? "running…" : duration}
          {state === "failed" && <span className="sr-only"> (failed)</span>}
        </span>
      )}
      {/* A step with nothing to open keeps the chevron's place, so the times stay in one column. */}
      {children || onOpen ? (
        <Icon name={open && !onOpen ? "chevron-down" : "chevron-right"} size={13} tone="faint" className="shrink-0" />
      ) : (
        <span aria-hidden className="size-13 shrink-0" />
      )}
    </>
  );
  return (
    <li className={cx("flex flex-col", className)} {...rest}>
      {onOpen ? (
        <button type="button" aria-haspopup="dialog" onClick={onOpen} className="flex min-h-28 w-full items-center gap-10 rounded-xs text-left">
          {inner}
        </button>
      ) : children ? (
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-h-28 w-full items-center gap-10 rounded-xs text-left">
          {inner}
        </button>
      ) : (
        <div className="flex min-h-28 items-center gap-10">{inner}</div>
      )}
      {!onOpen && children && open && <div className="flex flex-col gap-4 pb-6 pl-24">{children}</div>}
    </li>
  );
}
