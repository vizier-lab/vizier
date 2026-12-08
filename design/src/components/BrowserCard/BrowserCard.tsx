import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { DotLoader } from "../DotLoader/DotLoader";
import { IconButton } from "../IconButton/IconButton";

/** `idle`: open, with nothing happening in it. */
export type BrowserCardState = "working" | "idle" | "waiting" | "driving";

export type BrowserCardProps = {
  state: BrowserCardState;
  /** "fares.example". */
  host: string;
  /** "/search?from=CGK", drawn quieter than the host. */
  path?: string;
  /** Shown from two tabs. */
  tabs?: number;
  /** The latest picture of the page. Left out, the viewport waits for one. */
  frame?: { src: string; width: number; height: number };
  /** Where the agent last acted, in the page's own pixels. */
  target?: { x: number; y: number; w: number; h: number };
  /** What the agent is doing, worded like the activity trail. */
  caption?: ReactNode;
  /** While waiting: what the agent needs. */
  ask?: { title: ReactNode; detail?: ReactNode };
  onExpand?: () => void;
  onTakeOver?: () => void;
  onDecline?: () => void;
  onHandBack?: () => void;
  /** While driving, where the app shows the browser itself: open it again. */
  onShow?: () => void;
  onClose?: () => void;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

const STATES: Record<BrowserCardState, { word: string; text: string; dot: string }> = {
  working: { word: "live", text: "text-live-text", dot: "bg-live animate-dot-wave motion-reduce:animate-none" },
  idle: { word: "open", text: "text-faint", dot: "bg-dot-off" },
  waiting: { word: "paused", text: "text-faint", dot: "bg-dot-off" },
  driving: { word: "you", text: "text-fg", dot: "bg-ink" },
};

const percent = (part: number, whole: number) => `${Math.min(100, Math.max(0, (part / whole) * 100))}%`;

/** The agent's pointer over the page, with a ring where it acted. */
function Marker({ frame, target }: Required<Pick<BrowserCardProps, "frame" | "target">>) {
  const at = {
    left: percent(target.x + target.w / 2, frame.width),
    top: percent(target.y + target.h / 2, frame.height),
  };
  return (
    <span aria-hidden className="pointer-events-none absolute transition-[left,top] duration-500 motion-reduce:transition-none" style={at}>
      <span className="absolute -top-14 -left-14 size-28 animate-ping rounded-pill border-2 border-live motion-reduce:animate-none" />
      <svg viewBox="0 0 24 24" className="absolute size-18 fill-ink stroke-ground drop-shadow-sm" strokeWidth={1.5} strokeLinejoin="round">
        <path d="M3 2l15 9-6.5 1.5L8 19z" />
      </svg>
    </span>
  );
}

/**
 * The agent's browser, live under the activity trail (D70): the page as it changes, where the
 * agent acted, and the moments the person has a say in: it needs them, or they are driving.
 */
export function BrowserCard({
  state,
  host,
  path,
  tabs,
  frame,
  target,
  caption,
  ask,
  onExpand,
  onTakeOver,
  onDecline,
  onHandBack,
  onShow,
  onClose,
  className,
  ...rest
}: BrowserCardProps) {
  const mark = STATES[state];
  const waiting = state === "waiting";
  return (
    <div
      role="group"
      aria-label={`The agent's browser on ${host}`}
      className={cx("overflow-hidden rounded-lg border bg-surface", waiting ? "border-border-hover" : "border-border", className)}
      {...rest}
    >
      <div className="flex h-36 items-center gap-8 pr-6 pl-10 text-muted">
        <Icon name="globe" size={14} />
        <span className="min-w-0 flex-1 truncate type-mono-sm" title={`${host}${path ?? ""}`}>
          <span className="text-fg">{host}</span>
          {path && <span className="text-faint">{path}</span>}
        </span>
        {tabs != null && tabs > 1 && (
          <span className="shrink-0 rounded-pill border border-border px-8 type-mono-xs text-faint">{tabs} tabs</span>
        )}
        <span className={cx("inline-flex shrink-0 items-center gap-6 type-mono-xs", mark.text)}>
          <span aria-hidden className={cx("size-6 rounded-pill", mark.dot)} />
          {mark.word}
        </span>
        {onExpand && <IconButton variant="ghost" size="sm" icon="maximize" aria-label="Bigger view" onClick={onExpand} />}
        {onTakeOver && !waiting && state !== "driving" && (
          <IconButton variant="ghost" size="sm" icon="app-window" aria-label="Take over the browser" onClick={onTakeOver} />
        )}
        {onClose && state !== "driving" && (
          <IconButton variant="ghost" size="sm" icon="close" aria-label="Close the browser" onClick={onClose} />
        )}
      </div>
      <div
        className="relative overflow-hidden border-t border-border bg-panel"
        style={{ aspectRatio: frame ? `${frame.width} / ${frame.height}` : "16 / 10" }}
      >
        {frame ? (
          <img src={frame.src} alt={`The page at ${host}`} className="size-full object-contain object-top" />
        ) : (
          <span className="flex size-full items-center justify-center">
            <DotLoader tone="muted" label="Loading the page" />
          </span>
        )}
        {state === "working" && frame && target && <Marker frame={frame} target={target} />}
        {state === "working" && caption && (
          <span className="absolute bottom-10 left-10 flex max-w-[calc(100%-20px)] items-center gap-6 rounded-pill border border-border-strong surface-float py-4 pr-10 pl-8 type-small text-fg shadow-dialog">
            <span aria-hidden className="size-6 shrink-0 rounded-pill bg-live" />
            <span className="truncate">{caption}</span>
          </span>
        )}
        {onTakeOver && (state === "working" || state === "idle") && (
          // The picture looks clickable, so it answers a click. A mouse shortcut only: the
          // keyboard has the button in the header.
          <button
            type="button"
            tabIndex={-1}
            aria-hidden
            onClick={onTakeOver}
            className="absolute inset-0 flex cursor-pointer items-center justify-center bg-panel/60 opacity-0 transition-opacity hover:opacity-100 motion-reduce:transition-none"
          >
            <span className="inline-flex h-28 items-center gap-6 rounded-sm bg-ink pr-10 pl-8 type-small-strong text-ground shadow-dialog">
              <Icon name="app-window" size={13} />
              {state === "working" ? "Take over (stops the agent)" : "Take over"}
            </span>
          </button>
        )}
        {waiting && (
          <div className="absolute inset-0 flex items-center justify-center overflow-y-auto bg-panel/80 p-16 backdrop-blur-[2px]">
            <div className="m-auto flex max-w-340 flex-col items-center gap-10 text-center">
              <span className="type-ui-strong text-fg">{ask?.title ?? "The agent needs you"}</span>
              {ask?.detail && <span className="type-small-para text-muted">{ask.detail}</span>}
              <span className="flex flex-wrap justify-center gap-8">
                {onTakeOver && (
                  <Button variant="primary" size="sm" icon="app-window" onClick={onTakeOver}>
                    Take over
                  </Button>
                )}
                {onDecline && (
                  <Button size="sm" onClick={onDecline}>
                    Skip this
                  </Button>
                )}
              </span>
            </div>
          </div>
        )}
        {state === "driving" && (
          <div className="absolute bottom-10 left-10 flex max-w-[calc(100%-20px)] items-center gap-8 rounded-lg border border-border-strong surface-float py-6 pr-6 pl-12 shadow-dialog">
            <span className="truncate type-small text-soft">{onShow ? "You’re driving" : "You’re in the browser window"}</span>
            {onShow && (
              <Button size="sm" icon="app-window" onClick={onShow}>
                Show browser
              </Button>
            )}
            {onHandBack && (
              <Button variant="primary" size="sm" icon="hand" onClick={onHandBack}>
                Hand back
              </Button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
