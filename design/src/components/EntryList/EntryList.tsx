import type { HTMLAttributes } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { plainPress } from "../../lib/plainPress";

type ShowAll = {
  /** The true size of the group, not how many are hidden. Left out once they all show. */
  total?: number;
  /** "Show all" by default; "Open all" for a group with a page of its own, "Show fewer" to fold it. */
  label?: string;
} & ({ href: string; onSelect?: () => void } | { href?: undefined; onSelect: () => void });

export type EntryListProps = {
  "aria-label"?: string;
  /** The group is cut short: a last row says how many there are and goes to all of them. */
  showAll?: ShowAll;
} & HTMLAttributes<HTMLUListElement>;

/**
 * A group of `EntryRow`s. The rows are inset so that their text lines up with the text around the
 * list, while their hover reaches past it.
 */
export function EntryList({ showAll, className, children, ...rest }: EntryListProps) {
  const link = "inline-flex min-h-42 items-center gap-4 rounded-md px-8 type-small text-muted underline-offset-2 hover:text-fg hover:underline";
  const text = showAll && (
    <>
      {showAll.label ?? "Show all"}
      {showAll.total !== undefined && (
        <>
          <span>{showAll.total.toLocaleString("en-US")}</span>
          {showAll.href !== undefined && <Icon name="chevron-right" size={13} />}
        </>
      )}
    </>
  );
  return (
    <ul className={cx("@container -mx-8 -my-10 flex min-w-0 flex-col", className)} {...rest}>
      {children}
      {showAll && (
        <li>
          {showAll.href !== undefined ? (
            <a href={showAll.href} onClick={plainPress(showAll.onSelect)} className={link}>
              {text}
            </a>
          ) : (
            <button type="button" onClick={showAll.onSelect} className={link}>
              {text}
            </button>
          )}
        </li>
      )}
    </ul>
  );
}
