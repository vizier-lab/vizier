import type { ButtonHTMLAttributes, HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

/**
 * What a message points at: words from the conversation, or one of its files; in a project, words from
 * one of its files (`artifact`) or from a page (`page`), and what was mentioned with "@".
 */
export type ReferenceKind = "quote" | "file" | "artifact" | "page" | "path" | "folder" | "run";

const ICON = { quote: "reply", file: "file", artifact: "code", page: "globe", path: "file", folder: "folder", run: "square-terminal" } as const;

/** Words that were quoted, rather than the name of a thing. */
const quoted = (kind: ReferenceKind) => kind === "quote" || kind === "artifact" || kind === "page";
const OPENS: Record<ReferenceKind, string> = {
  quote: "Show in the conversation",
  file: "Open the file",
  artifact: "Show where it was quoted",
  page: "Show the page",
  path: "Open the file",
  folder: "Show the folder",
  run: "Show the command",
};

/** Where quoted words are from, before them: "stream.rs:12–14". */
const Source = ({ children }: { children: string }) => <span className="shrink-0 type-mono-xs text-muted">{children}</span>;

export type ReferenceChipProps = {
  kind: ReferenceKind;
  /** The quoted words, or the file's name. */
  label: string;
  /** Where quoted words are from: the file and its lines, or the page. */
  source?: string;
  /** It can't be found any more: it is still sent as it was. */
  gone?: boolean;
  onRemove: () => void;
} & Omit<HTMLAttributes<HTMLSpanElement>, "children">;

/** What the message being written is about, above its text in the message box. */
export function ReferenceChip({ kind, label, source, gone, onRemove, className, ...rest }: ReferenceChipProps) {
  return (
    <span className={cx("inline-flex h-23 max-w-[min(300px,100%)] items-center gap-6 rounded-sm bg-raised px-6 max-lg:h-32", className)} {...rest}>
      <Icon name={ICON[kind]} size={13} tone="muted" />
      {source && <Source>{source}</Source>}
      <span className={cx("min-w-0 truncate", quoted(kind) ? "type-small text-soft" : "type-small-medium text-fg", gone && "line-through")} title={gone ? `${label} (not there any more)` : label}>
        {label}
      </span>
      {gone && <span className="sr-only">Not there any more</span>}
      <button
        type="button"
        aria-label={quoted(kind) ? "Remove the quote" : `Remove ${label}`}
        onClick={onRemove}
        className="flex size-16 shrink-0 items-center justify-center rounded-xs text-muted hover:text-fg max-lg:size-32"
      >
        <Icon name="close" size={12} />
      </button>
    </span>
  );
}

export type ReferenceLineProps = {
  kind: ReferenceKind;
  label: string;
  /** Where quoted words are from: the file and its lines, or the page. */
  source?: string;
  /** Left out when there is nowhere to go: the file is gone, or the quoted message isn't known. */
  onOpen?: () => void;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">;

/** What a sent message was about, as a quiet line over its text. */
export function ReferenceLine({ kind, label, source, onOpen, className, ...rest }: ReferenceLineProps) {
  const body = (
    <>
      <Icon name={ICON[kind]} size={13} tone="faint" className="mt-2" />
      {source && <Source>{source}</Source>}
      <span className="line-clamp-2 min-w-0 [overflow-wrap:anywhere]">{label}</span>
    </>
  );
  const look = cx("flex max-w-full items-start gap-6 rounded-xs text-left type-small-para text-muted", className);
  if (!onOpen) return <span className={look}>{body}</span>;
  return (
    <button type="button" title={OPENS[kind]} onClick={onOpen} className={cx(look, "transition-colors hover:text-fg")} {...rest}>
      {body}
    </button>
  );
}

/** Offered beside text the person selected, in a reply or in a file. The host places it. */
export function QuoteButton({ children = "Reply to this", className, ...rest }: Omit<ButtonHTMLAttributes<HTMLButtonElement>, "type">) {
  return (
    <div className={cx("inline-flex rounded-lg border border-border-strong surface-float p-4 shadow-popover", className)}>
      <button
        type="button"
        // Pressing it must not clear the selection it is about.
        onPointerDown={(e) => e.preventDefault()}
        className="flex h-28 items-center gap-8 rounded-sm pr-10 pl-8 type-ui text-fg hover:bg-raised max-lg:h-44"
        {...rest}
      >
        <Icon name="reply" size={14} tone="muted" />
        {children}
      </button>
    </div>
  );
}
