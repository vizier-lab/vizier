import { useId } from "react";
import { cx } from "../../lib/cx";
import type { Choice } from "../ChoicePick/ChoicePick";

export type ChoiceListProps<T extends string> = {
  /** Names the group for assistive tech: "Availability". */
  label: string;
  value: T;
  options: Choice<T>[];
  onChange: (value: T) => void;
  disabled?: boolean;
  className?: string;
};

/** One of a few ways a thing can be, all shown with what each means. For a row's end, use `ChoicePick`. */
export function ChoiceList<T extends string>({ label, value, options, onChange, disabled, className }: ChoiceListProps<T>) {
  const name = useId();
  return (
    <div role="radiogroup" aria-label={label} className={cx("flex flex-col", className)}>
      {options.map((o) => (
        <label
          key={o.value}
          className={cx(
            "flex items-start gap-12 rounded-md px-10 py-8 transition-colors has-focus-visible:outline-2 has-focus-visible:outline-live",
            disabled ? "opacity-40" : "hover:bg-surface",
          )}
        >
          <span className="relative mt-2 inline-flex size-16 shrink-0">
            <input
              type="radio"
              name={name}
              value={o.value}
              checked={o.value === value}
              disabled={disabled}
              aria-describedby={o.hint ? `${name}-${o.value}` : undefined}
              aria-label={o.label}
              onChange={() => onChange(o.value)}
              className="peer size-16 appearance-none rounded-pill border border-border-strong outline-none checked:border-ink enabled:hover:border-border-hover"
            />
            <span aria-hidden className="pointer-events-none absolute top-4 left-4 hidden size-8 rounded-pill bg-ink peer-checked:block" />
          </span>
          <span className="flex min-w-0 flex-col gap-2">
            <span className="type-ui-medium text-fg">{o.label}</span>
            {o.hint && (
              <span id={`${name}-${o.value}`} className="type-small text-muted">
                {o.hint}
              </span>
            )}
          </span>
        </label>
      ))}
    </div>
  );
}
