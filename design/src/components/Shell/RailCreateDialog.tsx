import { useEffect, useRef } from "react";
import { Icon } from "../../icons/Icon";
import { Dialog } from "../Dialog/Dialog";
import type { RailCreateChoice } from "./Rail";

export type RailCreateDialogProps = {
  open: boolean;
  /** The dialog's title, and the "+" tile's own label. */
  label: string;
  choices: RailCreateChoice[];
  onClose: () => void;
};

/**
 * What the rail's "+" offers when there is more than one thing to make (spec 072): a dialog with
 * one row per choice.
 */
export function RailCreateDialog({ open, label, choices, onClose }: RailCreateDialogProps) {
  const first = useRef<HTMLButtonElement>(null);

  // The native dialog takes the focus on its ×; the first choice is what the person came for.
  useEffect(() => {
    if (open) first.current?.focus();
  }, [open]);

  return (
    <Dialog open={open} title={label} confirmLabel="" onConfirm={onClose} onCancel={onClose}>
      <div className="flex flex-col gap-8">
        {choices.map((choice, i) => (
          <button
            key={choice.id}
            ref={i === 0 ? first : undefined}
            type="button"
            onClick={() => {
              onClose();
              choice.onSelect();
            }}
            className="flex items-start gap-10 rounded-lg border border-border px-12 py-10 text-left transition-colors hover:bg-raised"
          >
            <span aria-hidden className="grid size-32 shrink-0 place-items-center rounded-md bg-surface text-muted">
              <Icon name={choice.icon} size={16} />
            </span>
            <span className="flex min-w-0 flex-col gap-2">
              <span className="type-ui-medium text-fg">{choice.label}</span>
              <span className="type-small whitespace-normal text-faint">{choice.hint}</span>
            </span>
          </button>
        ))}
      </div>
    </Dialog>
  );
}
