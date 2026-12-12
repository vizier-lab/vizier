import type { ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type SettingsSectionProps = {
  /** The scroll target: `?tab=` and a problem's link land on it. */
  id: string;
  title: ReactNode;
  /** One line under the title. */
  description?: ReactNode;
  /** Folded until opened (Advanced). */
  folded?: boolean;
  /** Open a folded section, e.g. when a problem is inside it. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  tone?: "default" | "danger";
  children: ReactNode;
  className?: string;
};

/** One part of a long settings page: a quiet heading and its fields, divided from the next by a rule. */
export function SettingsSection({ id, title, description, folded, open, onOpenChange, tone = "default", children, className }: SettingsSectionProps) {
  const heading = (
    <span className="flex min-w-0 flex-col gap-4">
      <span className={cx("type-heading", tone === "danger" ? "text-failed-text" : "text-fg")}>{title}</span>
      {description && <span className="type-small text-muted">{description}</span>}
    </span>
  );
  return (
    <section id={id} aria-labelledby={`${id}-title`} className={cx("scroll-mt-24 border-t border-border pt-24 first:border-t-0 first:pt-0", className)}>
      {folded ? (
        <details open={open} onToggle={(e) => onOpenChange?.((e.currentTarget as HTMLDetailsElement).open)} className="group">
          <summary id={`${id}-title`} className="flex cursor-pointer list-none items-start justify-between gap-12 rounded-md focus-visible:outline-2 focus-visible:outline-live [&::-webkit-details-marker]:hidden">
            {heading}
            <Icon name="chevron-down" size={15} tone="faint" className="mt-4 shrink-0 transition-transform group-open:rotate-180" />
          </summary>
          <div className="mt-16 flex flex-col gap-16">{children}</div>
        </details>
      ) : (
        <>
          <h2 id={`${id}-title`}>{heading}</h2>
          <div className="mt-16 flex flex-col gap-16">{children}</div>
        </>
      )}
    </section>
  );
}
