import { ActionBar } from "../ActionBar/ActionBar";
import { Button } from "../Button/Button";

export type SaveBarProps = {
  /** What saving does, in a sentence: "Saving restarts Talos." Said in place of a second question. */
  message: string;
  onSave: () => void;
  onDiscard: () => void;
  saving?: boolean;
  /** Why the last save was refused. */
  error?: string;
  saveLabel?: string;
  /** "Cancel" on a form that creates something. */
  discardLabel?: string;
  /** Something the form needs is still missing. */
  disabled?: boolean;
  className?: string;
};

/**
 * The foot of a settings page while something is unsaved: what saving will do, Discard and Save,
 * in a box that floats over the form.
 * The page shows it only when there is a change, so its arrival is the "unsaved" signal.
 */
export function SaveBar({ message, onSave, onDiscard, saving, error, saveLabel = "Save", discardLabel = "Discard", disabled, className }: SaveBarProps) {
  return (
    <ActionBar
      role="region"
      aria-label="Unsaved changes"
      className={className}
      start={
        <div aria-live="polite" className="flex min-w-0 flex-col px-12 pt-6 sm:pt-0 sm:pr-4">
          <span className="type-small text-muted">{message}</span>
          {error && (
            <span role="alert" className="type-small text-failed-text">
              {error}
            </span>
          )}
        </div>
      }
      end={
        <>
          <Button onClick={onDiscard} disabled={saving}>
            {discardLabel}
          </Button>
          <Button variant="primary" onClick={onSave} loading={saving} disabled={disabled}>
            {saveLabel}
          </Button>
        </>
      }
    />
  );
}
