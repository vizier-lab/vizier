import { useId, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type RailFolderRowProps = {
  /** What it holds: "3 agents". */
  label: string;
  /** Unread replies of everything inside; shown while it is closed. */
  count?: number;
  open: boolean;
  onToggle: () => void;
  /** The rows inside, shown while it is open. */
  children: ReactNode;
  className?: string;
};

/** A folder on a phone's lists, where there is no rail: a row that opens and closes the rows inside it. */
export function RailFolderRow({ label, count, open, onToggle, children, className }: RailFolderRowProps) {
  const body = useId();
  return (
    <div className={cx("flex flex-col gap-2", className)}>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={body}
        onClick={onToggle}
        className="flex h-44 w-full items-center gap-10 rounded-lg bg-raised px-12 text-left transition-colors hover:bg-border"
      >
        <Icon name={open ? "chevron-down" : "chevron-right"} size={15} tone="faint" />
        <span className="flex-1 type-body-strong">{label}</span>
        {!open && count ? (
          <span className="grid h-18 min-w-18 place-items-center rounded-pill bg-rank-text px-5 type-mono-xs-medium text-shell">{count > 99 ? "99+" : count}</span>
        ) : null}
      </button>
      {open && (
        <div id={body} className="ml-12 flex flex-col gap-2 border-l border-border-strong pl-8">
          {children}
        </div>
      )}
    </div>
  );
}
