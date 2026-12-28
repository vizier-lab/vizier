import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { useAgentNameColor } from "../AgentName/AgentName";

export type ThinkingProps = {
  /** "Archivist is thinking…", "Archivist is answering Scout's report…". */
  children: ReactNode;
  /** Whose turn: the last dot takes its color. */
  agentId?: string;
} & HTMLAttributes<HTMLDivElement>;

/** A turn in progress with nothing to show yet: the line, then three equal dots, the last one live or in the agent's color. */
export function Thinking({ className, children, agentId, ...rest }: ThinkingProps) {
  const color = useAgentNameColor(agentId ?? "");
  return (
    <div role="status" className={cx("flex items-center gap-8", className)} {...rest}>
      <span className="type-ui text-muted">{children}</span>
      <span aria-hidden className="flex gap-4">
        {["bg-muted", "bg-muted", "bg-live"].map((c, i) => (
          <span key={i} className={cx("size-5 rounded-pill animate-dot-wave motion-reduce:animate-none", c)} style={{ animationDelay: `${i * 0.2}s`, ...(i === 2 && color ? { backgroundColor: color } : null) }} />
        ))}
      </span>
    </div>
  );
}
