import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { TextLink } from "../TextLink/TextLink";

export type CallArgumentsProps = {
  /** The call's arguments, as the tool received them. */
  value: Record<string, unknown>;
  /** Copies the arguments as JSON. Left out, there is no copy link. */
  onCopy?: () => void;
} & HTMLAttributes<HTMLDivElement>;

/** Past this, opened lists show their first items and say how many are left. */
const LIST_CAP = 5;
/** Past this, text is clamped to three lines. */
const LONG_TEXT = 120;

function Value({ value }: { value: unknown }): ReactNode {
  const [open, setOpen] = useState(false);
  if (Array.isArray(value)) {
    if (value.every((v) => v === null || typeof v !== "object")) {
      return (
        <span className="flex flex-wrap gap-4">
          {value.map((v, i) => (
            <span key={i} className="rounded-pill border border-border px-6 type-mono-xs text-muted">
              {String(v)}
            </span>
          ))}
        </span>
      );
    }
    return (
      <Fold label={`[${value.length} ${value.length === 1 ? "item" : "items"}]`} open={open} onToggle={() => setOpen(!open)}>
        <span className="flex flex-col type-mono-xs text-soft">
          {value.slice(0, LIST_CAP).map((v, i) => (
            <span key={i} className="truncate">
              {JSON.stringify(v)}
            </span>
          ))}
          {value.length > LIST_CAP && <span className="text-faint">… {value.length - LIST_CAP} more, in the copied JSON</span>}
        </span>
      </Fold>
    );
  }
  if (value !== null && typeof value === "object") {
    const keys = Object.keys(value);
    return (
      <Fold label={`{${keys.length} ${keys.length === 1 ? "field" : "fields"}}`} open={open} onToggle={() => setOpen(!open)}>
        <Fields value={value as Record<string, unknown>} />
      </Fold>
    );
  }
  if (typeof value === "string") {
    return <span className={cx("type-small text-soft", value.length > LONG_TEXT && "line-clamp-3 whitespace-pre-wrap")}>{value}</span>;
  }
  return <span className="type-mono-xs text-soft">{String(value)}</span>;
}

/** A nested value, folded to its size until opened. */
function Fold({ label, open, onToggle, children }: { label: string; open: boolean; onToggle: () => void; children: ReactNode }) {
  return (
    <span className="flex flex-col gap-2">
      <button type="button" aria-expanded={open} onClick={onToggle} className="flex w-fit items-center gap-2 rounded-xs type-mono-xs text-faint hover:text-muted">
        <Icon name={open ? "chevron-down" : "chevron-right"} size={11} tone="faint" />
        {label}
      </button>
      {open && children}
    </span>
  );
}

function Fields({ value }: { value: Record<string, unknown> }) {
  return (
    <span className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-14 gap-y-4">
      {Object.entries(value).map(([key, v]) => (
        <span key={key} className="contents">
          <span className="type-mono-xs text-faint">{key}</span>
          <span className="min-w-0">
            <Value value={v} />
          </span>
        </span>
      ))}
    </span>
  );
}

/**
 * Every argument of a call, as a list rather than raw JSON (X49): short values as they are, long
 * text clamped, lists of words as tags, nested objects and lists folded to their size. However
 * many arguments a tool takes, the panel grows only as far as it is unfolded.
 */
export function CallArguments({ value, onCopy, className, ...rest }: CallArgumentsProps) {
  return (
    <div className={cx("flex flex-col gap-6", className)} {...rest}>
      <Fields value={value} />
      {onCopy && (
        <div>
          <TextLink onClick={onCopy}>Copy as JSON</TextLink>
        </div>
      )}
    </div>
  );
}
