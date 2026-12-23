import type { ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";
import { IconButton } from "../IconButton/IconButton";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";

export type WorkPanelProps = {
  /** "Running in the background", or the item's own words once one is open. */
  title: ReactNode;
  /** After the title: how many there are, or an item's time. */
  meta?: ReactNode;
  /** Before the title: whose item this is (a `WorkFace` or a sigil). */
  face?: ReactNode;
  /** One item of a list is showing: the arrow back to it. */
  onBack?: () => void;
  onClose: () => void;
  /** The list or the item; it scrolls. */
  children: ReactNode;
  /** The name for assistive tech when `title` is not plain text. */
  label?: string;
  className?: string;
};

/**
 * What the message box opens above its text: the running work, one piece of it, or a side question.
 * The composer is its frame, or a sheet on a phone, so it draws none of its own.
 */
export function WorkPanel({ title, meta, face, onBack, onClose, children, label, className }: WorkPanelProps) {
  const reduced = useReducedMotion();
  return (
    <div role="dialog" aria-label={label ?? (typeof title === "string" ? title : undefined)} className={cx("flex min-h-0 w-full flex-col", className)}>
      <div className="flex h-44 shrink-0 items-center gap-8 pr-8 pl-14 max-lg:h-52">
        {onBack && (
          <IconButton variant="ghost" size="sm" icon="chevron-left" aria-label="Back to the list" className="-ml-8 max-lg:size-44" onClick={onBack} />
        )}
        {face}
        <span className="min-w-0 truncate type-ui-strong text-fg">{title}</span>
        {meta != null && <span className="shrink-0 type-mono-xs text-faint">{meta}</span>}
        <span className="flex-1" />
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close panel" className="max-lg:size-44" onClick={onClose} />
      </div>
      {/* An item slides in from the list; the list itself simply is there. */}
      <motion.div
        key={onBack ? "item" : "list"}
        initial={onBack && !reduced ? { opacity: 0, x: 10 } : false}
        animate={{ opacity: 1, x: 0 }}
        transition={{ duration: motionDurations.base, ease: motionEases.arrive }}
        className="flex min-h-0 flex-1 flex-col overflow-y-auto px-14 pb-10"
      >
        {children}
      </motion.div>
    </div>
  );
}
