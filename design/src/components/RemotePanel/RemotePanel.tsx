import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";
import { Button } from "../Button/Button";
import { IconButton } from "../IconButton/IconButton";

export type RemoteTool = {
  /** "Web browser". */
  label: string;
  /** Other devices can use it; otherwise it stays at this computer. */
  remote: boolean;
};

export type RemotePanelProps = {
  on: boolean;
  /** Turning on, before the server has answered. */
  busy?: boolean;
  tools: RemoteTool[];
  /** Another computer has the conversation: its name. The panel then asks before replacing it. */
  takenBy?: string;
  /** What the person should know first: web access is off, or why turning on failed. */
  notes?: ReactNode[];
  /** The system refused to stay awake, so the note on sleep says what that means. */
  maySleep?: boolean;
  onTurnOn: () => void;
  onTurnOff: () => void;
  /** Replaces the computer named in `takenBy`. */
  onReplace?: () => void;
  onClose: () => void;
} & HTMLAttributes<HTMLDivElement>;

/** What the message box's remote mode button opens: what other devices can use here, and the switch. */
export function RemotePanel({
  on,
  busy,
  tools,
  takenBy,
  notes = [],
  maySleep,
  onTurnOn,
  onTurnOff,
  onReplace,
  onClose,
  className,
  ...rest
}: RemotePanelProps) {
  const title = on ? "Remote mode is on" : "Remote mode";
  return (
    <div
      role="dialog"
      aria-label={title}
      className={cx("flex w-310 max-w-full flex-col gap-10 rounded-xl border border-border-strong surface-float p-14 shadow-dialog", className)}
      {...rest}
    >
      <div className="-my-4 -mr-6 flex items-center justify-between gap-8">
        <h2 className="m-0 type-ui-strong text-fg">{title}</h2>
        <IconButton variant="ghost" size="sm" icon="close" aria-label="Close" onClick={onClose} />
      </div>
      <p className="m-0 type-small-para text-muted">Continue this chat on another device, using the tools on this computer.</p>
      {tools.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-6 p-0">
          {tools.map((tool) => (
            <li key={tool.label} className="flex items-baseline justify-between gap-12 type-ui">
              <span className={tool.remote ? "text-fg" : "text-faint"}>{tool.label}</span>
              <span className={cx("type-small", tool.remote ? "text-muted" : "text-faint")}>
                {tool.remote ? "Available" : "Only at this computer"}
              </span>
            </li>
          ))}
        </ul>
      )}
      {notes.map((note, i) => (
        <p key={i} role="status" className="m-0 border-t border-border pt-10 type-small-para text-soft">
          {note}
        </p>
      ))}
      {takenBy ? (
        <>
          <p role="status" className="m-0 border-t border-border pt-10 type-small-para text-soft">
            Remote mode is on for this chat on {takenBy}. Using this computer turns it off there.
          </p>
          <div className="flex justify-end gap-8">
            <Button onClick={onClose}>Cancel</Button>
            <Button variant="primary" loading={busy} onClick={onReplace}>
              Use this computer
            </Button>
          </div>
        </>
      ) : (
        <>
          <p className="m-0 type-small-para text-faint">
            {maySleep
              ? "This computer may go to sleep, which disconnects it. So does closing the lid or quitting Vizier."
              : "This computer stays awake while remote mode is on. Closing the lid or quitting Vizier disconnects it."}
          </p>
          <div className="flex justify-end">
            {on ? (
              <Button onClick={onTurnOff}>Turn off</Button>
            ) : (
              <Button variant="primary" loading={busy} onClick={onTurnOn}>
                Turn on
              </Button>
            )}
          </div>
        </>
      )}
    </div>
  );
}
