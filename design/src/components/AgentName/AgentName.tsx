import type { HTMLAttributes } from "react";
import { resolveProfile } from "../../lib/agentFace";
import { useSigilProfile } from "../../lib/SigilProfiles";
import { useAgentColors } from "../../lib/useSchemeColors";

/** The color an agent's name takes: its slot's shade in the viewer's theme, or none for a plain face. */
export function useAgentNameColor(agentId: string): string | undefined {
  const tokens = useAgentColors();
  const color = resolveProfile(useSigilProfile(agentId), agentId).color;
  return color === "plain" || !tokens ? undefined : tokens.slots[color];
}

export type AgentNameProps = {
  agentId: string;
  /** The name as shown; the agent's id when absent. */
  children?: string;
} & HTMLAttributes<HTMLSpanElement>;

/**
 * An agent's own name wherever a conversation says it, in its color. A plain agent's name keeps the
 * color it is placed in. Only the agent's own name takes it: a name inside a message is content.
 */
export function AgentName({ agentId, children, className, style, ...rest }: AgentNameProps) {
  const color = useAgentNameColor(agentId);
  return (
    <span data-agent={agentId} className={className} style={color ? { ...style, color } : style} {...rest}>
      {children ?? agentId}
    </span>
  );
}
