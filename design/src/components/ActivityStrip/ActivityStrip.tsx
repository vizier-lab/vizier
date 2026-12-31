import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Braille } from "../Braille/Braille";

/** Working: a step is running. Finished: the reply is in the chat. Answered: what the person just answered. */
export type ActivityStripState = "working" | "finished" | "answered";

export type ActivityStripProps = {
  state: ActivityStripState;
  /** The step or the summary, in one line. */
  children: ReactNode;
  onDismiss: () => void;
  /** Goes to the conversation. */
  onView: () => void;
} & HTMLAttributes<HTMLDivElement>;

const SAID: Record<ActivityStripState, string> = { working: "Working: ", finished: "Finished: ", answered: "Answered: " };
const ACTION = "shrink-0 rounded-xs px-6 py-2 type-small-medium text-muted transition-colors hover:bg-raised hover:text-fg";

/**
 * What the agent is doing, above the message box, while the conversation is out of sight. Always one line
 * of one height, so quick steps change its words and never the page. What needs an answer is an AnswerDock.
 */
export function ActivityStrip({ state, children, onDismiss, onView, className, ...rest }: ActivityStripProps) {
  return (
    <div className={cx("flex h-32 min-w-0 items-center gap-8 rounded-md border border-border bg-surface pr-4 pl-10", className)} {...rest}>
      <span aria-hidden className={cx("flex size-14 shrink-0 items-center justify-center", state === "working" ? "text-live-text" : "text-faint")}>
        {state === "working" ? <Braille className="type-code" /> : <Icon name={state === "answered" ? "check" : "reply"} size={14} />}
      </span>
      <span role="status" className={"min-w-0 flex-1 truncate type-mono-sm text-soft"}>
        <span className="sr-only">{SAID[state]}</span>
        {children}
      </span>
      <button type="button" onClick={onDismiss} className={ACTION}>
        Dismiss
      </button>
      <button type="button" onClick={onView} className={ACTION}>
        View in Chat <span aria-hidden>→</span>
      </button>
    </div>
  );
}
