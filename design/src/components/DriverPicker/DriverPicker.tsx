import type { HTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type DriverChoice = {
  id: string;
  name: string;
  sigil: ReactNode;
  /** It drives the app now. */
  current: boolean;
};

export type DriverPickerProps = Omit<HTMLAttributes<HTMLDivElement>, "onSelect"> & {
  choices: DriverChoice[];
  /** Make this agent the driver. */
  onUse: (id: string) => void;
  /** The agent being switched to; every choice waits for it. */
  busy?: string | null;
};

/** Which agent drives an app. Pressing one switches to it. */
export function DriverPicker({ choices, onUse, busy, className, ...rest }: DriverPickerProps) {
  return (
    <div className={cx("flex flex-col", className)} {...rest}>
      <div className="flex flex-col gap-6 border-b border-border px-16 py-12">
        <span className="type-ui-medium text-fg">Driver</span>
        <p className="m-0 type-small text-muted">The agent that answers this app&rsquo;s chat and changes it.</p>
      </div>

      <ul className="m-0 flex list-none flex-col gap-4 p-8">
        {choices.map((choice) => (
          <li key={choice.id} className={cx("rounded-md", choice.current && "bg-pressed")}>
            <button
              type="button"
              aria-current={choice.current || undefined}
              disabled={!!busy}
              onClick={() => {
                if (!choice.current) onUse(choice.id);
              }}
              className="flex min-h-44 w-full cursor-pointer items-center gap-10 rounded-md px-12 py-6 text-left hover:bg-raised disabled:cursor-default"
            >
              {choice.sigil}
              <span className="flex min-w-0 flex-1 flex-col gap-2">
                <span className="truncate type-ui-medium text-fg">{choice.name}</span>
                {(busy === choice.id || choice.current) && (
                  <span className={cx("type-mono-xs", choice.current ? "text-live-text" : "text-faint")}>
                    {busy === choice.id ? "switching…" : "driving now"}
                  </span>
                )}
              </span>
              {choice.current && <Icon name="check" size={14} />}
            </button>
          </li>
        ))}
      </ul>

      <p className="m-0 border-t border-border px-16 py-12 type-mono-xs text-faint">Switching opens that agent&rsquo;s own conversation.</p>
    </div>
  );
}
