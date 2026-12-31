import type { ButtonHTMLAttributes } from "react";
import { motion } from "motion/react";
import { cx } from "../../lib/cx";
import { motionSprings } from "../../tokens/tokens";

export type SwitchProps = {
  checked: boolean;
  onCheckedChange?: (checked: boolean) => void;
  /** Required unless a visible `<label>` points at it. */
  "aria-label"?: string;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onChange">;

/** An on/off switch that applies immediately. */
export function Switch({ checked, onCheckedChange, onClick, className, type = "button", ...rest }: SwitchProps) {
  return (
    <button
      type={type}
      role="switch"
      aria-checked={checked}
      onClick={(e) => {
        onClick?.(e);
        if (!e.defaultPrevented) onCheckedChange?.(!checked);
      }}
      className={cx(
        "inline-flex h-20 w-38 shrink-0 items-center rounded-sm border p-2 transition-colors disabled:opacity-40",
        checked ? "border-ink bg-ink enabled:hover:bg-ink-hover enabled:active:bg-ink-pressed" : "border-border-strong well shadow-well enabled:hover:border-border-hover",
        className,
      )}
      {...rest}
    >
      {/* The thumb travels the track's inner width (38 - 2*1 - 2*2 - 16) and springs to rest. */}
      <motion.span
        aria-hidden
        className={cx("h-14 w-16 rounded-xs transition-colors", checked ? "bg-ground" : "key shadow-key ring-1 ring-border-hover")}
        animate={{ x: checked ? 16 : 0 }}
        transition={motionSprings.crisp}
      />
    </button>
  );
}
