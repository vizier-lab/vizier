import { forwardRef, useState, type CSSProperties, type ReactNode } from "react";
import { motion } from "motion/react";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { IconButton } from "../IconButton/IconButton";
import { PageCrown } from "../PageCrown/PageCrown";

export type InsetPanelProps = {
  title: string;
  /** Stands in the title's place: the tabs of a panel that holds several things. */
  bar?: ReactNode;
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
export const InsetPanel = forwardRef<HTMLDivElement, InsetPanelProps>(function InsetPanel({ title, bar, footer, onClose, children }, ref) {
  const [scrolled, setScrolled] = useState(false);
  return (
    <motion.div
      ref={ref}
      tabIndex={-1}
      initial={{ opacity: 0, x: 12 }}
      animate={{ opacity: 1, x: 0, transition: { duration: motionDurations.slow, ease: motionEases.arrive } }}
      className="relative isolate flex min-h-0 flex-1 flex-col outline-none"
    >
      <PageCrown />
      <header className="relative z-10 flex min-h-64 shrink-0 items-center gap-12 pr-12 pl-20">
        {bar ? <div className="flex min-w-0 flex-1">{bar}</div> : <h2 className="min-w-0 flex-1 truncate type-heading text-fg">{title}</h2>}
        <IconButton variant="ghost" icon="close" aria-label="Close" onClick={onClose} />
      </header>
      {/* Reaches a little up behind the header, so what goes out does so below its title. Positioned, so that
          words only for a screen reader scroll with it, and can't make the panel itself scroll. */}
      <div
        data-melting={scrolled || undefined}
        style={{ "--melt-at": "12px" } as CSSProperties}
        onScroll={(e) => e.target === e.currentTarget && setScrolled(e.currentTarget.scrollTop > 0)}
        className="relative -mt-12 flex min-h-0 flex-1 flex-col gap-12 overflow-y-auto px-20 pt-16 pb-20 melt-under"
      >
        {children}
      </div>
      {footer && <footer className="flex shrink-0 justify-end gap-8 px-20 pt-12 pb-16">{footer}</footer>}
    </motion.div>
  );
});
