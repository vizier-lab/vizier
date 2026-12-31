import type { HTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import { AgentName } from "../AgentName/AgentName";

export type AgentHeaderProps = {
  agentId: string;
  name: string;
  /** "14:02". */
  time?: ReactNode;
  /** A fact about the whole turn, after the time: "resumed after a restart". */
  note?: ReactNode;
  /** Lights the sigil's signal dot while the agent is live. */
  live?: boolean;
  /** It is working on this turn: its face ripples. */
  working?: boolean;
  /** The agent's uploaded picture, drawn in place of its sigil. */
  image?: string;
} & HTMLAttributes<HTMLDivElement>;

/** The head of an agent's turn: sigil, name, time and, when there is one, a note about it. */
export function AgentHeader({ agentId, name, time, note, live, working, image, className, ...rest }: AgentHeaderProps) {
  return (
    <div className={cx("flex items-center gap-8", className)} {...rest}>
      <span data-agent={agentId} className="inline-flex min-w-0 items-center gap-8">
        <Sigil agentId={agentId} size="sm" live={live} working={working} image={image} />
        <AgentName agentId={agentId} className="type-body-strong text-fg">{name}</AgentName>
      </span>
      {time && <span className="type-mono-xs text-faint">{time}</span>}
      {note && <span className="min-w-0 truncate type-small text-faint">· {note}</span>}
    </div>
  );
}
