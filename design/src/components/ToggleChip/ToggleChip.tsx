import type { ButtonHTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type ToggleChipProps = {
  label: ReactNode;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onChange">;

/**
 * A key that stays down while it is on (X15), for a row of short on/off choices with nothing to
 * explain. A choice that needs a note or settings is an AbilityRow; a single setting is a SwitchRow.
 */
export function ToggleChip({ label, checked, onCheckedChange, onClick, className, type = "button", ...rest }: ToggleChipProps) {
  return (
    <button
      type={type}
      aria-pressed={checked}
      onClick={(e) => {
        onClick?.(e);
        if (!e.defaultPrevented) onCheckedChange(!checked);
      }}
      className={cx(
        "inline-flex h-32 items-center gap-8 rounded-md border border-border-strong px-10 type-ui-medium text-fg transition-colors disabled:opacity-40 pointer-coarse:h-44",
        checked ? "translate-y-1 well shadow-well" : "key shadow-key enabled:hover:bg-raised",
        className,
      )}
      {...rest}
    >
      <span aria-hidden className={cx("size-6 rounded-pill transition-colors", checked ? "bg-ink" : "bg-unlit")} />
      {label}
    </button>
  );
}
