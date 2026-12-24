import type { ReactNode } from "react";
import type { IconName } from "../../icons/map";
import { ActionBar } from "../ActionBar/ActionBar";
import { Button } from "../Button/Button";
import { ProgressBar } from "../ProgressBar/ProgressBar";

export type StepBarProps = {
  /** What the steps lead to, or what is left: "aria.vz, about 88 MB". */
  message?: ReactNode;
  /** Why the last action was refused. */
  error?: string;
  /** Work under way: a value from 0 to 100, or `null` when how far it is can't be known. */
  progress?: { label: string; value: number | null };
  /** "Cancel" on the first step, "Back" on the others. */
  backLabel?: string;
  onBack: () => void;
  backDisabled?: boolean;
  /** Left out while there is nowhere to go on to. */
  nextLabel?: string;
  nextIcon?: IconName;
  onNext?: () => void;
  nextDisabled?: boolean;
  busy?: boolean;
  className?: string;
};

/**
 * The foot of a page made of steps: where it is going, and the way back and on, in the box that
 * floats over the form. The last step's button does the work, and the box then shows how far it is.
 */
export function StepBar({ message, error, progress, backLabel = "Back", onBack, backDisabled, nextLabel, nextIcon, onNext, nextDisabled, busy, className }: StepBarProps) {
  const says = progress ? progress.label : message;
  return (
    <ActionBar
      role="region"
      aria-label="Steps"
      className={className}
      start={
        (says || error) && (
          <div className="flex min-w-0 flex-col gap-4 px-12 pt-6 sm:pt-0 sm:pr-4">
            <span className="truncate type-small text-muted">{says}</span>
            {progress && <ProgressBar compact label={progress.label} value={progress.value ?? undefined} className="w-full sm:w-200" />}
            {error && (
              <span role="alert" className="type-small text-failed-text">
                {error}
              </span>
            )}
          </div>
        )
      }
      end={
        <>
          <Button onClick={onBack} disabled={backDisabled}>
            {backLabel}
          </Button>
          {nextLabel && (
            <Button variant="primary" icon={nextIcon} onClick={onNext} disabled={nextDisabled} loading={busy}>
              {nextLabel}
            </Button>
          )}
        </>
      }
    />
  );
}
