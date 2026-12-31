import { useId, type ReactNode } from "react";
import { cx } from "../../lib/cx";

/** Label, control and helper, shared by TextField and Textarea. */
export function useFieldIds(id?: string) {
  const auto = useId();
  const base = id ?? auto;
  return { input: base, helper: `${base}-helper` };
}

export function FieldFrame({
  label,
  helper,
  invalid,
  ids,
  className,
  children,
}: {
  label?: ReactNode;
  helper?: ReactNode;
  invalid?: boolean;
  ids: { input: string; helper: string };
  className?: string;
  children: ReactNode;
}) {
  return (
    <div className={cx("flex flex-col gap-6", className)}>
      {label && (
        <label htmlFor={ids.input} className="type-ui-medium text-soft">
          {label}
        </label>
      )}
      {children}
      {helper && (
        <p id={ids.helper} className={cx("type-small", invalid ? "text-failed-text" : "text-faint")}>
          {helper}
        </p>
      )}
    </div>
  );
}

/**
 * The box around a text control: a well sunk into the page, with emerald focus, error, disabled and
 * read-only looks. `flat` keeps an outlined page for large editors, where a well would read as a hole.
 */
export function fieldBox({ invalid, disabled, readOnly, flat }: { invalid?: boolean; disabled?: boolean; readOnly?: boolean; flat?: boolean }) {
  return cx(
    "flex w-full items-center rounded-md border transition-colors",
    disabled
      ? "border-border bg-transparent text-muted"
      : readOnly
        ? "border-border bg-transparent text-soft"
        : invalid
          ? cx("border-failed text-fg focus-within:border-failed", flat ? "bg-ground" : "well shadow-well")
          : cx(
              "text-fg hover:border-border-hover focus-within:border-live hover:focus-within:border-live",
              flat ? "border-border-strong bg-ground" : "border-border well shadow-well",
            ),
  );
}
