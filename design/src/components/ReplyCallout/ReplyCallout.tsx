import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

/** GitHub's five: what an agent writes as `> [!WARNING]`. */
export type ReplyCalloutKind = "note" | "tip" | "important" | "warning" | "caution";

// Only what may go wrong has a status colour. The others take the theme's accent.
const QUIET = { fill: "bg-accent/9", lamp: "bg-accent", name: "text-fg" };
const LOOK: Record<ReplyCalloutKind, { label: string; fill: string; lamp: string; name: string }> = {
  note: { label: "Note", ...QUIET },
  tip: { label: "Tip", ...QUIET },
  important: { label: "Important", ...QUIET },
  warning: { label: "Warning", fill: "bg-retrying-bg", lamp: "bg-retrying", name: "text-retrying" },
  caution: { label: "Caution", fill: "bg-failed-bg", lamp: "bg-failed", name: "text-failed-text" },
};

export type ReplyCalloutProps = { kind: ReplyCalloutKind } & HTMLAttributes<HTMLElement>;

/** A note set apart in a reply: a lamp, what it is, and the words. */
export function ReplyCallout({ kind, className, children, ...rest }: ReplyCalloutProps) {
  const { label, fill, lamp, name } = LOOK[kind];
  return (
    <aside aria-label={label} className={cx("flex gap-12 rounded-lg px-14 py-12 type-body-para", fill, className)} {...rest}>
      <span aria-hidden className={cx("mt-8 size-7 shrink-0 rounded-pill", lamp)} />
      <div className="min-w-0 flex-1 text-soft">
        <p className={cx("font-semibold", name)}>{label}</p>
        <div className="[&>*+*]:mt-8">{children}</div>
      </div>
    </aside>
  );
}
