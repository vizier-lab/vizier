import type { ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";
import { IconButton } from "../IconButton/IconButton";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";

export type StatusPanelProps = {
  /** "Background work", or the item's own words once one is open. */
  title: ReactNode;
  /** Mono meta after the title: "2 running · 1 to deliver", or an item's time. */
  meta?: ReactNode;
  /** Before the title: whose item this is (a `WorkFace` or a sigil). */
  face?: ReactNode;
  /** One item of a list is showing: the arrow back to it. */
  onBack?: () => void;
  onClose: () => void;
  /** A search field above the list. */
  search?: ReactNode;
  /** Filter tabs under the search. */
  tabs?: ReactNode;
  /** The list or the item; it scrolls. */
  children: ReactNode;
  /** A footer line under it. */
  footer?: ReactNode;
  /** The name for assistive tech when `title` is not plain text. */
  label?: string;
  className?: string;
};

/** What a status pill opens: a header with its close, a scrolling body and perhaps a footer. */
export function StatusPanel({
  title,
  meta,
  face,
  onBack,
  onClose,
  search,
  tabs,
  children,
  footer,
  label,
  className,
}: StatusPanelProps) {
  const reduced = useReducedMotion();
  return (
    <div
      role="dialog"
      aria-label={label ?? (typeof title === "string" ? title : undefined)}
      className={cx(
        "flex min-h-0 w-full flex-col overflow-hidden rounded-xl border border-border-strong bg-surface shadow-popover",
        className,
      )}
    >
      <div className="flex shrink-0 items-center gap-8 border-b border-border py-8 pr-8 pl-14">
        {onBack && <IconButton variant="ghost" size="sm" icon="chevron-left" aria-label="Back to the list" className="-ml-8" onClick={onBack} />}
        {face}
        <span className="min-w-0 truncate type-ui-strong text-fg">{title}</span>
        {meta != null && <span className="shrink-0 type-mono-xs text-faint">{meta}</span>}
        <span className="flex-1" />
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close panel" onClick={onClose} />
      </div>
      {search && <div className="shrink-0 px-14 pt-10">{search}</div>}
      {tabs && <div className="shrink-0 px-14 pt-10">{tabs}</div>}
      {/* An item slides in from the list; the list itself simply is there. */}
      <motion.div
        key={onBack ? "item" : "list"}
        initial={onBack && !reduced ? { opacity: 0, x: 10 } : false}
        animate={{ opacity: 1, x: 0 }}
        transition={{ duration: motionDurations.base, ease: motionEases.arrive }}
        className="flex min-h-0 flex-1 flex-col overflow-y-auto px-14 py-8"
      >
        {children}
      </motion.div>
      {footer && <div className="flex shrink-0 items-center justify-between gap-12 border-t border-border px-14 py-10">{footer}</div>}
    </div>
  );
}
