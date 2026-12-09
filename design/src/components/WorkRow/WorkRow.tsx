import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Spinner } from "../TrailHead/TrailHead";

export type WorkRowProps = {
  /** It is running: a spinner leads the row and its words shimmer. */
  live?: boolean;
  /** It waits on something (an answer, its delivery): a still ring leads the row. */
  still?: boolean;
  /** Whose work: a `WorkFace` or a sigil. */
  face?: ReactNode;
  /** A consulted agent's name, in bold before the words. */
  name?: ReactNode;
  /** The script's intent, or the worker's task. */
  words: ReactNode;
  /** After the words: "waiting for talos", "not delivered yet", "failed". */
  status?: ReactNode;
  /** The status is a failure. */
  failed?: boolean;
  /** The glyphs of the tools used, as on a trail's line. */
  tools?: ReactNode;
  /** "1:12". */
  time?: ReactNode;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "name">;

/**
 * One piece of work in a status panel, drawn as the chat draws a line of work. Pressing it turns
 * the panel into that item.
 */
export function WorkRow({ live, still, face, name, words, status, failed, tools, time, type = "button", className, ...rest }: WorkRowProps) {
  return (
    <button
      type={type}
      className={cx("group flex min-h-32 w-full min-w-0 items-center gap-6 rounded-xs text-left max-lg:min-h-40", className)}
      {...rest}
    >
      <span aria-hidden className="flex w-10 shrink-0 items-center justify-center">
        {live ? <Spinner /> : still ? <span className="size-6 rounded-pill inset-ring-[1.5px] inset-ring-muted" /> : null}
      </span>
      {face}
      {name && <span className="shrink-0 type-small-strong text-fg">{name}</span>}
      <span className={cx("min-w-0 truncate type-small", live ? "text-sweep" : "text-muted group-hover:text-soft")}>{words}</span>
      {status && <span className={cx("shrink-0 type-small", failed ? "text-failed-text" : "text-faint")}>{status}</span>}
      {tools && <span className="flex shrink-0 items-center gap-6 pl-2 text-faint">{tools}</span>}
      <span className="flex-1" />
      {time != null && <span className="shrink-0 type-mono-xs text-faint">{time}</span>}
      <Icon name="chevron-right" size={13} tone="faint" className="shrink-0" />
    </button>
  );
}

/** A worker's mark: its place in the spawn that hired it. */
export function WorkFace({ children }: { children: ReactNode }) {
  return (
    <span aria-hidden className="grid size-18 shrink-0 place-items-center rounded-sm bg-raised type-mono-xs-medium text-soft">
      {children}
    </span>
  );
}

/** What a worker was asked, as a message to it: a task, a reply or a follow-up. */
export function WorkAsked({ className, ...rest }: HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={cx(
        "max-w-[88%] self-end rounded-lg bg-raised px-12 py-8 type-ui whitespace-pre-wrap text-fg [overflow-wrap:anywhere]",
        className,
      )}
      {...rest}
    />
  );
}
