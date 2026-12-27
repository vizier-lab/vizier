import { useEffect, useRef, type HTMLAttributes } from "react";
import { cx } from "../../lib/cx";

export type BuildOutputProps = {
  label: string;
  text: string;
  /** More may come: it stays at the end unless the person has scrolled up. */
  live?: boolean;
  /** Said while there is nothing yet. */
  empty?: string;
} & Omit<HTMLAttributes<HTMLPreElement>, "children">;

/** What a program printed (X143), while it runs and after. */
export function BuildOutput({ label, text, live, empty = "Nothing printed yet.", className, ...rest }: BuildOutputProps) {
  const box = useRef<HTMLPreElement>(null);
  const atEnd = useRef(true);
  useEffect(() => {
    if (box.current && atEnd.current) box.current.scrollTop = box.current.scrollHeight;
  }, [text]);
  return (
    <pre
      ref={box}
      tabIndex={0}
      role="log"
      aria-label={label}
      aria-live="off"
      aria-busy={live || undefined}
      onScroll={(e) => {
        const at = e.currentTarget;
        atEnd.current = at.scrollHeight - at.scrollTop - at.clientHeight < 24;
      }}
      className={cx("max-h-400 min-h-120 overflow-y-auto rounded-md border border-border bg-surface px-16 py-12 type-code-block whitespace-pre-wrap text-soft wrap-anywhere", className)}
      {...rest}
    >
      {text || <span className="text-faint">{empty}</span>}
    </pre>
  );
}
