import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Spinner } from "../TrailHead/TrailHead";

export type BannerTone = "offline" | "reconnected" | "working" | "failed";

export type BannerProps = {
  tone: BannerTone;
  /** The condition, one line: "Connection lost · reconnecting in 3 s". */
  title: ReactNode;
  /**
   * Offline and failed: a second line, what stops working and what keeps working. Working: the detail
   * beside the title ("Downloading a voice model · 412 MB of 1.2 GB"), under it when there is no room.
   */
  message?: ReactNode;
  /** Buttons: "Retry now", "Open config". */
  actions?: ReactNode;
  /** Working only: figures at the end of the line, in mono: "2 min left · 34%". */
  meta?: ReactNode;
  /** Working only: whose work it is; the spinner takes this agent's color. */
  agentId?: string;
  /** Working only: how far along it is, under the line. A compact `ProgressBar`. */
  children?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/**
 * A persistent page-level condition. Reconnected shows for 4 s, then
 * the caller removes it. Also used inline in chat for a lost connection.
 *
 * The offline tone says what is unavailable: the title names the condition and the
 * message names what stops working and what keeps working.
 */
export function Banner({ tone, title, message, actions, meta, agentId, children, className, ...rest }: BannerProps) {
  if (tone === "working") {
    return (
      <div
        role="status"
        className={cx("@container flex flex-col gap-8 rounded-md border border-border-strong bg-surface px-12 py-8 animate-slide-down-in motion-reduce:animate-none", className)}
        {...rest}
      >
        <div className="grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-8 gap-y-2 @min-[560px]:grid-cols-[auto_auto_minmax(0,1fr)_auto]">
          <Spinner agentId={agentId} />
          <p className="min-w-0 truncate type-small-medium text-fg">{title}</p>
          {message && (
            <p className="col-span-2 col-start-2 row-start-2 min-w-0 truncate type-small text-muted @min-[560px]:col-span-1 @min-[560px]:col-start-3 @min-[560px]:row-start-1">{message}</p>
          )}
          {(meta || actions) && (
            <div className="col-start-3 row-start-1 flex items-center gap-8 @min-[560px]:col-start-4">
              {meta && <span className="type-mono-xs text-faint tabular-nums">{meta}</span>}
              {actions}
            </div>
          )}
        </div>
        {children}
      </div>
    );
  }
  if (tone === "failed") {
    return (
      <div
        role="alert"
        className={cx("flex items-center gap-14 rounded-lg border border-failed-line bg-failed-bg py-14 pr-14 pl-16 animate-slide-down-in motion-reduce:animate-none", className)}
        {...rest}
      >
        <Icon name="alert" tone="failed" />
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <p className="type-body-medium text-failed-text">{title}</p>
          {message && <p className="type-ui text-muted">{message}</p>}
        </div>
        {actions && <div className="flex shrink-0 items-center gap-10">{actions}</div>}
      </div>
    );
  }
  const offline = tone === "offline";
  return (
    <div
      role="status"
      className={cx(
        "flex items-center gap-8 rounded-md border px-12 py-8 animate-slide-down-in motion-reduce:animate-none",
        offline ? "border-retrying-line bg-retrying-bg" : "border-border-strong bg-surface",
        className,
      )}
      {...rest}
    >
      <span aria-hidden className={cx("size-7 shrink-0 rounded-pill", offline ? "bg-retrying" : "bg-live")} />
      {offline && message ? (
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <p className="type-small-medium text-fg">{title}</p>
          <p className="type-ui text-muted">{message}</p>
        </div>
      ) : (
        <p className="min-w-0 flex-1 type-small-medium text-fg">{title}</p>
      )}
      {actions && <div className="flex shrink-0 items-center gap-8">{actions}</div>}
    </div>
  );
}
