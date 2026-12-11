import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { AgentName } from "../AgentName/AgentName";
import { Status, type AgentState, agentStatusLabel } from "../Status/Status";

export type AgentSwitcherProps = {
  agentId: string;
  name: string;
  state: AgentState;
  /** "replying", "2h ago", "retry in 40s". */
  detail?: ReactNode;
  /** The 64px rail: sigil only. */
  collapsed?: boolean;
  /** Under Home's message box: a quiet line naming who the message goes to. */
  compact?: boolean;
} & ButtonHTMLAttributes<HTMLButtonElement>;

/**
 * The current agent at the top of the sidebar. It opens the agent
 * Picker: pass it as the Picker's `trigger`, which sets aria-expanded.
 */
export function AgentSwitcher({ agentId, name, state, detail, collapsed, compact, type = "button", className, ...rest }: AgentSwitcherProps) {
  const open = rest["aria-expanded"] === true;
  if (compact) {
    return (
      <button
        type={type}
        aria-label={`Agent: ${name}`}
        className={cx(
          "inline-flex h-28 max-w-220 items-center gap-6 rounded-md pr-8 pl-4 type-small text-muted transition-colors hover:bg-raised hover:text-fg",
          open && "bg-raised text-fg",
          className,
        )}
        {...rest}
      >
        <Sigil agentId={agentId} size="sm" />
        <span className="truncate">{name}</span>
        <Icon name="chevron-down" size={13} tone="faint" />
      </button>
    );
  }
  return (
    <button
      type={type}
      aria-label={collapsed ? `${name}, switch agent` : undefined}
      className={cx(
        "flex items-center gap-10 rounded-lg border text-left transition-colors",
        collapsed ? "size-44 justify-center p-4" : "w-full p-10",
        open ? "border-border-strong bg-raised" : "border-border bg-surface hover:bg-raised",
        className,
      )}
      {...rest}
    >
      <Sigil agentId={agentId} live={state === "live" || state === "running"} />
      {!collapsed && (
        <>
          <span className="flex min-w-0 flex-1 flex-col gap-2">
            <AgentName agentId={agentId} className="truncate type-body-strong text-fg">{name}</AgentName>
            <Status state={state} label={agentStatusLabel(state)} detail={detail} font="mono-xs" dot={false} />
          </span>
          <Icon name="chevron-down" size={14} tone="faint" />
        </>
      )}
    </button>
  );
}
