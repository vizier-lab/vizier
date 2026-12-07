import { useState, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "../../lib/cx";

export type ScriptCallProps = {
  /** "memory_search". */
  name: string;
  /** What the call belongs to (a CallGlyphIcon), drawn before its name to match the run's icons. */
  icon?: ReactNode;
  /** The one argument that says what the call was about: "vector db benchmark", "infra/qdrant.md". */
  args?: ReactNode;
  /** The arguments not shown beside it: drawn as `+N`, so it is plain there is more. */
  more?: number;
  duration?: ReactNode;
  state?: "ok" | "failed";
  /** Several identical calls grouped: shows ×N. */
  repeat?: number;
  /** All the arguments (CallArguments), shown when the line is opened. */
  details?: ReactNode;
} & HTMLAttributes<HTMLDivElement>;

/**
 * A call made from inside a python run, one quiet line under it: the glyph of what it used, its
 * name, its headline argument and how many more there are. Opened, every argument.
 */
export function ScriptCall({ name, icon, args, more, duration, state = "ok", repeat, details, className, ...rest }: ScriptCallProps) {
  const [open, setOpen] = useState(false);
  const failed = state === "failed";
  const row = (
    <>
      {icon && <span className={cx("flex shrink-0", failed ? "text-failed" : "text-faint")}>{icon}</span>}
      <span className={cx("shrink-0 type-mono-sm", failed ? "text-failed" : "text-soft")}>
        {name}
        {repeat && repeat > 1 && <span className="text-faint"> ×{repeat}</span>}
      </span>
      <span className="min-w-0 flex-1 truncate type-mono-xs text-faint">{args}</span>
      {more ? <span className="shrink-0 rounded-pill border border-border px-6 type-mono-xs text-faint">+{more}</span> : null}
      {duration && <span className={cx("shrink-0 type-mono-xs", failed ? "text-failed" : "text-faint")}>{duration}</span>}
      {failed && <span className="sr-only"> (failed)</span>}
    </>
  );
  return (
    <div className={cx("flex flex-col", className)} {...rest}>
      {details ? (
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="group flex min-h-22 w-full items-center gap-8 rounded-xs text-left">
          {row}
        </button>
      ) : (
        <div className="flex min-h-22 items-center gap-8">{row}</div>
      )}
      {details && open && <div className="pb-6 pl-20 pt-2">{details}</div>}
    </div>
  );
}
