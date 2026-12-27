import { useCallback, useEffect, useRef, useState } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { Menu } from "../Menu/Menu";

export type Choice<T extends string> = {
  value: T;
  label: string;
  /** What choosing it means, under its name. */
  hint?: string;
};

export type ChoicePickProps<T extends string> = {
  /** Names the button and its menu: "Availability of Shell". */
  label: string;
  value: T;
  options: Choice<T>[];
  onChange: (value: T) => void;
  /** `strong` for a choice that binds people, `quiet` for one that turns it off. */
  tone?: "strong" | "quiet";
  /** A change is being saved: the button waits. */
  busy?: boolean;
  disabled?: boolean;
  className?: string;
};

/** One of a few ways a thing can be, at the end of its row: the current one, and a menu that says what each means. */
export function ChoicePick<T extends string>({ label, value, options, onChange, tone, busy, disabled, className }: ChoicePickProps<T>) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const close = useCallback(() => setOpen(false), []);
  useDismiss(open, close, popup, anchor);

  useEffect(() => {
    if (!open) return;
    // The popup is hidden until it has been placed, and a hidden item can't take the focus.
    const frame = requestAnimationFrame(() => popup.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
    return () => cancelAnimationFrame(frame);
  }, [open]);

  const current = options.find((o) => o.value === value)?.label ?? value;
  return (
    <span className={cx("inline-flex shrink-0", className)}>
      <button
        ref={anchor}
        type="button"
        aria-label={`${label}: ${current}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-busy={busy || undefined}
        disabled={disabled || busy}
        onClick={() => setOpen(!open)}
        className={cx(
          "relative inline-flex h-29 items-center gap-6 rounded-md border border-border-strong pr-8 pl-10 whitespace-nowrap transition-colors after:absolute after:-inset-y-8 after:inset-x-0 enabled:hover:border-border-hover disabled:opacity-40",
          tone === "strong" ? "type-ui-strong text-fg" : tone === "quiet" ? "type-ui text-muted" : "type-ui text-fg",
        )}
      >
        {current}
        <Icon name="chevron-down" size={13} className="text-muted" />
      </button>
      {open && (
        <Floating ref={popup} anchor={anchor} align="end">
          <Menu
            aria-label={label}
            className="w-280"
            onKeyDown={(e) => {
              if (e.key === "Tab") return close();
              if (e.key !== "Escape") return;
              // Inside a dialog, Escape closes this menu and leaves the dialog open.
              e.preventDefault();
              e.stopPropagation();
              close();
              anchor.current?.focus();
            }}
          >
            {options.map((o) => (
              <button
                key={o.value}
                type="button"
                role="menuitemradio"
                aria-checked={o.value === value}
                onClick={() => {
                  close();
                  anchor.current?.focus();
                  if (o.value !== value) onChange(o.value);
                }}
                className="flex w-full items-start gap-10 rounded-sm px-8 py-6 text-left transition-colors hover:bg-raised active:bg-pressed"
              >
                <span className="flex min-w-0 flex-1 flex-col gap-2">
                  <span className={cx("text-fg", o.value === value ? "type-ui-strong" : "type-ui")}>{o.label}</span>
                  {o.hint && <span className="type-small text-muted">{o.hint}</span>}
                </span>
                {o.value === value && <Icon name="check" size={14} className="mt-2" />}
              </button>
            ))}
          </Menu>
        </Floating>
      )}
    </span>
  );
}
