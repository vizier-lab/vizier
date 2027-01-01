import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";

export type AgentReplyProps = {
  /** The reply, usually rendered markdown in a Prose. */
  children: ReactNode;
  /** Streaming shows a live caret; failed shows why under the text. */
  state?: "default" | "streaming" | "failed";
  /** Failed: "Stopped: the provider didn't answer in 120 s. What arrived is kept; send again to retry." */
  error?: ReactNode;
  /** Reactions and the add-reaction button. */
  reactions?: ReactNode;
  /** "anthropic/claude-sonnet-5-5 · 6.1k in · 712 out · ~$0.03". */
  stats?: ReactNode;
  /** Who answered when a rule or fallback decided, with the reason for hover, focus and screen readers. */
  route?: { model: string; because: string } | null;
  /** Starts a message about the whole reply. */
  onReply?: () => void;
  onCopy?: () => void;
  onMore?: () => void;
} & HTMLAttributes<HTMLDivElement>;

/** An agent's reply with its meta row. Reply, Copy and ⋯ sit at the end of the meta row and show on hover or focus,
 *  so the text keeps the column's full width, as wide as the activity trail above it. */
export function AgentReply({ children, state = "default", error, reactions, stats, route, onReply, onCopy, onMore, className, ...rest }: AgentReplyProps) {
  return (
    <div className={cx("group relative flex flex-col gap-4", className)} {...rest}>
      <div className="type-prose text-fg" aria-busy={state === "streaming" || undefined}>
        {children}
        {state === "streaming" && (
          <span aria-hidden className="ml-2 inline-block h-18 w-2 translate-y-3 bg-live animate-shimmer motion-reduce:animate-none" />
        )}
      </div>
      {state === "failed" && error && (
        <p role="alert" className="flex items-start gap-6 type-small text-failed-text">
          <Icon name="alert" size={14} tone="failed" className="mt-2" />
          {error}
        </p>
      )}
      {state !== "streaming" && (reactions || stats || route || onReply || onCopy || onMore) && (
        <div className="flex min-h-34 items-center gap-12">
          {reactions && <div className="flex items-center gap-6">{reactions}</div>}
          {route && (
            <span
              tabIndex={0}
              className="min-w-0 truncate rounded-xs type-small text-faint focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live"
              title={route.because}
              aria-label={`Answered by ${route.model}. ${route.because}.`}
            >
              answered by {route.model}
            </span>
          )}
          {stats && (
            <span className="flex min-w-0 items-center gap-6 type-mono-xs whitespace-nowrap text-faint">
              {typeof stats === "string" ? <span className="truncate">{stats}</span> : stats}
            </span>
          )}
          <div className="ml-auto flex items-center gap-2 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 pointer-coarse:opacity-100">
            {onReply && <IconButton variant="ghost" size="sm" icon="reply" aria-label="Reply to this message" title="Reply" onClick={onReply} />}
            {onCopy && <IconButton variant="ghost" size="sm" icon="copy" aria-label="Copy reply" onClick={onCopy} />}
            {onMore && <IconButton variant="ghost" size="sm" icon="more" aria-label="More actions" onClick={onMore} />}
          </div>
        </div>
      )}
    </div>
  );
}
