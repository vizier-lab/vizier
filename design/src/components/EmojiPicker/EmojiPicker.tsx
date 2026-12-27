import { cloneElement, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactElement } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { loadEmoji, searchEmoji, type EmojiCategory, type EmojiEntry } from "./emoji";
import { readRecent, rememberEmoji } from "./recent";

export type EmojiPickerProps = {
  onSelect: (emoji: string) => void;
  /** Most recent first. Left out, the picker remembers what was picked on this device. */
  recent?: string[];
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** The button that opens it (AddReaction). */
  trigger: ReactElement<{ onClick?: () => void; "aria-expanded"?: boolean; "aria-haspopup"?: "dialog" }>;
  className?: string;
};

const COLUMNS = 8;
/** A cell and a section heading, in px: what an off-screen section is measured by. */
const ROW = 32;
const HEADING = 28;

type Section = { name: string; icon: IconName; start: number; emoji: EmojiEntry[] };

/**
 * A searchable emoji grid in a popover (X78), for reactions: every emoji in one
 * list under its category, with a tab to jump to each. Arrow keys move across the
 * grid, Enter picks, Esc closes. It opens above its trigger when there is no room
 * below. The list is bundled, and loaded when the picker first opens.
 */
export function EmojiPicker({ onSelect, recent: recentProp, open: openProp, onOpenChange, trigger, className }: EmojiPickerProps) {
  const id = useId();
  const [openState, setOpenState] = useState(false);
  const open = openProp ?? openState;
  const setOpen = (v: boolean) => {
    setOpenState(v);
    onOpenChange?.(v);
  };
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [current, setCurrent] = useState(0);
  const [categories, setCategories] = useState<EmojiCategory[]>();
  const [failed, setFailed] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  const searching = query.trim() !== "";

  const sections = useMemo<Section[]>(() => {
    if (!categories) return [];
    const all = categories.flatMap((c) => c.emoji);
    let groups: { name: string; icon: IconName; emoji: EmojiEntry[] }[];
    if (searching) {
      groups = [{ name: "Results", icon: "search", emoji: searchEmoji(all, query) }];
    } else {
      const byEmoji = new Map(all.map((e) => [e.emoji, e]));
      const recent = (recentProp ?? readRecent()).flatMap((e) => byEmoji.get(e) ?? []);
      groups = [{ name: "Recent", icon: "clock", emoji: recent }, ...categories];
    }
    let start = 0;
    return groups
      .filter((g) => g.emoji.length > 0)
      .map((g) => {
        const section = { ...g, start };
        start += g.emoji.length;
        return section;
      });
    // `open` is here so that each opening reads what was picked since the last.
  }, [categories, query, searching, recentProp, open]);

  const cells = useMemo(() => sections.flatMap((s) => s.emoji), [sections]);
  /** The grid as drawn: a category's last row can be short. */
  const rows = useMemo(
    () =>
      sections.flatMap((s) =>
        Array.from({ length: Math.ceil(s.emoji.length / COLUMNS) }, (_, r) => {
          const first = r * COLUMNS;
          return { start: s.start + first, length: Math.min(COLUMNS, s.emoji.length - first) };
        }),
      ),
    [sections],
  );

  useEffect(() => {
    setActive(0);
    setCurrent(0);
    if (list.current) list.current.scrollTop = 0;
  }, [query, open]);
  useDismiss(open, () => setOpen(false), panel, root);
  useEffect(() => {
    if (!open) return;
    let stale = false;
    setFailed(false);
    loadEmoji().then(
      (c) => !stale && setCategories(c),
      () => !stale && setFailed(true),
    );
    // The popup is hidden until it has been placed, and a hidden field can't take the focus.
    const frame = requestAnimationFrame(() => field.current?.focus());
    return () => {
      stale = true;
      cancelAnimationFrame(frame);
    };
  }, [open]);

  const pick = (emoji: string) => {
    rememberEmoji(emoji);
    onSelect(emoji);
    setOpen(false);
    setQuery("");
  };

  const goTo = (index: number) => {
    setActive(index);
    document.getElementById(`${id}-${index}`)?.scrollIntoView({ block: "nearest" });
  };

  const vertical = (by: 1 | -1) => {
    const at = rows.findIndex((r) => active >= r.start && active < r.start + r.length);
    const next = rows[at + by];
    if (next) goTo(next.start + Math.min(active - rows[at].start, next.length - 1));
  };

  const jump = (index: number) => {
    setQuery("");
    setCurrent(index);
    const section = list.current?.querySelector<HTMLElement>(`[data-section="${index}"]`);
    if (list.current && section) list.current.scrollTop = section.offsetTop;
    setActive(sections[index]?.start ?? 0);
    field.current?.focus();
  };

  const onScroll = () => {
    const el = list.current;
    if (!el) return;
    let at = 0;
    el.querySelectorAll<HTMLElement>("[data-section]").forEach((s, i) => {
      if (s.offsetTop <= el.scrollTop + 1) at = i;
    });
    setCurrent(at);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    const move = (go: () => void) => {
      e.preventDefault();
      go();
    };
    if (e.key === "ArrowRight") move(() => goTo(Math.min(cells.length - 1, active + 1)));
    else if (e.key === "ArrowLeft") move(() => goTo(Math.max(0, active - 1)));
    else if (e.key === "ArrowDown") move(() => vertical(1));
    else if (e.key === "ArrowUp") move(() => vertical(-1));
    else if (e.key === "Enter" && cells[active]) move(() => pick(cells[active].emoji));
    else if (e.key === "Escape") move(() => setOpen(false));
  };

  const cell = ({ emoji, name }: EmojiEntry, index: number) => (
    <button
      key={emoji}
      id={`${id}-${index}`}
      type="button"
      role="option"
      aria-selected={index === active}
      aria-label={name}
      tabIndex={-1}
      onPointerMove={() => setActive(index)}
      onClick={() => pick(emoji)}
      className={cx("flex size-32 scroll-mt-28 items-center justify-center rounded-sm type-body", index === active && "bg-raised")}
    >
      {emoji}
    </button>
  );

  const preview = cells[active];

  return (
    <div ref={root} className="relative inline-flex">
      {cloneElement(trigger, { onClick: () => setOpen(!open), "aria-expanded": open, "aria-haspopup": "dialog" })}
      {open && (
        <Floating ref={panel} anchor={root} className="flex flex-col">
          <div
            role="dialog"
            aria-label="Add reaction"
            className={cx("flex min-h-0 w-304 flex-col overflow-hidden rounded-xl border border-border-strong surface-float shadow-popover", className)}
          >
            <label className="flex shrink-0 items-center gap-8 border-b border-border px-12 py-10">
              <Icon name="search" size={14} tone="faint" />
              <input
                ref={field}
                role="combobox"
                aria-expanded
                aria-controls={`${id}-grid`}
                aria-activedescendant={cells.length ? `${id}-${active}` : undefined}
                aria-label="Search emoji"
                placeholder="Search emoji"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={onKeyDown}
                className="min-w-0 flex-1 bg-transparent type-body text-fg caret-live outline-none placeholder:text-faint"
              />
            </label>
            {categories && (
              <div className="flex shrink-0 justify-between border-b border-border px-8 py-4">
                {[{ name: "Recent", icon: "clock" as const }, ...categories].map((c) => {
                  const index = sections.findIndex((s) => s.name === c.name);
                  // Nothing picked yet leaves no Recent section to jump to.
                  if (index < 0 && !searching) return null;
                  const on = !searching && index === current;
                  return (
                    <button
                      key={c.name}
                      type="button"
                      aria-label={c.name}
                      title={c.name}
                      aria-current={on || undefined}
                      onClick={() => {
                        // While searching there are no sections yet; clearing the query brings them back.
                        if (searching) setQuery("");
                        else jump(index);
                      }}
                      className={cx("flex size-28 items-center justify-center rounded-sm hover:bg-raised", on ? "bg-raised text-fg" : "text-faint")}
                    >
                      <Icon name={c.icon} size={15} />
                    </button>
                  );
                })}
              </div>
            )}
            {/* A set height: a search that shrank the popup would move it to the trigger's other side. */}
            <div ref={list} id={`${id}-grid`} role={cells.length ? "listbox" : undefined} aria-label={cells.length ? "Emoji" : undefined} tabIndex={-1} onScroll={onScroll} className="relative h-240 min-h-0 overflow-y-auto px-8 pb-8">
              {sections.map((s, i) => (
                <div
                  key={s.name}
                  data-section={i}
                  role="group"
                  aria-label={s.name}
                  // Only what is in view is laid out and painted: there are some 1900 of them.
                  style={{ contentVisibility: "auto", containIntrinsicSize: `auto ${HEADING + Math.ceil(s.emoji.length / COLUMNS) * ROW}px` }}
                >
                  <p aria-hidden className="sticky top-0 z-10 surface-float px-4 pt-8 pb-4 type-label uppercase text-faint">
                    {s.name}
                  </p>
                  <div className="grid grid-cols-8">{s.emoji.map((e, j) => cell(e, s.start + j))}</div>
                </div>
              ))}
              {sections.length === 0 && (
                <p className="px-4 py-12 type-small text-faint">{failed ? "Couldn't load emoji. Close and try again." : categories ? "Nothing matched" : "Loading…"}</p>
              )}
            </div>
            <div className="flex h-40 shrink-0 items-center gap-8 border-t border-border px-12">
              {preview && (
                <>
                  <span aria-hidden className="type-title">
                    {preview.emoji}
                  </span>
                  <span className="truncate type-small text-faint">{preview.name}</span>
                </>
              )}
            </div>
          </div>
        </Floating>
      )}
    </div>
  );
}
