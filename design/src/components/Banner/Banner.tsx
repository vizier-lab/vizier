import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type BannerTone = "offline" | "reconnected" | "working" | "failed";

export type BannerProps = {
  tone: BannerTone;
  /** The condition, one line: "Connection lost · reconnecting in 3 s". */
  title: ReactNode;
  /** A second line (offline and failed): what stops working, and what keeps working. */
  message?: ReactNode;
  /** Buttons: "Retry now", "Open config". */
  actions?: ReactNode;
  /** Working only: what is under way, under the title. A compact `ProgressBar`. */
  children?: ReactNode;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/**
 * A persistent page-level condition. Reconnected shows for 4 s, then
 * the caller removes it. Also used inline in chat for a lost connection.
 *
 * The offline tone says what is unavailable: the title names the condition and the
 * message names what stops working and what keeps working.
 */
export function Banner({ tone, title, message, actions, children, className, ...rest }: BannerProps) {
  if (tone === "working") {
    return (
      <div
        role="status"
        className={cx("flex items-start gap-8 rounded-md border border-border-strong bg-surface px-12 py-8 animate-slide-down-in motion-reduce:animate-none", className)}
        {...rest}
      >
        <span aria-hidden className="mt-6 size-7 shrink-0 rounded-pill bg-live" />
        <div className="flex min-w-0 flex-1 flex-col gap-6">
          <p className="type-small-medium text-fg">{title}</p>
          {children}
        </div>
        {actions && <div className="flex shrink-0 items-center gap-8">{actions}</div>}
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
