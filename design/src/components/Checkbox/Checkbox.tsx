import type { InputHTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type CheckboxProps = {
  /** Visible label; without one, pass aria-label. */
  label?: ReactNode;
} & Omit<InputHTMLAttributes<HTMLInputElement>, "type">;

/** The box alone, for a row that is itself the checkbox. */
export function CheckMark({ checked, dimmed, className }: { checked: boolean; dimmed?: boolean; className?: string }) {
  return (
    <span
      aria-hidden
      className={cx(
        "inline-flex size-16 shrink-0 items-center justify-center rounded-xs border",
        checked ? "border-ink bg-ink text-ground" : "border-border-strong well shadow-well",
        dimmed && "opacity-60",
        className,
      )}
    >
      {checked && <Icon name="check" size={12} />}
    </span>
  );
}

/** A checkbox, for choices saved with a button. */
export function Checkbox({ label, className, disabled, ...rest }: CheckboxProps) {
  const box = (
    <span className="relative inline-flex size-16 shrink-0">
      <input
        type="checkbox"
        disabled={disabled}
        className={cx(
          "peer size-16 appearance-none rounded-xs border border-border-strong well shadow-well",
          "enabled:hover:border-border-hover checked:border-ink checked:bg-ink checked:shadow-none enabled:checked:hover:bg-ink-hover",
          "disabled:opacity-40",
          !label && className,
        )}
        {...rest}
      />
      <Icon
        name="check"
        size={12}
        tone="inverse"
        className="pointer-events-none absolute top-2 left-2 hidden peer-checked:block peer-checked:animate-pop-in motion-reduce:animate-none peer-disabled:opacity-40"
      />
    </span>
  );
  if (!label) return box;
  return (
    <label className={cx("inline-flex items-center gap-8 type-ui text-fg", disabled && "opacity-40", className)}>
      {box}
      {label}
    </label>
  );
}
