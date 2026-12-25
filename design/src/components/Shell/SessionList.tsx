import { useEffect, useRef, useState, type ReactNode } from "react";
import { AnimatePresence, LayoutGroup, motion } from "motion/react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { Badge } from "../Badge/Badge";
import { IconButton } from "../IconButton";
import { motionDurations, motionEases } from "../../tokens/tokens";

export type SessionItem = {
  key: string;
  title: string;
  /** "now", "2h", "18:40", "Tue". */
  time: string;
  /** A turn is running in it. */
  live?: boolean;
  /** Other devices can use this computer in it. */
  remote?: boolean;
  /** Replies not yet read in it. */
  unread?: number;
  href: string;
  active?: boolean;
  /** Shows a delete button on hover and focus. */
  deletable?: boolean;
  /** Shows a rename button on hover and focus. */
  renamable?: boolean;
  /** It is pinned: its pin button unpins it. */
  pinned?: boolean;
};

export type SessionGroup = {
  label: string;
  /** A small icon before the label, as the Pinned group has. */
  icon?: IconName;
  items: SessionItem[];
};

export type SessionListProps = {
  groups: SessionGroup[];
  /** Starts a new conversation. */
  onNew?: () => void;
  newLabel?: string;
  /** Called with the item's key when its delete button is pressed. The caller confirms and removes it. */
  onDelete?: (key: string) => void;
  /** Called with the item's key and the new title when a rename is committed (Enter). The caller saves it. */
  onRename?: (key: string, title: string) => void | Promise<void>;
  /** Shows a pin button on every row's hover; called with the item's key and whether it should now be pinned. */
  onPin?: (key: string, pinned: boolean) => void;
  /** A search over the conversations. The field opens from the header and stays open while it holds text. */
  search?: { value: string; onChange: (value: string) => void; placeholder?: string };
  /** What to say when the list is empty; the search's "nothing matched" goes here. */
  empty?: ReactNode;
  /** The "Show more" row; omit it when the list is whole. */
  showAll?: { label: ReactNode; onSelect: () => void };
  className?: string;
};

const EASE = { duration: motionDurations.base, ease: motionEases.standard };

/** A row's hover button: hidden until the row is hovered or focused. */
const ACTION =
  "grid size-24 place-items-center rounded-md text-faint opacity-0 transition-[opacity,color,background-color] hover:bg-raised focus-visible:opacity-100 group-hover/row:opacity-100 group-focus-within/row:opacity-100";

/**
 * The agent's conversations in the context sidebar: the pinned ones first, then newest first in
 * Today / Yesterday / This week groups. A new one slides in at the top, a removed one folds away,
 * and the lit row slides to the conversation you open.
 */
export function SessionList({ groups, onNew, newLabel = "New session", onDelete, onRename, onPin, search, empty, showAll, className }: SessionListProps) {
  const [renaming, setRenaming] = useState<string | null>(null);
  // A row with buttons hides its time and unread count while they show.
  const actionsOf = (s: SessionItem) => !!onPin || (!!onDelete && !!s.deletable) || (!!onRename && !!s.renamable);
  // The buttons are 24px apart by 2, from the row's right edge less its padding.
  const actionWidth = (s: SessionItem) => {
    const n = Number(!!onPin) + Number(!!onDelete && !!s.deletable) + Number(!!onRename && !!s.renamable);
    return n * 24 + (n - 1) * 2 - 4;
  };
  const [draft, setDraft] = useState("");
  const commit = async (key: string, current: string) => {
    const title = draft.trim();
    setRenaming(null);
    if (title && title !== current) await onRename?.(key, title);
  };
  const [opened, setOpened] = useState(false);
  const open = opened || !!search?.value;
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (opened) input.current?.focus();
  }, [opened]);
  const close = () => {
    search?.onChange("");
    setOpened(false);
  };
  return (
    <section aria-label="Sessions" className={cx("flex min-h-0 flex-1 flex-col pt-8", className)}>
      <header className="flex h-24 shrink-0 items-center justify-between px-10">
        <h2 className="type-mono-xs text-faint">Sessions</h2>
        <span className="flex items-center gap-4">
        {search && (
          <IconButton
            size="sm"
            variant="ghost"
            icon="search"
            aria-label="Search sessions"
            title="Search sessions"
            aria-pressed={open}
            onClick={() => (open ? close() : setOpened(true))}
          />
        )}
        {onNew && <IconButton size="sm" variant="ghost" icon="plus" aria-label={newLabel} title={newLabel} onClick={onNew} />}
        </span>
      </header>
      <AnimatePresence initial={false}>
        {search && open && (
          <motion.div
            key="search"
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto", transition: EASE }}
            exit={{ opacity: 0, height: 0, transition: { ...EASE, duration: motionDurations.fast } }}
            className="shrink-0 overflow-hidden"
          >
            <label className="mt-8 flex h-30 items-center gap-8 rounded-lg border border-border bg-surface px-10 focus-within:border-border-hover">
              <Icon name="search" size={13} tone="faint" />
              <input
                ref={input}
                value={search.value}
                onChange={(e) => search.onChange(e.target.value)}
                onKeyDown={(e) => e.key === "Escape" && close()}
                placeholder={search.placeholder ?? "Search sessions"}
                aria-label="Search sessions"
                className="min-w-0 flex-1 bg-transparent type-small text-fg outline-none placeholder:text-faint"
              />
            </label>
          </motion.div>
        )}
      </AnimatePresence>
      <div className="min-h-0 flex-1 overflow-y-auto pt-4 [scrollbar-width:none]">
        {groups.length === 0 && empty && <div className="px-10 py-12 type-small text-faint">{empty}</div>}
        <LayoutGroup>
          {groups.map((g) => (
            <div key={g.label} role="group" aria-label={g.label} className="flex flex-col pb-8">
              <div aria-hidden className="flex items-center gap-6 px-10 pt-8 pb-4 type-mono-xs text-faint">
                {g.icon && <Icon name={g.icon} size={11} />}
                {g.label}
              </div>
              <ul className="m-0 flex list-none flex-col p-0">
                <AnimatePresence initial={false}>
                  {g.items.map((s) => (
                    <motion.li
                      key={s.key}
                      layout="position"
                      initial={{ opacity: 0, height: 0 }}
                      animate={{ opacity: 1, height: 30, transition: EASE }}
                      exit={{ opacity: 0, height: 0, transition: { ...EASE, duration: motionDurations.fast } }}
                      className="group/row relative overflow-hidden"
                    >
                      {renaming === s.key ? (
                        <input
                          autoFocus
                          aria-label="Session name"
                          value={draft}
                          maxLength={120}
                          onChange={(e) => setDraft(e.target.value)}
                          onBlur={() => setRenaming(null)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") void commit(s.key, s.title);
                            if (e.key === "Escape") setRenaming(null);
                          }}
                          className="h-30 w-full rounded-lg border border-border-hover bg-surface px-10 type-ui text-fg outline-none"
                        />
                      ) : (
                      <a
                        href={s.href}
                        aria-current={s.active ? "page" : undefined}
                        className={cx(
                          "relative flex h-30 items-center gap-8 rounded-lg px-10 transition-colors duration-[var(--vz-duration-base)]",
                          s.active ? "text-fg" : "text-muted hover:bg-surface/60 hover:text-soft",
                        )}
                      >
                        {s.active && (
                          <motion.span
                            layoutId="session-lit"
                            aria-hidden
                            className="absolute inset-0 rounded-lg bg-surface"
                            transition={EASE}
                          />
                        )}
                        <span className={cx("relative min-w-0 flex-1 truncate type-ui", s.active && "type-ui-medium")}>{s.title}</span>
                        {s.remote && (
                          <span role="img" aria-label="Remote mode is on" className="relative flex shrink-0 text-live">
                            <Icon name="remote" size={14} />
                          </span>
                        )}
                        {s.live && <span role="img" aria-label="a turn is running" className="relative size-6 shrink-0 rounded-pill bg-live" />}
                        {s.unread ? (
                          <Badge
                            tone="rank"
                            aria-label={`${s.unread} unread`}
                            className={cx(
                              "relative transition-opacity",
                              actionsOf(s) &&
                                "group-hover/row:hidden group-focus-within/row:hidden",
                            )}
                          >
                            {s.unread > 99 ? "99+" : s.unread}
                          </Badge>
                        ) : null}
                        <span
                          className={cx(
                            "relative shrink-0 type-mono-xs transition-opacity",
                            s.live ? "text-live-text" : "text-faint",
                            actionsOf(s) &&
                              "group-hover/row:hidden group-focus-within/row:hidden",
                          )}
                        >
                          {s.time}
                        </span>
                        {/* Holds the buttons' room while they show, so a long title is cut before them. */}
                        {actionsOf(s) && (
                          <span
                            aria-hidden
                            className="hidden shrink-0 group-hover/row:block group-focus-within/row:block"
                            style={{ width: actionWidth(s) }}
                          />
                        )}
                      </a>
                      )}
                      {actionsOf(s) && renaming !== s.key && (
                        <span className="absolute top-1/2 right-6 flex -translate-y-1/2 items-center gap-2">
                          {onPin && (
                            <button
                              type="button"
                              aria-label={s.pinned ? `Unpin ${s.title}` : `Pin ${s.title}`}
                              title={s.pinned ? "Unpin conversation" : "Pin conversation"}
                              onClick={() => onPin(s.key, !s.pinned)}
                              className={cx(ACTION, "hover:text-fg")}
                            >
                              <Icon name={s.pinned ? "pin-off" : "pin"} size={13} />
                            </button>
                          )}
                          {onRename && s.renamable && (
                            <button
                              type="button"
                              aria-label={`Rename ${s.title}`}
                              title="Rename conversation"
                              onClick={() => {
                                setDraft(s.title);
                                setRenaming(s.key);
                              }}
                              className={cx(ACTION, "hover:text-fg")}
                            >
                              <Icon name="pencil" size={13} />
                            </button>
                          )}
                          {onDelete && s.deletable && (
                            <button
                              type="button"
                              aria-label={`Delete ${s.title}`}
                              title="Delete conversation"
                              onClick={() => onDelete(s.key)}
                              className={cx(ACTION, "hover:text-failed")}
                            >
                              <Icon name="trash" size={13} />
                            </button>
                          )}
                        </span>
                      )}
                    </motion.li>
                  ))}
                </AnimatePresence>
              </ul>
            </div>
          ))}
        </LayoutGroup>
        {showAll && (
          <button
            type="button"
            onClick={showAll.onSelect}
            className="px-10 py-8 text-left type-small text-faint transition-colors hover:text-fg"
          >
            {showAll.label}
          </button>
        )}
      </div>
    </section>
  );
}
