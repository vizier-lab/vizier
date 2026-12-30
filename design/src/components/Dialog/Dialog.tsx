import { useId, useState, type HTMLAttributes, type ReactNode } from "react";
import { motion } from "motion/react";
import { cx } from "../../lib/cx";
import { dialogCancel, useBackdropDismiss } from "../../lib/dismiss";
import { Presence, dialogMotion, scrimMotion, useNativeDialog } from "../../lib/Motion";
import { Button } from "../Button/Button";
import { IconButton } from "../IconButton/IconButton";
import { TextField } from "../TextField/TextField";

export type DialogPanelProps = {
  title: ReactNode;
  /** The consequence, in a sentence or two. */
  message?: ReactNode;
  /** Default: a primary confirm. Danger: a destructive confirm. */
  tone?: "default" | "danger";
  /** Asks the person to type this word before the confirm enables. */
  confirmWord?: string;
  /** Empty: a content dialog whose children carry their own buttons, so no actions row. */
  confirmLabel: ReactNode;
  confirmIcon?: React.ComponentProps<typeof Button>["icon"];
  /** The confirm can't be used yet (a name still empty, facts still loading). */
  confirmDisabled?: boolean;
  /** The confirmed work is running: the confirm shows the dot loader and blocks a second press. */
  confirmLoading?: boolean;
  cancelLabel?: ReactNode;
  onConfirm: () => void;
  onCancel: () => void;
  /** form: room for one column of fields. Large: a wider panel for long forms and previews. */
  size?: "md" | "form" | "lg";
  /** Content dialogs put their body here. */
  children?: ReactNode;
  titleId?: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "title">;

/** The dialog surface, without the modal behaviour. */
export function DialogPanel({
  title,
  message,
  tone = "default",
  confirmWord,
  confirmLabel,
  confirmIcon,
  confirmDisabled,
  confirmLoading,
  cancelLabel = "Cancel",
  onConfirm,
  onCancel,
  size = "md",
  children,
  titleId,
  className,
  ...rest
}: DialogPanelProps) {
  const [typed, setTyped] = useState("");
  const ready = !confirmWord || typed === confirmWord;
  return (
    <div
      className={cx(
        "flex flex-col gap-16 rounded-xl border border-border-strong surface-float px-24 py-20 shadow-dialog",
        { md: "w-440", form: "w-520", lg: "w-760" }[size],
        "max-w-full",
        className,
      )}
      {...rest}
    >
      <div className="-mr-8 flex items-start justify-between gap-12">
        <h2 id={titleId} className="type-heading text-fg">
          {title}
        </h2>
        {/* Every dialog can be closed from its corner, whatever its body holds. */}
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={onCancel} />
      </div>
      {message && <div className="type-ui-para text-muted">{message}</div>}
      {children}
      {confirmWord && (
        <TextField
          label={
            <>
              Type <span className="type-code">{confirmWord}</span> to confirm
            </>
          }
          mono
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
          autoComplete="off"
          spellCheck={false}
        />
      )}
      {confirmLabel && (
        <div className="flex justify-end gap-10 pt-4">
          <Button onClick={onCancel}>{cancelLabel}</Button>
          <Button
            variant={tone === "danger" ? "destructive" : "primary"}
            icon={confirmIcon}
            loading={confirmLoading}
            disabled={!ready || confirmDisabled}
            onClick={onConfirm}
          >
            {confirmLabel}
          </Button>
        </div>
      )}
    </div>
  );
}

export type DialogProps = DialogPanelProps & { open: boolean };

/**
 * A modal confirmation over a 60% ground scrim. Native `<dialog>`:
 * focus moves in, Tab stays inside, Esc cancels. The scrim and panel settle
 * in and animate out before the dialog closes.
 */
export function Dialog({ open, onCancel, ...panel }: DialogProps) {
  const titleId = useId();
  const { ref, onExitComplete } = useNativeDialog(open);
  const backdrop = useBackdropDismiss(onCancel);
  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onCancel={dialogCancel(onCancel)}
      // A native dialog is sized fit-content by the browser, so it needs its
      // own size: the scrim and panel inside are absolute, and would
      // otherwise give it nothing to size to.
      className="fixed inset-0 h-dvh w-full m-0 max-h-none max-w-none bg-transparent p-0 backdrop:bg-transparent"
    >
      <Presence onExitComplete={onExitComplete}>
        {open && <motion.div key="scrim" aria-hidden {...scrimMotion} className="absolute inset-0 bg-ground/60" />}
        {open && (
          // A press on the ground around the panel dismisses it, as Escape does.
          <motion.div key="panel" {...dialogMotion} {...backdrop} className="absolute inset-0 flex overflow-y-auto p-20">
            <DialogPanel {...panel} titleId={titleId} onCancel={onCancel} className="m-auto" />
          </motion.div>
        )}
      </Presence>
    </dialog>
  );
}

/**
 * The modal shell alone: a native `<dialog>` with the ground scrim, holding whatever you give it
 * (a file preview). Esc, an outside click and the scrim's cancel call `onClose`.
 *
 * `fill` gives the content nearly the whole window, with a margin to press outside on, and all of
 * it on a phone; `fill="window"` gives it the whole window everywhere, so nothing is outside it.
 * Otherwise the panel is the size of its content; with `sheet` it is as wide as a phone and at its foot.
 */
export function Modal({ open, onClose, label, fill, sheet, children }: { open: boolean; onClose: () => void; label: string; fill?: boolean | "window"; sheet?: boolean; children: ReactNode }) {
  const { ref, onExitComplete } = useNativeDialog(open);
  const backdrop = useBackdropDismiss(onClose);
  return (
    <dialog
      ref={ref}
      aria-label={label}
      onCancel={dialogCancel(onClose)}
      // A native dialog is sized fit-content by the browser, so it needs its
      // own size: the scrim and panel inside are absolute, and would
      // otherwise give it nothing to size to.
      className="fixed inset-0 h-dvh w-full m-0 max-h-none max-w-none bg-transparent p-0 backdrop:bg-transparent"
    >
      <Presence onExitComplete={onExitComplete}>
        {open && <motion.div key="scrim" aria-hidden {...scrimMotion} className="absolute inset-0 bg-ground/60" />}
        {open && (
          <motion.div
            key="panel"
            {...dialogMotion}
            className={cx("absolute inset-0 flex", fill === "window" ? undefined : fill ? "sm:p-24" : cx("overflow-y-auto p-20", sheet && "max-[619px]:p-0"))}
            {...backdrop}
          >
            {fill === "window" ? (
              <div className="size-full overflow-hidden bg-panel pt-safe pb-safe">{children}</div>
            ) : fill ? (
              <div className="size-full overflow-hidden border-border-strong bg-panel pt-safe pb-safe shadow-dialog sm:rounded-xl sm:border sm:pt-0 sm:pb-0">{children}</div>
            ) : (
              <div className={cx("m-auto max-h-[92vh] max-w-[94vw] overflow-visible", sheet && "max-[619px]:mb-0 max-[619px]:w-full max-[619px]:max-w-none")}>{children}</div>
            )}
          </motion.div>
        )}
      </Presence>
    </dialog>
  );
}
