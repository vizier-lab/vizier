import { useEffect, useRef, type HTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { IconButton } from "../IconButton/IconButton";

export type ReviewTab = {
  id: string;
  /** The file's name. */
  label: string;
  /** The whole path, on hover: two files can share a name. */
  title?: string;
  /** It holds changes that are not saved. */
  unsaved?: boolean;
  /** Who is at work in it, when that is not the reader. */
  busy?: string;
};

export type ReviewTabsProps = {
  tabs: ReviewTab[];
  /** The open tab. */
  value: string | null;
  onChange: (id: string) => void;
  onClose: (id: string) => void;
  /** They are pages, not files: named in words, and cut short. */
  words?: boolean;
  /** Right after the last one: the button for a new one. */
  after?: ReactNode;
  /** At the right end: how the open one is shown (File or Diff, Structured or Markdown). */
  trailing?: ReactNode;
  "aria-label": string;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

/**
 * The files open for review, or the pages of a browser, each closed on its own (its ×, a middle click, or Delete). The row scrolls
 * sideways when they don't fit; what is at its right end stays in place, or goes under them where there is little room.
 */
export function ReviewTabs({ tabs, value, onChange, onClose, words, after, trailing, className, "aria-label": label, ...rest }: ReviewTabsProps) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [value, tabs.length]);

  const stop = tabs.some((t) => t.id === value) ? value : tabs[0]?.id;
  const onKeyDown = (e: KeyboardEvent, i: number) => {
    const to = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
    if (to !== undefined) {
      const next = tabs[(to + tabs.length) % tabs.length];
      onChange(next.id);
      list.current?.querySelectorAll<HTMLElement>('[role="tab"]')[tabs.indexOf(next)]?.focus();
    } else if (e.key === "Delete" || e.key === "Backspace") onClose(tabs[i].id);
    else return;
    e.preventDefault();
  };

  return (
    <div className={cx("@container min-w-0", className)} {...rest}>
      <div className={cx("flex min-w-0 items-center gap-12", trailing && "@max-[480px]:flex-wrap @max-[480px]:gap-y-6")}>
        <div ref={list} role="tablist" aria-label={label} className={cx("flex min-w-0 items-center gap-4 overflow-x-auto py-2 scrollbar-none", !after && "flex-1", trailing && "@max-[480px]:basis-full")}>
          {tabs.map((t, i) => {
            const selected = t.id === value;
            return (
              <span
                key={t.id}
                role="presentation"
                title={t.title}
                onAuxClick={(e) => e.button === 1 && onClose(t.id)}
                className={cx(
                  "inline-flex h-28 shrink-0 items-center rounded-sm pr-4 transition-colors",
                  selected ? "key text-fg shadow-key ring-1 ring-border-strong ring-inset" : "text-muted hover:bg-surface hover:text-fg",
                )}
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-keyshortcuts="Delete"
                  tabIndex={t.id === stop ? 0 : -1}
                  onClick={() => onChange(t.id)}
                  onKeyDown={(e) => onKeyDown(e, i)}
                  className={cx("flex h-full items-center gap-6 rounded-sm pr-4 pl-10 whitespace-nowrap", words ? "type-small" : "type-mono-sm")}
                >
                  {t.busy && <Icon name="companion" size={12} title={t.busy} className="text-live" />}
                  {words ? <span className="max-w-160 truncate">{t.label}</span> : t.label}
                  {t.unsaved && <Icon name="pencil" size={12} title="not saved" className="text-retrying" />}
                </button>
                {/* For the pointer: a tab list may hold only tabs, so the keyboard closes one with Delete. */}
                <span aria-hidden className="flex">
                  <IconButton variant="ghost" size="sm" iconSize={12} icon="close" tabIndex={-1} aria-label={`Close ${t.label}`} title={`Close ${t.label}`} className="size-20 rounded-xs" onClick={() => onClose(t.id)} />
                </span>
              </span>
            );
          })}
        </div>
        {after && <div className="-ml-8 shrink-0">{after}</div>}
        {trailing && <div className="shrink-0">{trailing}</div>}
      </div>
    </div>
  );
}
