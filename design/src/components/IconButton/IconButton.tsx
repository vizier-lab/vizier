import type { ButtonHTMLAttributes } from "react";
import { motion, type HTMLMotionProps } from "motion/react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { motionSprings } from "../../tokens/tokens";

export type IconButtonProps = {
  icon: IconName;
  /** Required: an icon-only control needs a name. */
  "aria-label": string;
  variant?: "secondary" | "ghost";
  /** lg 44 (the phone top bar: a thumb's target), md 34 (toolbars), sm 26 (close × in panels). */
  size?: "sm" | "md" | "lg";
  /** The icon's size, when the box's own is too small for it (a page title's 18px icons). */
  iconSize?: number;
  /** A toggle that is on. Sets aria-pressed. */
  selected?: boolean;
  /** A count badge in the corner, e.g. unread notifications. Hidden at zero, capped at 99+. */
  count?: number;
  /** A separate live dot, e.g. an agent setting up. Not part of the count. */
  busy?: boolean;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">;

const VARIANTS = {
  secondary: {
    base: "key border border-border-strong text-fg shadow-key enabled:hover:bg-raised enabled:active:bg-pressed enabled:active:translate-y-1 enabled:active:shadow-none",
    selected: "border border-border-strong well text-fg shadow-well",
  },
  ghost: {
    base: "text-muted enabled:hover:bg-raised enabled:hover:text-fg enabled:active:bg-pressed enabled:active:text-fg",
    selected: "bg-select text-on-select",
  },
};

const SIZES = {
  sm: { box: "size-26 rounded-sm", icon: 13 },
  md: { box: "size-34 rounded-md", icon: 15 },
  lg: { box: "size-44 rounded-lg", icon: 18 },
};

/** An icon-only button. Group them with `IconButtonGroup`. */
export function IconButton({
  icon,
  variant = "secondary",
  size = "md",
  iconSize,
  selected,
  count,
  busy,
  type = "button",
  className,
  ...rest
}: IconButtonProps) {
  const v = VARIANTS[variant];
  const unread = count != null && count > 0 ? count : 0;
  return (
    <motion.button
      type={type}
      aria-pressed={selected}
      whileTap={variant === "ghost" ? { scale: 0.94 } : undefined}
      transition={motionSprings.crisp}
      className={cx(
        "relative inline-flex shrink-0 items-center justify-center transition-colors disabled:opacity-40",
        SIZES[size].box,
        // Whole on their own: the base hover would draw the grey raised step over the selection.
        selected ? v.selected : v.base,
        className,
      )}
      {...(rest as HTMLMotionProps<"button">)}
    >
      <Icon name={icon} size={iconSize ?? SIZES[size].icon} />
      {/* Visual only: the caller's aria-label carries the count and busy state in words. */}
      {unread > 0 && (
        <span
          aria-hidden
          // The ring is the ground colour, so the badge reads on a bare (ghost) icon as well as a framed one.
          className="absolute -top-1 -right-1 flex h-17 min-w-17 items-center justify-center rounded-pill bg-live px-4 type-mono-xs text-ground ring-2 ring-ground"
        >
          {unread > 99 ? "99+" : unread}
        </span>
      )}
      {busy && (
        <span
          aria-hidden
          className="absolute -right-1 -bottom-1 size-7 rounded-pill bg-live animate-dot-wave motion-reduce:animate-none"
        />
      )}
    </motion.button>
  );
}

export type IconButtonGroupProps = {
  "aria-label": string;
  orientation?: "vertical" | "horizontal";
  children: React.ReactNode;
} & React.HTMLAttributes<HTMLDivElement>;

/** Joined icon buttons, e.g. the memory graph's zoom in / zoom out / fit. */
export function IconButtonGroup({ orientation = "vertical", className, ...rest }: IconButtonGroupProps) {
  return (
    <div
      role="group"
      className={cx(
        "inline-flex overflow-hidden rounded-md border border-border-strong bg-surface",
        orientation === "vertical" ? "flex-col divide-y divide-border" : "divide-x divide-border",
        "[&>button]:rounded-none [&>button]:border-0 [&>button]:shadow-none",
        className,
      )}
      {...rest}
    />
  );
}
