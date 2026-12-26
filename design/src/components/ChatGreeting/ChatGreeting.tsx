import type { HTMLAttributes, ReactNode } from "react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { cx } from "../../lib/cx";
import { AgentName } from "../AgentName/AgentName";

export type ChatStarter = {
  /** The skill it asks for: "weekly-report". */
  name: string;
  /** What it does, in one line. */
  description: string;
};

export type ChatGreetingProps = {
  agentId: string;
  name: string;
  /** "What’s on your mind?". */
  greeting?: ReactNode;
  /** "Topic 4 of 5 · nothing sent yet". */
  meta?: ReactNode;
  /** Lights the sigil's signal dot while the agent is live. */
  live?: boolean;
  /** The agent's uploaded picture, drawn in place of its sigil. */
  image?: string;
  /** A few things this agent can do. Pressing one starts the message; it does not send it. */
  starters?: ChatStarter[];
  onStart?: (starter: ChatStarter) => void;
  /** Something is typed: the starters go, and leave their room so nothing jumps. */
  typing?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/** What an empty topic shows in place of history (X34). */
export function ChatGreeting({ agentId, name, greeting = "What’s on your mind?", meta, live, image, starters, onStart, typing, className, ...rest }: ChatGreetingProps) {
  return (
    <div className={cx("flex w-full flex-col items-center gap-6 text-center", className)} {...rest}>
      <span className="flex items-center gap-8">
        <Sigil agentId={agentId} size="sm" live={live} image={image} />
        <AgentName agentId={agentId} className="type-body-medium text-fg">{name}</AgentName>
      </span>
      <h2 className="type-title text-fg">{greeting}</h2>
      {meta && <p className="type-mono-xs text-faint">{meta}</p>}
      {!!starters?.length && (
        <ul aria-label={`Things ${name} can do`} className={cx("mt-14 flex w-full max-w-480 animate-fade-in flex-col", typing && "invisible")}>
          {starters.map((s) => (
            <li key={s.name}>
              <button
                type="button"
                onClick={() => onStart?.(s)}
                className="flex w-full items-center gap-12 rounded-md px-10 py-10 text-left transition-colors duration-[var(--vz-duration-fast)] hover:bg-surface"
              >
                <span className="min-w-0 flex-1 truncate type-body-medium text-fg">{s.description || s.name}</span>
                <span className="max-w-160 shrink-0 truncate type-mono-xs text-faint">/{s.name}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
