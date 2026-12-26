import type { ButtonHTMLAttributes, HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

/** What a message points at: words from the conversation, or one of its files. */
export type ReferenceKind = "quote" | "file";

const ICON = { quote: "reply", file: "file" } as const;

export type ReferenceChipProps = {
  kind: ReferenceKind;
  /** The quoted words, or the file's name. */
  label: string;
  onRemove: () => void;
} & Omit<HTMLAttributes<HTMLSpanElement>, "children">;

/** What the message being written is about, above its text in the message box. */
export function ReferenceChip({ kind, label, onRemove, className, ...rest }: ReferenceChipProps) {
  return (
    <span className={cx("inline-flex h-23 max-w-[min(300px,100%)] items-center gap-6 rounded-sm bg-raised px-6 max-lg:h-32", className)} {...rest}>
      <Icon name={ICON[kind]} size={13} tone="muted" />
      <span className={cx("min-w-0 truncate", kind === "quote" ? "type-small text-soft" : "type-small-medium text-fg")} title={label}>
        {label}
      </span>
      <button
        type="button"
        aria-label={kind === "quote" ? "Remove the quote" : `Remove ${label}`}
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
  /** Left out when there is nowhere to go: the file is gone, or the quoted message isn't known. */
  onOpen?: () => void;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">;

/** What a sent message was about, as a quiet line over its text. */
export function ReferenceLine({ kind, label, onOpen, className, ...rest }: ReferenceLineProps) {
  const body = (
    <>
      <Icon name={ICON[kind]} size={13} tone="faint" className="mt-2" />
      <span className="line-clamp-2 min-w-0 [overflow-wrap:anywhere]">{label}</span>
    </>
  );
  const look = cx("flex max-w-full items-start gap-6 rounded-xs text-left type-small-para text-muted", className);
  if (!onOpen) return <span className={look}>{body}</span>;
  return (
    <button type="button" title={kind === "quote" ? "Show in the conversation" : "Open the file"} onClick={onOpen} className={cx(look, "transition-colors hover:text-fg")} {...rest}>
      {body}
    </button>
  );
}

/** Offered beside text the person selected in a reply. The host places it. */
export function QuoteButton({ className, ...rest }: Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children" | "type">) {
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
        Reply to this
      </button>
    </div>
  );
}
