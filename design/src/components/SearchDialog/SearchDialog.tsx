import type { ReactNode } from "react";
import { motion } from "motion/react";
import { dialogCancel, useBackdropDismiss } from "../../lib/dismiss";
import { Presence, dialogMotion, scrimMotion, useNativeDialog } from "../../lib/Motion";

export type SearchDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Names the dialog for assistive tech. */
  label: string;
  /** A phone: the whole screen instead of a box. Its Cancel is the caller's, beside the field. */
  sheet?: boolean;
  /** A `Picker` with `fill`. */
  children: ReactNode;
};

/**
 * The box search opens in: near the top over a scrim, or the whole screen on a phone. A native
 * `<dialog>`, so focus stays inside; Escape and a press outside close it.
 */
export function SearchDialog({ open, onOpenChange, label, sheet, children }: SearchDialogProps) {
  const { ref, onExitComplete } = useNativeDialog(open);
  const close = () => onOpenChange(false);
  const backdrop = useBackdropDismiss(close);
  return (
    <dialog
      ref={ref}
      aria-label={label}
      onCancel={dialogCancel(close)}
      className="fixed inset-0 h-dvh w-full m-0 max-h-none max-w-none bg-transparent p-0 backdrop:bg-transparent"
    >
      <Presence onExitComplete={onExitComplete}>
        {open && <motion.div key="scrim" aria-hidden {...scrimMotion} className="absolute inset-0 bg-ground/60" />}
        {open &&
          (sheet ? (
            <motion.div key="panel" {...dialogMotion} className="absolute inset-0 flex flex-col overflow-hidden bg-panel pt-safe pb-safe">
              {children}
            </motion.div>
          ) : (
            <motion.div key="panel" {...dialogMotion} {...backdrop} className="absolute inset-0 flex items-start justify-center px-20 pt-48 pb-20">
              <div className="flex max-h-full w-full max-w-600 flex-col overflow-hidden rounded-xl border border-border-strong surface-float shadow-dialog">
                {children}
              </div>
            </motion.div>
          ))}
      </Presence>
    </dialog>
  );
}
