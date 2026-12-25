import { cloneElement, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactElement } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";
import { useDismiss } from "../../lib/dismiss";
import { Floating } from "../Floating/Floating";
import { DEFAULT_RECENT, EMOJI, searchEmoji } from "./emoji";

export type EmojiPickerProps = {
  onSelect: (emoji: string) => void;
  /** Most recent first. */
  recent?: string[];
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** The button that opens it (AddReaction). */
  trigger: ReactElement<{ onClick?: () => void; "aria-expanded"?: boolean; "aria-haspopup"?: "dialog" }>;
  className?: string;
};

const COLUMNS = 8;

/**
 * A searchable emoji grid in a popover (X78), for reactions. Arrow keys move
 * across the grid, Enter picks, Esc closes. It opens above its trigger when there
 * is no room below. The emoji list is bundled.
 */
export function EmojiPicker({ onSelect, recent = DEFAULT_RECENT, open: openProp, onOpenChange, trigger, className }: EmojiPickerProps) {
  const id = useId();
  const [openState, setOpenState] = useState(false);
  const open = openProp ?? openState;
  const setOpen = (v: boolean) => {
    setOpenState(v);
    onOpenChange?.(v);
  };
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const root = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);

  const shown = useMemo(() => searchEmoji(query), [query]);
  const recents = useMemo(() => (query ? [] : recent.filter((e) => EMOJI.some((x) => x.emoji === e))), [query, recent]);
  const cells = useMemo(() => [...recents.map((e) => e), ...shown.map((e) => e.emoji)], [recents, shown]);

  useEffect(() => setActive(0), [query]);
  useDismiss(open, () => setOpen(false), panel, root);
  useEffect(() => {
    if (!open) return;
    // The popup is hidden until it has been placed, and a hidden field can't take the focus.
    const frame = requestAnimationFrame(() => field.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [open]);

  const pick = (emoji: string) => {
    onSelect(emoji);
    setOpen(false);
    setQuery("");
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    const move = (d: number) => {
      e.preventDefault();
      setActive((a) => Math.max(0, Math.min(cells.length - 1, a + d)));
    };
    if (e.key === "ArrowRight") move(1);
    else if (e.key === "ArrowLeft") move(-1);
    else if (e.key === "ArrowDown") move(COLUMNS);
    else if (e.key === "ArrowUp") move(-COLUMNS);
    else if (e.key === "Enter" && cells[active]) {
      e.preventDefault();
      pick(cells[active]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      setOpen(false);
    }
  };

  const cell = (emoji: string, index: number, name?: string) => (
    <button
      key={`${index}-${emoji}`}
      id={`${id}-${index}`}
      type="button"
      role="option"
      aria-selected={index === active}
      aria-label={name ?? emoji}
      tabIndex={-1}
      onPointerMove={() => setActive(index)}
      onClick={() => pick(emoji)}
      className={cx("flex size-32 items-center justify-center rounded-sm type-body", index === active && "bg-raised")}
    >
      {emoji}
    </button>
  );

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
            {/* A set height: a search that shrank the popup would move it to the trigger's other side. */}
            <div id={`${id}-grid`} role="listbox" aria-label="Emoji" className="h-240 min-h-0 overflow-y-auto p-8">
              {recents.length > 0 && (
                <>
                  <p className="px-4 pb-4 type-label uppercase text-faint">Recent</p>
                  <div className="grid grid-cols-8">{recents.map((e, i) => cell(e, i))}</div>
                  <p className="px-4 pt-8 pb-4 type-label uppercase text-faint">All</p>
                </>
              )}
              {shown.length === 0 ? (
                <p className="px-4 py-12 type-small text-faint">Nothing matched</p>
              ) : (
                <div className="grid grid-cols-8">{shown.map((e, i) => cell(e.emoji, recents.length + i, e.name))}</div>
              )}
            </div>
          </div>
        </Floating>
      )}
    </div>
  );
}
