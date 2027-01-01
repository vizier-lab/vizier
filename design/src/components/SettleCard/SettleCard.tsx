import { useId, type HTMLAttributes, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { IdTag } from "../IdTag/IdTag";

export type SettleItem = { key: string; /** "Q1", "FR-003". */ tag?: string; text: ReactNode; action?: ReactNode };

export type SettleCardProps = {
  /** "3 things to settle before you can agree". */
  title: ReactNode;
  items: SettleItem[];
  /** The step they hold up. */
  action?: ReactNode;
  /** Something that was settled turned out wrong. */
  failed?: boolean;
} & Omit<HTMLAttributes<HTMLElement>, "title">;

/** What waits for the person before the work goes on, each with its way to settle it. With nothing left it is quiet. */
export function SettleCard({ title, items, action, failed, className, ...rest }: SettleCardProps) {
  const heading = useId();
  const waits = items.length > 0;
  return (
    <section aria-labelledby={heading} className={cx("flex flex-col gap-10 rounded-lg border px-14 py-12", !waits ? "border-border-strong" : failed ? "border-failed-line bg-failed-bg" : "border-retrying-line bg-retrying-bg", className)} {...rest}>
      <h2 id={heading} className="flex items-center gap-8 type-ui-strong text-fg">
        <Icon name={!waits ? "circle-check" : failed ? "circle-x" : "hand"} size={14} className={!waits ? "text-faint" : failed ? "text-failed-text" : "text-retrying"} />
        {title}
      </h2>
      {waits && (
        <ul className="flex flex-col gap-8">
          {items.map((item) => (
            <li key={item.key} className="flex flex-wrap items-center gap-x-10 gap-y-6">
              {item.tag && <IdTag>{item.tag}</IdTag>}
              <span className="min-w-160 flex-1 type-ui-para text-fg">{item.text}</span>
              {item.action}
            </li>
          ))}
        </ul>
      )}
      {action && <div>{action}</div>}
    </section>
  );
}
