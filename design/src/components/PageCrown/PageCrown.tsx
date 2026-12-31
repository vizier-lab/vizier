import { useAgentNameColor } from "../AgentName/AgentName";

export type PageCrownProps = {
  /** The agent whose own conversation this is: its color is washed over the top. A plain agent has none. */
  agentId?: string;
};

/**
 * What is at the top of a page, behind its title and what scrolls (X145): the mark's dots from the far
 * corner, and in a conversation the agent's color. A background the person chose takes its place. Goes
 * in something `relative isolate`.
 */
export function PageCrown({ agentId }: PageCrownProps) {
  const color = useAgentNameColor(agentId ?? "");
  return (
    <span aria-hidden className="pointer-events-none absolute inset-x-0 top-0 -z-10 block h-150 overflow-hidden in-data-backdrop:hidden">
      {agentId && color && <span className="absolute inset-0 crown-wash" style={{ color }} />}
      <span className="absolute inset-0 corner-dots crown-dots" />
    </span>
  );
}
