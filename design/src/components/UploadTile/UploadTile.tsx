import type { HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";

export type UploadTileState = "ready" | "sending" | "saving" | "sent" | "failed";

export type UploadTileProps = {
  name: string;
  state?: UploadTileState;
  /** "4.8 MB"; while sending, "1.2 of 4.8 MB". */
  amount?: string;
  /** While sending: how much has gone, 0 to 1. */
  progress?: number;
  /** Why it failed: "Connection dropped", "Over the 25 MB limit". */
  reason?: string;
  /** The picture itself, for one that can be shown. */
  picture?: string;
  /** What stands in for a file without a picture. */
  kind?: "image" | "video" | "audio" | "file";
  onRemove: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "children">;

const ICONS: Record<NonNullable<UploadTileProps["kind"]>, IconName> = { image: "image", video: "video", audio: "music", file: "file" };

/**
 * A file waiting in the message box, on its way, or stuck. It keeps one size while it is sent, so a
 * changing number never moves its neighbours; a failed one widens to show why. The bar fills with what has been sent,
 * then runs on while the server stores it: it never says it is done before it is.
 */
export function UploadTile({ name, state = "ready", amount, progress = 0, reason, picture, kind = "file", onRemove, className, ...rest }: UploadTileProps) {
  const failed = state === "failed";
  const moving = state === "sending" || state === "saving";
  const part = Math.max(0, Math.min(1, progress));
  const words = state === "saving" ? "Saving…" : state === "sent" ? "Uploaded" : failed ? reason : undefined;
  const act = moving ? "Cancel" : "Remove";
  return (
    <div
      data-state={state}
      data-picture={picture ? "over" : undefined}
      data-picture-name={name}
      data-picture-meta={state === "sending" ? undefined : amount}
      className={cx(
        "relative flex h-44 shrink-0 items-center gap-8 overflow-hidden rounded-md pr-4 pl-6",
        failed ? "w-max max-w-280 min-w-196 max-lg:min-w-210" : "w-196 max-lg:w-210",
        failed ? "bg-failed-bg inset-ring inset-ring-failed-line" : "bg-raised",
        className,
      )}
      {...rest}
    >
      <span className={cx("flex size-32 shrink-0 items-center justify-center overflow-hidden rounded-sm", failed && !picture ? "text-failed" : "bg-pressed text-muted")}>
        {picture ? <img src={picture} alt="" data-picture-src className="size-full object-cover" /> : <Icon name={failed ? "alert" : ICONS[kind]} size={16} />}
      </span>
      <span className="min-w-0 flex-1">
        <span title={picture ? undefined : name} className="block truncate type-small-medium text-fg">
          {name}
        </span>
        <span className={cx("flex items-center gap-4 truncate", failed ? "text-failed-text" : "text-faint")} title={failed ? reason : undefined}>
          {state === "sent" && <Icon name="check" size={12} />}
          <span className={cx("truncate", words ? "type-small" : "type-mono-xs tabular-nums")}>{words ?? amount}</span>
        </span>
      </span>
      <button
        type="button"
        aria-label={`${act} ${name}`}
        title={act}
        onClick={onRemove}
        className="flex size-24 shrink-0 items-center justify-center rounded-sm text-faint hover:bg-pressed hover:text-fg max-lg:-mr-4 max-lg:size-44"
      >
        <Icon name="close" size={13} />
      </button>
      {moving && (
        <span
          role="progressbar"
          aria-label={state === "saving" ? `Saving ${name}` : name}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={state === "saving" ? undefined : Math.round(part * 100)}
          className="absolute inset-x-0 bottom-0 h-3 overflow-hidden bg-border-strong"
        >
          <span
            className={cx(
              "block h-full bg-live",
              state === "saving" ? "w-1/3 animate-indeterminate motion-reduce:w-full motion-reduce:animate-none" : "w-full origin-left transition-transform ease-linear motion-reduce:transition-none",
            )}
            style={state === "saving" ? undefined : { transform: `scaleX(${part})` }}
          />
        </span>
      )}
    </div>
  );
}
