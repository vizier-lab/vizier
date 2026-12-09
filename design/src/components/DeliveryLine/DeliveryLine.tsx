import type { ReactNode } from "react";
import { ActivityTrail } from "../ActivityTrail/ActivityTrail";

export type DeliveryLineProps = {
  /** Who or what came back, in bold: "Background work", "Subagent", "researcher", "3 results". */
  subject: ReactNode;
  /** What happened, plainly: "finished", "answered", "is asking". */
  words: ReactNode;
  /** Drawn in the failed tone. */
  failed?: boolean;
  /** The glyphs of what came back. */
  tools?: ReactNode;
  /** How long it took, when that is known. */
  time?: ReactNode;
  /** What unfolds under it: TrailCalls, or a TrailItem. */
  children?: ReactNode;
  className?: string;
};

/**
 * Work coming back to the conversation, as quiet as the trail's own line: no card, no border. One
 * result is one line; several fold into one line over their rows.
 */
export function DeliveryLine({ subject, words, failed, tools, time, children, className }: DeliveryLineProps) {
  const state = failed ? "failed" : "done";
  return (
    <ActivityTrail state={state} agentName={subject} title={words} tools={tools} counts={time} className={className}>
      {children}
    </ActivityTrail>
  );
}
