import { useId, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type OutlineSectionProps = {
  label: string;
  /** What it comes to, shown closed too: "1/4 proven". */
  meta?: ReactNode;
  /** Its document is on screen. */
  current?: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Goes to its document. */
  onSelect: () => void;
  children: ReactNode;
};

/** One document of a spec: the arrow folds its contents, the name goes to it. */
export function OutlineSection({ label, meta, current, open, onOpenChange, onSelect, children }: OutlineSectionProps) {
  const body = useId();
  return (
    <section aria-label={label} className="flex flex-col">
      <div className={cx("flex items-center rounded-sm transition-colors", current ? "bg-raised" : "hover:bg-surface")}>
        <button
          type="button"
          aria-expanded={open}
          aria-controls={open ? body : undefined}
          aria-label={`${open ? "Hide" : "Show"} what is in ${label}`}
          onClick={() => onOpenChange(!open)}
          className="flex size-28 shrink-0 items-center justify-center rounded-sm text-faint hover:text-fg"
        >
          <Icon name={open ? "chevron-down" : "chevron-right"} size={14} />
        </button>
        <button type="button" aria-current={current ? "page" : undefined} onClick={onSelect} className="flex min-w-0 flex-1 items-baseline gap-8 rounded-sm py-4 pr-8 text-left">
          <span className="min-w-0 flex-1 truncate type-ui-medium text-fg">{label}</span>
          {meta && <span className="shrink-0 type-mono-xs text-faint">{meta}</span>}
        </button>
      </div>
      {open && (
        <div id={body} className="flex flex-col pt-2 pb-10 pl-20">
          {children}
        </div>
      )}
    </section>
  );
}

/** A step whose document is not written yet. */
export function OutlineNext({ label, meta }: { label: string; meta: string }) {
  return (
    <p className="flex items-baseline gap-8 py-4 pr-8">
      <span className="ml-20 flex-1 pl-8 type-ui-medium text-faint">{label}</span>
      <span className="type-mono-xs text-faint">{meta}</span>
    </p>
  );
}

/** The story the lines below belong to. */
export function OutlineLabel({ children }: { children: ReactNode }) {
  return <p className="truncate px-8 pt-6 pb-2 type-small text-faint">{children}</p>;
}

export type OutlineLineProps = {
  /** Its status, or an arrow for one that folds. */
  icon?: ReactNode;
  /** "FR-001". */
  tag?: string;
  meta?: ReactNode;
  current?: boolean;
  /** For one that folds what is under it. */
  expanded?: boolean;
  onSelect: () => void;
  /** Cut to two lines. */
  children: ReactNode;
};

/** One place in a document. */
export function OutlineLine({ icon, tag, meta, current, expanded, onSelect, children }: OutlineLineProps) {
  return (
    <button
      type="button"
      aria-expanded={expanded}
      aria-current={current ? "location" : undefined}
      onClick={onSelect}
      className={cx("flex w-full items-baseline gap-8 rounded-sm px-8 py-4 text-left transition-colors", current ? "bg-raised text-fg" : "text-muted hover:bg-surface hover:text-fg")}
    >
      {icon && <span className="flex size-14 shrink-0 translate-y-2 items-center justify-center self-start">{icon}</span>}
      {tag && <span className="shrink-0 type-mono-xs text-faint">{tag}</span>}
      <span className="line-clamp-2 min-w-0 flex-1 type-ui-para">{children}</span>
      {meta && <span className="shrink-0 type-mono-xs text-faint">{meta}</span>}
    </button>
  );
}
