import type { HTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import { AgentName } from "../AgentName/AgentName";

export type ChatGreetingProps = {
  agentId: string;
  name: string;
  /** "What shall we deliberate?". */
  greeting?: ReactNode;
  /** "Topic 4 of 5 · nothing sent yet". */
  meta?: ReactNode;
  /** Lights the sigil's signal dot while the agent is live. */
  live?: boolean;
  /** The agent's uploaded picture, drawn in place of its sigil. */
  image?: string;
} & HTMLAttributes<HTMLDivElement>;

/** What an empty topic shows in place of history (X34). */
export function ChatGreeting({ agentId, name, greeting = "What shall we deliberate?", meta, live, image, className, ...rest }: ChatGreetingProps) {
  return (
    <div className={cx("flex flex-col items-center gap-6 text-center", className)} {...rest}>
      <span className="flex items-center gap-8">
        <Sigil agentId={agentId} size="sm" live={live} image={image} />
        <AgentName agentId={agentId} className="type-body-medium text-fg">{name}</AgentName>
      </span>
      <h2 className="type-title text-fg">{greeting}</h2>
      {meta && <p className="type-mono-xs text-faint">{meta}</p>}
    </div>
  );
}
