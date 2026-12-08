import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type BrowserPagesProps = {
  /** How many pages were visited. */
  count: number;
  /** "fares.example · last at 14:09". */
  meta?: ReactNode;
  /** The last page's picture. */
  thumbnail?: string;
  /** One FileCard per page, in an AttachmentStrip. */
  children?: ReactNode;
  defaultOpen?: boolean;
} & HTMLAttributes<HTMLDivElement>;

/**
 * A closed browser (D71): one quiet line with the last page as a thumbnail; opened, the pages
 * it visited as a strip of cards.
 */
export function BrowserPages({ count, meta, thumbnail, children, defaultOpen = false, className, ...rest }: BrowserPagesProps) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className={cx("overflow-hidden rounded-lg border border-border bg-surface", className)} {...rest}>
      <button type="button" aria-expanded={open} onClick={() => setOpen((o) => !o)} className="flex w-full items-center gap-10 py-8 pr-10 pl-8 text-left">
        <span className="flex h-40 w-64 shrink-0 items-center justify-center overflow-hidden rounded-sm border border-border-strong bg-panel text-faint">
          {thumbnail ? <img src={thumbnail} alt="" className="size-full object-cover object-top" /> : <Icon name="globe" size={15} />}
        </span>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="type-ui-medium text-fg">{count === 1 ? "Browsed 1 page" : `Browsed ${count} pages`}</span>
          {meta && <span className="truncate type-mono-xs text-faint">{meta}</span>}
        </span>
        <Icon name={open ? "chevron-down" : "chevron-right"} size={14} tone="faint" />
      </button>
      {open && <div className="px-10 pb-10">{children}</div>}
    </div>
  );
}
