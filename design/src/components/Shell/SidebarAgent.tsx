import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Badge } from "../Badge/Badge";
import { Status, type AgentState, agentStatusLabel } from "../Status/Status";

export type SidebarAgentProps = {
  agentId: string;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
  name: string;
  state: AgentState;
  /** "replying", "retry in 40s". */
  detail?: ReactNode;
  /** How the person reached someone else's agent ("Collaborator"); owners get none. */
  level?: string;
  /** What that level allows, read on hover. */
  levelDescription?: string;
  /** The page open lives in this header's menu (Core, Channels, Usage …), or the menu is open. */
  active?: boolean;
} & ButtonHTMLAttributes<HTMLButtonElement>;

/**
 * The agent at the top of the context sidebar: its face, name and state on two lines, and its
 * menu. Pass it as the trigger of the menu's popover, which sets aria-expanded. The header is
 * lit while the menu is open or while the page open is one of the menu's.
 */
export function SidebarAgent({ agentId, imageSrc, name, state, detail, level, levelDescription, active, type = "button", className, ...rest }: SidebarAgentProps) {
  const lit = active || rest["aria-expanded"] === true;
  const status = detail ?? agentStatusLabel(state);
  return (
    <button
      type={type}
      className={cx(
        "flex min-h-46 w-full items-center gap-10 rounded-md px-8 py-4 text-left transition-colors duration-[var(--vz-duration-base)]",
        lit ? "bg-raised" : "hover:bg-surface",
        className,
      )}
      {...rest}
    >
      <Sigil size="md" agentId={agentId} image={imageSrc} live={state === "live" || state === "running"} />
      <span className="flex min-w-0 flex-1 flex-col gap-2">
        <span className="flex min-w-0 items-center gap-6">
          <span data-agent={agentId} className="truncate type-body-strong text-fg">{name}</span>
          {level && (
            <Badge title={levelDescription} className="shrink-0">
              {level}
            </Badge>
          )}
        </span>
        <Status state={state} label={status} font="mono-xs" />
      </span>
      <Icon name="chevron-down" size={14} tone="faint" className={cx("transition-transform duration-[var(--vz-duration-base)]", rest["aria-expanded"] === true && "rotate-180")} />
    </button>
  );
}
