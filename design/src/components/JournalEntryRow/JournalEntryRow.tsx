import { useId, useState, type LiHTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type JournalEntryRowProps = {
  /** When it was written: "14:05". */
  time: ReactNode;
  /** The first lesson, or what a dream did. */
  headline: ReactNode;
  /** `soft` for an entry with nothing learned, `failed` for a dream that stopped. */
  tone?: "soft" | "failed";
  /** A moon marks a dream; everything else was learned from a chat. */
  dream?: boolean;
  /** Under the headline: the chat it came from, "Chat not available" or "Dream". */
  source: ReactNode;
  /** The dream is running: a live dot, and nothing to open yet. */
  live?: boolean;
  /** The lessons after the headline. Closed, the row says how many there are. */
  lessons?: ReactNode[];
  /** What a dream says it did. */
  report?: ReactNode;
  /** What it noticed and did not act on. */
  noticed?: ReactNode[];
  /** `EntryRow`s, one per thing it changed. */
  changes?: ReactNode;
  /** The last line: the chat, the dream that reviewed it, what it cost. */
  foot?: ReactNode;
  /** The one a link led to. */
  highlighted?: boolean;
  /** Controlled: whether it is open. Left out, it opens and closes by itself. */
  open?: boolean;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
} & LiHTMLAttributes<HTMLLIElement>;

const GRID = "grid w-full grid-cols-[40px_minmax(0,1fr)_14px] gap-x-12 rounded-md px-8 py-10 text-left";

/** One entry of an agent's learning journal. What was learned is its name, so it may take two
 *  lines. Goes in a `<ul>`. */
export function JournalEntryRow({
  time,
  headline,
  tone,
  dream,
  source,
  live,
  lessons = [],
  report,
  noticed = [],
  changes,
  foot,
  highlighted,
  open,
  defaultOpen = false,
  onOpenChange,
  className,
  ...rest
}: JournalEntryRowProps) {
  const body = useId();
  const [own, setOwn] = useState(defaultOpen);
  const shown = !live && (open ?? own);
  const toggle = () => {
    if (open === undefined) setOwn(!shown);
    onOpenChange?.(!shown);
  };

  const content = (
    <>
      <span className="type-mono-sm leading-20 tabular-nums text-faint">{time}</span>
      <span className="flex min-w-0 flex-col">
        <span
          className={cx(
            "break-words",
            !shown && "line-clamp-2",
            tone === "failed" ? "type-ui-medium leading-20 text-failed-text" : tone === "soft" ? "type-ui-para text-muted" : "type-ui-medium leading-20 text-fg",
          )}
        >
          {headline}
        </span>
        <span className="flex min-w-0 items-center gap-6 type-small-para text-faint">
          {live ? <span aria-hidden className="size-7 shrink-0 rounded-pill bg-live animate-shimmer motion-reduce:animate-none" /> : dream && <Icon name="dreams" size={13} />}
          <span className="truncate">
            {source}
            {!shown && lessons.length > 0 && ` · ${lessons.length} more`}
          </span>
        </span>
      </span>
    </>
  );

  return (
    <li className={cx("flex min-w-0 flex-col", className)} {...rest}>
      {live ? (
        <div role="status" className={GRID}>
          {content}
        </div>
      ) : (
        <button
          type="button"
          aria-expanded={shown}
          aria-controls={shown ? body : undefined}
          onClick={toggle}
          className={cx(GRID, "transition-colors focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live", highlighted ? "bg-raised" : "hover:bg-surface")}
        >
          {content}
          <Icon name={shown ? "chevron-down" : "chevron-right"} size={14} tone="faint" className="mt-4" />
        </button>
      )}
      {/* The row's own columns, so what opens lines up under the headline. */}
      {shown && (
        <div id={body} className="grid grid-cols-[40px_minmax(0,1fr)_14px] gap-x-12 px-8 pt-2 pb-16">
          <div className="col-span-3 flex min-w-0 flex-col gap-14 @min-[440px]:col-span-2 @min-[440px]:col-start-2">
            {lessons.length > 0 && (
              <ul className="flex flex-col gap-6 type-ui-para text-fg">
                {lessons.map((lesson, i) => (
                  <li key={i}>{lesson}</li>
                ))}
              </ul>
            )}
            {report != null && <p className="type-ui-para text-fg">{report}</p>}
            {noticed.length > 0 && (
              <section>
                <h4 className="mb-4 type-small-medium text-muted">Noticed, not acted on</h4>
                <ul className="flex flex-col gap-6 type-ui-para text-muted">
                  {noticed.map((line, i) => (
                    <li key={i}>{line}</li>
                  ))}
                </ul>
              </section>
            )}
            {changes != null && (
              <section>
                <h4 className="mb-4 type-small-medium text-muted">Changed</h4>
                <ul className="@container -mx-8 flex flex-col">{changes}</ul>
              </section>
            )}
            {foot != null && <p className="type-small-para text-faint">{foot}</p>}
          </div>
        </div>
      )}
    </li>
  );
}
