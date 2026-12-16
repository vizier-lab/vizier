import { useId, useState, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { plainPress } from "../../lib/plainPress";

export type EntryRowProps = {
  name: ReactNode;
  /** The name is an identifier (a file, a function, a secret). */
  mono?: boolean;
  /** Before the name: a file type, a logo, when it next runs. */
  lead?: ReactNode;
  /** What it is, beside the name; under it when the list is narrow. */
  detail?: ReactNode;
  /** The one thing worth knowing, at the right: a count, a date, what is wrong. */
  fact?: ReactNode;
  /** `failed` and `waiting` say the fact is a problem; a healthy one stays faint. */
  tone?: "failed" | "waiting";
  /** Where the row goes. */
  href?: string;
  /** With `href`, a plain press calls this in place of the link, which still opens in a new tab. */
  onSelect?: () => void;
  /** At most one control, beside the row: a Switch, a MoreMenu, a small Button. */
  action?: ReactNode;
  /** It is switched off or paused: the name goes faint. */
  off?: boolean;
  /** The one being shown next to the list. */
  selected?: boolean;
  /** Given, the row opens in place and these are drawn under it. */
  children?: ReactNode;
  /** Controlled: whether it is open. Left out, it opens and closes by itself. */
  open?: boolean;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  className?: string;
};

/** The one row of an agent's pages: a name, one fact, at most one control. Goes in an `EntryList`. */
export function EntryRow({
  name,
  mono,
  lead,
  detail,
  fact,
  tone,
  href,
  onSelect,
  action,
  off,
  selected,
  children,
  open,
  defaultOpen = false,
  onOpenChange,
  className,
}: EntryRowProps) {
  const body = useId();
  const [own, setOwn] = useState(defaultOpen);
  const folds = children !== undefined;
  const shown = folds && (open ?? own);
  const toggle = () => {
    if (open === undefined) setOwn(!shown);
    onOpenChange?.(!shown);
  };

  const main = cx(
    "flex min-h-42 min-w-0 flex-1 flex-wrap items-center gap-x-12 gap-y-2 rounded-md px-8 py-8 text-left @min-[480px]:flex-nowrap",
    "focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live",
  );
  const content = (
    <>
      {lead != null && <span className="flex shrink-0 items-center type-small tabular-nums text-faint">{lead}</span>}
      <span
        className={cx(
          "min-w-0 flex-1 truncate @min-[480px]:flex-initial",
          mono ? "type-code-medium" : "type-ui-medium",
          off ? "text-faint" : "text-fg",
        )}
      >
        {name}
      </span>
      {detail != null && (
        <span className={cx("order-last min-w-0 basis-full truncate type-small @min-[480px]:order-none @min-[480px]:flex-1 @min-[480px]:basis-0", off ? "text-faint" : "text-muted")}>
          {detail}
        </span>
      )}
      {fact != null && (
        <span className={cx("ml-auto shrink-0 type-small whitespace-nowrap", tone === "failed" ? "text-failed-text" : tone === "waiting" ? "text-retrying" : "text-faint")}>
          {fact}
        </span>
      )}
      {folds && <Icon name={shown ? "chevron-down" : "chevron-right"} size={14} tone="faint" className={fact == null ? "ml-auto" : undefined} />}
    </>
  );

  return (
    <li className={cx("flex min-w-0 flex-col", className)}>
      <div className={cx("flex min-w-0 items-center gap-4 rounded-md pr-8 transition-colors hover:bg-surface", selected && "bg-raised hover:bg-raised")}>
        {folds ? (
          <button type="button" aria-expanded={shown} aria-controls={shown ? body : undefined} onClick={toggle} className={main}>
            {content}
          </button>
        ) : href !== undefined ? (
          <a href={href} onClick={plainPress(onSelect)} aria-current={selected ? "true" : undefined} className={main}>
            {content}
          </a>
        ) : onSelect ? (
          <button type="button" onClick={onSelect} aria-current={selected ? "true" : undefined} className={main}>
            {content}
          </button>
        ) : (
          <span className={main}>{content}</span>
        )}
        {/* A sibling of the row's own button or link: a control is never nested in another. */}
        {action != null && <span className="flex shrink-0 items-center">{action}</span>}
      </div>
      {shown && (
        <div id={body} className="flex min-w-0 flex-col gap-14 pt-14 pr-8 pb-16 pl-24">
          {children}
        </div>
      )}
    </li>
  );
}
