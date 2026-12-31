import { type ButtonHTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useAgentNameColor } from "../AgentName/AgentName";
import { Braille } from "../Braille/Braille";

export type TrailHeadProps = {
  /** Live while the work runs; done once it finished; failed when it ended in an error. */
  state: "live" | "done" | "failed";
  /**
   * The line in words, after the name. Live: what the agent is doing now ("Look up open issues for
   * the 0.9 milestone"). Done: "worked"; the tools beside it say with what.
   */
  title: ReactNode;
  /** The agent's name, in bold before the words: "Archivist" used its memory. */
  agentName?: ReactNode;
  /** Whose work it is: while live, the spinner takes this agent's color. */
  agentId?: string;
  /** Beside a finished line: how long it took ("4.5s"), or a short count. */
  counts?: ReactNode;
  /**
   * The glyphs of the kinds of tool used, in the order first used. While live the newest is drawn
   * live, so the line says what is being used now.
   */
  tools?: ReactNode;
  /** The steps are open below. Collapsed shows ›, open shows ⌄. */
  expanded?: boolean;
  /** Nothing to open yet: no chevron, and the line isn't a button. */
  plain?: boolean;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "title">;

/**
 * The braille spinner of work that runs. Given an agent it takes that agent's color, as its name
 * does; a plain agent, or none, keeps the live color.
 */
export function Spinner({ agentId }: { agentId?: string }) {
  const color = useAgentNameColor(agentId ?? "");
  return <Braille className={cx("w-10 type-mono-sm", !color && "text-live-text")} style={color ? { color } : undefined} />;
}

/** The glyph of the tool in use now, among `tools`: it pulses, in the same color as the spinner. */
export function LiveTool({ agentId, children }: { agentId?: string; children: ReactNode }) {
  const color = useAgentNameColor(agentId ?? "");
  return (
    <span className={cx("flex motion-safe:animate-pulse", !color && "text-live-text")} style={color ? { color } : undefined}>
      {children}
    </span>
  );
}

/**
 * The line a stretch of work is drawn as, between the person's message and the agent's reply; it
 * opens and folds the steps. While the work runs a spinner leads it, its words shimmer and the tools
 * used so far follow them. Once done it stands still, with the tools it used and its time.
 */
export function TrailHead({ state, title, agentName, agentId, counts, tools, expanded = true, plain, type = "button", className, ...rest }: TrailHeadProps) {
  const live = state === "live";
  return (
    <button
      type={type}
      aria-expanded={plain ? undefined : expanded}
      disabled={plain}
      className={cx("group flex w-full min-w-0 items-center gap-6 rounded-xs text-left", className)}
      {...rest}
    >
      {live && <Spinner agentId={agentId} />}
      {agentName && <span className="shrink-0 type-small-strong text-fg">{agentName}</span>}
      <span
        className={cx(
          "min-w-0 truncate type-small",
          live ? "text-sweep" : state === "failed" ? "text-failed-text" : "text-muted group-enabled:group-hover:text-soft",
        )}
      >
        {title}
      </span>
      {tools && <span className="flex shrink-0 items-center gap-6 pl-2 text-faint">{tools}</span>}
      {!live && counts && <span className="shrink-0 type-mono-xs text-faint">{counts}</span>}
      {!plain && <Icon name={expanded ? "chevron-down" : "chevron-right"} size={13} tone="faint" className="shrink-0" />}
    </button>
  );
}
