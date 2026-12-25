import { useState, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

/**
 * The model's own reasoning, as a step on the trail like a call: the brain as its marker and its
 * first line. The row opens to the whole thought. `preview` is the plain line shown while it is
 * closed, for a thought whose children are formatted.
 */
export function Thought({ preview, className, children, ...rest }: { preview?: ReactNode } & HTMLAttributes<HTMLLIElement>) {
  const [open, setOpen] = useState(false);
  return (
    <li className={cx("flex flex-col", className)} {...rest}>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-h-28 w-full items-center gap-10 rounded-xs text-left">
        <span aria-hidden className="flex size-14 shrink-0 items-center justify-center">
          <Icon name="brain" size={13} tone="faint" />
        </span>
        <span className="min-w-0 flex-1 truncate type-small text-faint">{open ? "Thought" : (preview ?? children)}</span>
        <Icon name={open ? "chevron-down" : "chevron-right"} size={13} tone="faint" className="shrink-0" />
      </button>
      {open && <blockquote className="pb-6 pl-24 type-ui-para text-muted">{children}</blockquote>}
    </li>
  );
}
