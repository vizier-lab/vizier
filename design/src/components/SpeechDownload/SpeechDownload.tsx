import { useId, type ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { IconButton } from "../IconButton/IconButton";
import { ProgressBar } from "../ProgressBar/ProgressBar";

type Action = { label: string; onClick: () => void };

export type SpeechPanelProps = {
  /** "Download Ada's speech models?", or why speech can't work here. */
  title: string;
  children: ReactNode;
  /** The models that are missing: what each is for, its name and its size. */
  models?: { use: string; name: string; size: string }[];
  /** The one thing to do about it. */
  action?: Action;
  /** Beside the action: "Not now". */
  decline?: Action;
  onClose: () => void;
  /** In the companion island, which has padding of its own. */
  bare?: boolean;
  className?: string;
};

/** What the message box opens when an agent's speech needs something of the person: a question, or a reason. */
export function SpeechPanel({ title, children, models, action, decline, onClose, bare, className }: SpeechPanelProps) {
  const id = useId();
  return (
    <div role="dialog" aria-labelledby={id} className={cx("flex min-h-0 flex-col", bare ? "px-14 py-12" : "p-14", className)}>
      <div className="flex shrink-0 items-start gap-8">
        <h2 id={id} className="min-w-0 flex-1 pt-4 type-heading text-fg">
          {title}
        </h2>
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" className={cx(!bare && "max-lg:-mt-8 max-lg:-mr-8 max-lg:size-44")} onClick={onClose} />
      </div>
      {/* In a short window only this part scrolls: the buttons always stay in sight. */}
      <div className="flex min-h-0 flex-col overflow-y-auto">
        <p className="max-w-[58ch] pt-4 type-small-para text-muted">{children}</p>
        {models && (
          <ul className="flex flex-col pt-10">
            {models.map((model) => (
              <li key={model.use} className="flex min-h-30 items-center gap-12">
                <span className="shrink-0 type-ui-medium text-fg">{model.use}</span>
                <span className="min-w-0 truncate type-code text-muted">{model.name}</span>
                <span className="ml-auto shrink-0 type-small text-faint">{model.size}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
      {(action || decline) && (
        <div className={cx("flex shrink-0 flex-wrap gap-8 pt-14", !bare && "max-lg:[&_button]:h-44")}>
          {action && (
            <Button variant={decline ? "primary" : "secondary"} onClick={action.onClick}>
              {action.label}
            </Button>
          )}
          {decline && (
            <Button variant="secondary" onClick={decline.onClick}>
              {decline.label}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

export type SpeechRowProps = {
  /** "Downloading", "Ready to talk", "Download failed". */
  label: string;
  /** How far the download is: 0 to 100, with the amount in words, "342 of 815 MB". */
  progress?: { value: number; amount: string };
  failed?: boolean;
  /** Under the row: why it failed. */
  note?: ReactNode;
  action?: Action;
  /** The ×: "Cancel download", "Dismiss". */
  close: Action;
  className?: string;
};

/** A download and its end, as a row in the message box above the text, where a call's row is. */
export function SpeechRow({ label, progress, failed, note, action, close, className }: SpeechRowProps) {
  return (
    <div className={cx("flex flex-col gap-2", className)}>
      <div className="flex min-h-28 items-center gap-10">
        <span role={failed ? "alert" : "status"} className={cx("shrink-0 type-ui-medium whitespace-nowrap", failed ? "text-failed-text" : "text-fg")}>
          {label}
        </span>
        {progress ? (
          <>
            <ProgressBar compact label={label} value={progress.value} className="min-w-30 flex-1" />
            <span className="shrink-0 type-mono-sm-medium whitespace-nowrap tabular-nums text-muted">{progress.amount}</span>
          </>
        ) : (
          <span className="flex-1" />
        )}
        {action && (
          <Button size="sm" variant="secondary" onClick={action.onClick}>
            {action.label}
          </Button>
        )}
        <IconButton variant="ghost" size="sm" icon="close" aria-label={close.label} title={close.label} className="pointer-coarse:size-44" onClick={close.onClick} />
      </div>
      {note && <p className="type-small text-muted">{note}</p>}
    </div>
  );
}
