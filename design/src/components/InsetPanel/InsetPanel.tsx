import { forwardRef, type ReactNode } from "react";
import { motion } from "motion/react";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { IconButton } from "../IconButton/IconButton";

export type InsetPanelProps = {
  title: string;
  /** Actions that stay at the foot, right-aligned. */
  footer?: ReactNode;
  onClose: () => void;
  children: ReactNode;
};

/**
 * What a page shows beside itself (a log of changes, one row's details), in the inset `ShellFrame`
 * or `SplitInsets` makes for it: a plain title, a close button and a body that scrolls. It takes
 * the focus when asked through its ref, and covers nothing, so the page stays in use.
 */
export const InsetPanel = forwardRef<HTMLDivElement, InsetPanelProps>(function InsetPanel({ title, footer, onClose, children }, ref) {
  return (
    <motion.div
      ref={ref}
      tabIndex={-1}
      initial={{ opacity: 0, x: 12 }}
      animate={{ opacity: 1, x: 0, transition: { duration: motionDurations.slow, ease: motionEases.arrive } }}
      className="flex min-h-0 flex-1 flex-col outline-none"
    >
      <header className="flex min-h-64 shrink-0 items-center gap-12 pr-12 pl-20">
        <h2 className="min-w-0 flex-1 truncate type-heading text-fg">{title}</h2>
        <IconButton variant="ghost" icon="close" aria-label="Close" onClick={onClose} />
      </header>
      <div className="flex min-h-0 flex-1 flex-col gap-12 overflow-y-auto px-20 pt-4 pb-20">{children}</div>
      {footer && <footer className="flex shrink-0 justify-end gap-8 px-20 pt-12 pb-16">{footer}</footer>}
    </motion.div>
  );
});
