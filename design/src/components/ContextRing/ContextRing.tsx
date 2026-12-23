import type { ButtonHTMLAttributes, HTMLAttributes } from "react";
import { motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";
import { Tooltip } from "../Tooltip/Tooltip";

export type ContextRingProps = {
  /** Tokens in the conversation's context now. */
  used: number;
  /** The model's context window. */
  window: number;
  /** "claude-sonnet-5-5 · checkpoints automatically". */
  detail?: string;
} & HTMLAttributes<HTMLSpanElement>;

const compact = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)}k` : String(n));
const share = (used: number, window: number) => (window > 0 ? Math.min(1, used / window) : 0);

function Ring({ used, window, warn }: { used: number; window: number; warn?: boolean }) {
  const r = 7;
  const c = 2 * Math.PI * r;
  return (
    <svg viewBox="0 0 18 18" width={18} height={18} aria-hidden className="shrink-0 -rotate-90">
      <circle cx="9" cy="9" r={r} fill="none" strokeWidth="2.5" className={warn ? "stroke-retrying" : "stroke-border-strong"} />
      {/* The arc is drawn full-circle and uncovered by its offset, so it sweeps on. */}
      {!warn && (
        <motion.circle
          cx="9"
          cy="9"
          r={r}
          fill="none"
          strokeWidth="2.5"
          strokeDasharray={c}
          initial={{ strokeDashoffset: c }}
          animate={{ strokeDashoffset: c * (1 - share(used, window)) }}
          transition={{ duration: motionDurations.slow, ease: motionEases.arrive }}
          className="stroke-fg"
        />
      )}
    </svg>
  );
}

/**
 * How full the model's context is (X36): a small ring in the composer's
 * tool row, in the foreground colour only. Hover or focus shows the exact numbers.
 */
export function ContextRing({ used, window, detail, className, ...rest }: ContextRingProps) {
  const label = `${compact(used)} of ${compact(window)} tokens`;
  return (
    <Tooltip label={label} detail={detail} side="top">
      <span
        role="meter"
        tabIndex={0}
        aria-label="Context used"
        aria-valuemin={0}
        aria-valuemax={window}
        aria-valuenow={used}
        aria-valuetext={label}
        className={cx("inline-flex size-18 shrink-0 rounded-pill", className)}
        {...rest}
      >
        <Ring used={used} window={window} />
      </span>
    </Tooltip>
  );
}

export type ContextButtonProps = {
  /** The model in use, named in the tooltip: the button itself shows only the ring. */
  model: string;
  /** Left out until it is known, as for a model just chosen: the ring is empty. */
  context?: { used: number; window: number };
  /** The chosen model can't be used any more: the ring turns amber. */
  unavailable?: boolean;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children">;

/** The context ring as the button that opens the model picker (a `Picker`'s trigger). */
export function ContextButton({ model, context, unavailable, className, "aria-label": name, ...rest }: ContextButtonProps) {
  const used = context && `${compact(context.used)} of ${compact(context.window)} tokens used`;
  const state = unavailable ? "Unavailable. Choose another model" : used;
  return (
    <Tooltip label={model} detail={state} side="top" quiet={rest["aria-expanded"] === true}>
      <button
        type="button"
        aria-label={[name ?? `Model: ${model}`, state].filter(Boolean).join(". ")}
        className={cx(
          "flex h-34 shrink-0 items-center gap-6 rounded-md px-8 text-muted hover:bg-raised hover:text-fg aria-expanded:bg-raised aria-expanded:text-fg max-lg:h-44",
          className,
        )}
        {...rest}
      >
        <Ring used={context?.used ?? 0} window={context?.window ?? 0} warn={unavailable} />
        <Icon name="chevron-down" size={12} />
      </button>
    </Tooltip>
  );
}

/** The context in words and as a thin bar: the top of the model picker. */
export function ContextMeter({ used, window, className, ...rest }: { used: number; window: number } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cx("flex flex-col gap-8 px-14 pt-12 pb-12", className)} {...rest}>
      <div className="flex items-baseline justify-between gap-12">
        <span className="type-ui text-fg">Context</span>
        <span className="type-small text-faint tabular-nums">
          {compact(used)} of {compact(window)}
        </span>
      </div>
      <span aria-hidden className="h-4 overflow-hidden rounded-pill bg-raised">
        <span className="block h-full rounded-pill bg-fg" style={{ width: `${share(used, window) * 100}%` }} />
      </span>
    </div>
  );
}
