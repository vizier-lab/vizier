import type { HTMLAttributes, ReactNode } from "react";
import { cx } from "../../lib/cx";

export type PageHeaderProps = {
  title: ReactNode;
  /** Mono meta line under the title: "312 tasks · 287 active · next run Mon 09:00". */
  meta?: ReactNode;
  /** Settings pages: a smaller title with a sentence of description. */
  description?: ReactNode;
  /** Right slot: buttons, a range Segment + SortSelect, a Stepper, UnsavedIndicator + buttons. */
  actions?: ReactNode;
  /** app: Type/title. settings: Type/heading with description. bar: the title in a PageBar, which holds the actions; cut when it is too long. */
  size?: "app" | "settings" | "bar";
} & Omit<HTMLAttributes<HTMLElement>, "title">;

/** A page's title, meta line and actions. */
export function PageHeader({ title, meta, description, actions, size = "app", className, ...rest }: PageHeaderProps) {
  const bar = size === "bar";
  return (
    <header className={cx("flex min-w-0 flex-wrap justify-between gap-x-24 gap-y-12", bar ? "items-center" : "items-start", className)} {...rest}>
      <div className={cx("flex min-w-0 flex-col", bar ? "gap-2" : "gap-4")}>
        <h1 className={cx("text-fg", { app: "type-title", settings: "type-heading", bar: "type-bar lg:truncate" }[size])}>{title}</h1>
        {meta && <p className={cx("type-mono-xs text-faint", bar && "lg:truncate")}>{meta}</p>}
        {description && <p className="type-ui-para text-muted">{description}</p>}
      </div>
      {actions && <div className="flex max-w-full flex-wrap items-center gap-10">{actions}</div>}
    </header>
  );
}
