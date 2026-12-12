import type { ReactNode } from "react";
import { cx } from "../../lib/cx";

export type SettingsSectionProps = {
  /** The scroll target: `?tab=` and a problem's link land on it. */
  id: string;
  title: ReactNode;
  /** One line under the title. */
  description?: ReactNode;
  children: ReactNode;
  className?: string;
};

/**
 * One part of a long settings page: its name at the left and its fields at the right, divided
 * from the next by a rule. Stacked when the page is too narrow for both.
 */
export function SettingsSection({ id, title, description, children, className }: SettingsSectionProps) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className={cx("@container scroll-mt-24 border-b border-border py-24 last:border-b-0", className)}>
      <div className="grid grid-cols-1 gap-14 @min-[620px]:grid-cols-[148px_minmax(0,1fr)] @min-[620px]:gap-x-32 @min-[620px]:gap-y-8">
        <header className="flex min-w-0 flex-col gap-4">
          <h2 id={`${id}-title`} className="type-ui-medium font-semibold text-fg">
            {title}
          </h2>
          {description && <p className="type-small text-faint">{description}</p>}
        </header>
        <div className="flex min-w-0 flex-col gap-14">{children}</div>
      </div>
    </section>
  );
}
