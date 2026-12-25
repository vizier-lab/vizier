import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { motion, useReducedMotion } from "motion/react";
import { cx } from "../../lib/cx";
import { dialogCancel } from "../../lib/dismiss";
import { Presence, scrimMotion, slideOverBottomMotion, useNativeDialog } from "../../lib/Motion";
import { motionDurations, motionEases } from "../../tokens/tokens";

/**
 * What is open inside the box, above the text. It grows upward and follows its content's height.
 * `under`: below the text instead, for a composer whose host is the box and grows downward.
 */
export function ComposerPanel({ children, under, flush }: { children: ReactNode; under?: boolean; /** Under the text and out to the island's edges, over its padding. */ flush?: boolean }) {
  const reduced = useReducedMotion();
  const inner = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState<number | null>(null);
  useLayoutEffect(() => {
    const el = inner.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => setHeight(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const still = { duration: 0 };
  return (
    <motion.div
      // The host reads this part's height, to leave the page behind it where it is.
      data-composer-panel
      initial={{ height: 0, opacity: 0 }}
      animate={{ height: height ?? "auto", opacity: 1 }}
      exit={{ height: 0, opacity: 0, transition: reduced ? still : { duration: motionDurations.base, ease: motionEases.standard } }}
      transition={reduced ? still : { duration: motionDurations.slow, ease: motionEases.arrive }}
      className={cx("overflow-hidden", flush ? "-mx-14 mt-12 -mb-12 rounded-b-md" : under ? "mt-8" : "rounded-t-xl")}
    >
      {/* The island's window is as tall as what it holds, so a share of its height would only cut the list short. */}
      <div ref={inner} className={cx("flex flex-col border-border", under || flush ? "max-h-340 border-t" : "max-h-[min(420px,55vh)] border-b")}>
        {children}
      </div>
    </motion.div>
  );
}

/** The same on a phone: a modal sheet at the foot of the screen. */
export function ComposerSheet({ open, onClose, onEscape, children }: { open: boolean; onClose: () => void; onEscape: () => void; children: ReactNode }) {
  const { ref, onExitComplete } = useNativeDialog(open);
  // Kept through the way out, so the sheet does not empty as it slides.
  const kept = useRef<ReactNode>(null);
  if (open) kept.current = children;
  return (
    <dialog
      ref={ref}
      onCancel={dialogCancel(onEscape)}
      className="fixed inset-0 m-0 h-dvh max-h-none w-full max-w-none overflow-clip bg-transparent p-0 backdrop:bg-transparent"
    >
      <Presence onExitComplete={onExitComplete}>
        {open && <motion.div key="scrim" aria-hidden {...scrimMotion} className="absolute inset-0 bg-ground/60" onClick={onClose} />}
        {open && (
          <motion.div
            key="sheet"
            {...slideOverBottomMotion}
            className="absolute inset-x-0 bottom-0 flex max-h-[75dvh] flex-col rounded-t-2xl border-t border-border-strong bg-surface pb-safe shadow-dialog"
          >
            <span aria-hidden className="mx-auto mt-10 h-5 w-36 shrink-0 rounded-pill bg-border-strong" />
            {kept.current}
          </motion.div>
        )}
      </Presence>
    </dialog>
  );
}
