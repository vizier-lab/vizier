import { useId, useState, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type SettingsFoldProps = {
  /** What is inside, in a few words: "Limits and pictures". */
  label: string;
  /** Where it stands now, at the right: "From the model". */
  summary?: string;
  /** Controlled: whether it is open. Left out, it opens and closes by itself. */
  open?: boolean;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  children: ReactNode;
  className?: string;
};

/** Settings that are rarely changed, folded under one row inside a settings section. */
export function SettingsFold({ label, summary, open, defaultOpen = false, onOpenChange, children, className }: SettingsFoldProps) {
  const body = useId();
  const [own, setOwn] = useState(defaultOpen);
  const shown = open ?? own;
  const toggle = () => {
    if (open === undefined) setOwn(!shown);
    onOpenChange?.(!shown);
  };
  return (
    <div className={cx("-mx-8 flex flex-col", className)}>
      <button
        type="button"
        aria-expanded={shown}
        aria-controls={body}
        onClick={toggle}
        className="flex min-h-36 w-full min-w-0 items-center gap-8 rounded-md px-8 text-left text-muted hover:bg-surface hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-live"
      >
        <Icon name={shown ? "chevron-down" : "chevron-right"} size={15} />
        <span className="type-ui-medium">{label}</span>
        {summary && <span className="ml-auto min-w-0 truncate type-small text-faint">{summary}</span>}
      </button>
      {shown && (
        <div id={body} className="flex flex-col gap-14 pt-8 pr-8 pb-4 pl-32">
          {children}
        </div>
      )}
    </div>
  );
}
