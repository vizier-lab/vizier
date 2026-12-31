import { useId, type HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { Icon } from "../../icons/Icon";
import { IconButton } from "../IconButton/IconButton";

export type CommandRunProps = {
  command: string;
  /** Running, ended by itself, or cut off (stopped, or the app closed). */
  state: "running" | "done" | "interrupted";
  exitCode?: number | null;
  /** "1.4s". */
  duration?: string;
  /** Who ran it: "Linus", "You". */
  by?: string;
  output?: string;
  /** Only the end of the output was kept. */
  truncated?: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onStop?: () => void;
} & HTMLAttributes<HTMLDivElement>;

/** One command that ran in a project, with what it printed. */
export function CommandRun({ command, state, exitCode, duration, by, output, truncated, open, onOpenChange, onStop, className, ...rest }: CommandRunProps) {
  const body = useId();
  const failed = state === "done" && !!exitCode;
  const word = state === "running" ? "running" : state === "interrupted" ? "stopped" : `exit ${exitCode ?? "?"}`;
  return (
    <div className={cx("overflow-hidden rounded-lg border border-border", className)} {...rest}>
      <div className="flex items-center bg-surface pr-6">
        <button type="button" aria-expanded={open} aria-controls={open ? body : undefined} onClick={() => onOpenChange(!open)} className="flex min-w-0 flex-1 items-center gap-8 px-10 py-8 text-left">
          <Icon name="chevron-right" size={13} className={cx("shrink-0 text-faint transition-transform", open && "rotate-90")} />
          <span title={command} className="min-w-0 flex-1 truncate type-mono-sm text-fg">
            {command}
          </span>
          {by && <span className="shrink-0 type-mono-xs text-faint">{by}</span>}
          <span className={cx("shrink-0 type-mono-xs", state === "running" ? "text-live-text" : failed ? "text-failed-text" : "text-faint")}>{word}</span>
          {duration && <span className="shrink-0 type-mono-xs text-faint">{duration}</span>}
        </button>
        {state === "running" && onStop && <IconButton variant="ghost" size="sm" icon="square" aria-label="Stop the command" onClick={onStop} />}
      </div>
      {open && (
        <pre id={body} className="m-0 max-h-320 overflow-y-auto px-12 py-10 type-mono-sm whitespace-pre-wrap wrap-anywhere text-soft">
          {truncated && <span className="block text-faint">The start was too long to keep.</span>}
          {output || <span className="text-faint">{state === "running" ? "Nothing printed yet" : "It printed nothing"}</span>}
        </pre>
      )}
    </div>
  );
}
