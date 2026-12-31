import { useId, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type ManagedFieldProps = {
  label: ReactNode;
  /** What it is set to, where the person may know it. Never for a secret. */
  value?: ReactNode;
  helper?: ReactNode;
  className?: string;
};

/** A setting someone else decides: whose it is, in place of a field that can't be used. */
export function ManagedField({ label, value, helper, className }: ManagedFieldProps) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} className={cx("flex flex-col gap-6", className)}>
      <span id={id} className="type-ui-medium text-fg">
        {label}
      </span>
      <span className="flex min-h-36 items-center gap-8 rounded-md border border-border bg-surface px-10 py-6 type-ui text-muted">
        <Icon name="lock" size={13} />
        <span className="min-w-0 flex-1 wrap-anywhere">{value ?? "Managed by your administrator"}</span>
        {value != null && <span className="shrink-0 type-small text-faint">Managed by your administrator</span>}
      </span>
      {helper && <span className="type-small text-muted">{helper}</span>}
    </div>
  );
}
