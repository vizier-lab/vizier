import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { Button } from "../Button";

export type DriverChoice = {
  id: string;
  name: string;
  sigil: ReactNode;
  /** It drives the app now. */
  current: boolean;
  /** What it lacks, one sentence each; empty when it is ready. */
  missing: string[];
  /** The requirements it meets, by label. */
  met: string[];
  /** How many of the app's functions are off under it. */
  functionsOff: number;
};

export type DriverPickerProps = Omit<HTMLAttributes<HTMLDivElement>, "onSelect"> & {
  appName: string;
  /** What the app needs, as short labels. */
  needs: string[];
  choices: DriverChoice[];
  /** The agent whose lacking requirements are open. */
  expanded: string | null;
  onExpand: (id: string | null) => void;
  /** Make this agent the driver. */
  onUse: (id: string) => void;
  /** Go to where this agent is set up. */
  onSetUp: (id: string) => void;
  /** The agent being switched to; every choice waits for it. */
  busy?: string | null;
};

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/**
 * Which agent drives an app, each held against what the app needs. Pressing a ready agent
 * switches to it; one that lacks something opens what it lacks first, where it can be set up or
 * used anyway.
 */
export function DriverPicker({ appName, needs, choices, expanded, onExpand, onUse, onSetUp, busy, className, ...rest }: DriverPickerProps) {
  return (
    <div className={cx("flex flex-col", className)} {...rest}>
      <div className="flex flex-col gap-6 border-b border-border px-16 py-12">
        <span className="type-ui-medium text-fg">Driver</span>
        <p className="m-0 type-small text-muted">
          The agent that runs this app&rsquo;s functions and schedules and answers its chat.
          {needs.length > 0 ? ` ${appName} needs:` : ` ${appName} needs nothing beyond that.`}
        </p>
        {needs.length > 0 && (
          <ul className="m-0 flex list-none flex-wrap gap-6 p-0">
            {needs.map((need) => (
              <li key={need} className="max-w-full truncate rounded-sm border border-border px-8 py-2 type-mono-xs text-muted">
                {need}
              </li>
            ))}
          </ul>
        )}
      </div>

      <ul className="m-0 flex list-none flex-col gap-4 p-8">
        {choices.map((choice) => {
          const ready = choice.missing.length === 0;
          const open = !ready && expanded === choice.id;
          const press = () => {
            if (!ready) onExpand(open ? null : choice.id);
            else if (!choice.current) onUse(choice.id);
          };
          return (
            <li key={choice.id} className={cx("rounded-md", choice.current ? "bg-pressed" : open && "bg-raised")}>
              <button
                type="button"
                aria-current={choice.current || undefined}
                aria-expanded={ready ? undefined : open}
                disabled={!!busy}
                onClick={press}
                className="flex min-h-44 w-full cursor-pointer items-center gap-10 rounded-md px-12 py-6 text-left hover:bg-raised disabled:cursor-default"
              >
                {choice.sigil}
                <span className="flex min-w-0 flex-1 flex-col gap-2">
                  <span className="truncate type-ui-medium text-fg">{choice.name}</span>
                  <span className={cx("type-mono-xs", !ready ? "text-retrying" : choice.current ? "text-live-text" : "text-faint")}>
                    {busy === choice.id
                      ? "switching…"
                      : ready
                        ? choice.current
                          ? "ready · driving now"
                          : "ready"
                        : `missing ${choice.missing.length}${choice.current ? " · driving now" : ""}`}
                  </span>
                </span>
                {!ready && choice.functionsOff > 0 && (
                  <span className="shrink-0 self-end type-mono-xs text-faint">{plural(choice.functionsOff, "function")} off</span>
                )}
                {choice.current && <Icon name="check" size={14} />}
              </button>
              {open && (
                <div className="ml-32 flex flex-col gap-10 pt-2 pr-12 pb-12 pl-10">
                  <ul className="m-0 flex list-none flex-col gap-2 p-0 type-mono-xs text-muted">
                    {choice.missing.map((line) => (
                      <li key={line} className="flex gap-8">
                        <span aria-label="Missing">×</span>
                        <span className="min-w-0 break-words">{line}</span>
                      </li>
                    ))}
                    {choice.met.map((line) => (
                      <li key={line} className="flex gap-8">
                        <span aria-label="Has">✓</span>
                        <span className="min-w-0 break-words">{line}</span>
                      </li>
                    ))}
                  </ul>
                  <div className="flex items-center justify-between gap-8">
                    <button
                      type="button"
                      onClick={() => onSetUp(choice.id)}
                      className="min-w-0 cursor-pointer truncate rounded-sm type-small-medium text-fg underline underline-offset-2"
                    >
                      Set up on {choice.name} →
                    </button>
                    {!choice.current && (
                      <Button variant="primary" size="sm" disabled={!!busy} loading={busy === choice.id} onClick={() => onUse(choice.id)}>
                        Use {choice.name}
                      </Button>
                    )}
                  </div>
                </div>
              )}
            </li>
          );
        })}
      </ul>

      <p className="m-0 border-t border-border px-16 py-12 type-mono-xs text-faint">
        Switching starts a new conversation.
        <br />
        Functions using secrets need approval again.
      </p>
    </div>
  );
}
