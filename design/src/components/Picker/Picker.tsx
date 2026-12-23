import {
  cloneElement,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactElement,
  type ReactNode,
  type RefObject,
} from "react";
import { Icon } from "../../icons/Icon";
import { motion } from "motion/react";
import { cx } from "../../lib/cx";
import { Presence, popoverMotion } from "../../lib/Motion";
import { Floating, inFloating } from "../Floating/Floating";
import { SlideOver } from "../SlideOver/SlideOver";
import { Skeleton } from "../Skeleton/Skeleton";

export type PickerSection<T> = {
  label?: ReactNode;
  items: T[];
  /** This section's results are still coming: placeholder rows stand in for them. */
  loading?: boolean;
  /** A line of text under the section's rows. */
  note?: ReactNode;
};

export type PickerProps<T> = {
  /** Names the list for assistive tech: "Agents", "Conversations". */
  label: string;
  /** The button that opens it (AgentSwitcher, a topic title, a bundle button). Omit to show the list inline. */
  trigger?: ReactElement<{ onClick?: () => void; "aria-expanded"?: boolean; "aria-haspopup"?: "dialog" | "listbox" }>;
  search: {
    placeholder: string;
    total?: ReactNode;
    value: string;
    onChange: (value: string) => void;
    /** `client`: the caller filters `sections` from the whole list. `server`: each change fetches a page, so the list may be longer than what is shown. */
    mode?: "client" | "server";
    /** Between the search icon and the field: a scope chip, or a mode mark. */
    prefix?: ReactNode;
    /** At the field's end, after the total: a sheet's Cancel. */
    suffix?: ReactNode;
    autoFocus?: boolean;
  };
  /** Keys in the field, before the picker's own. Call `preventDefault` to keep one from it. */
  onFieldKeyDown?: (e: KeyboardEvent<HTMLInputElement>) => void;
  /** Keep the highlighted row when `sections` change under the same words, as when a slower group
   * of results arrives. */
  keepSelection?: boolean;
  /** Called once when the list is scrolled to its end, to fetch the next page. */
  onEndReached?: () => void;
  /** A page is being fetched: placeholder rows while the list is empty, a loading row at its end after. */
  loading?: boolean;
  /** Shown in place of the list when it has no items and nothing is loading: "No conversations yet". */
  empty?: ReactNode;
  /** Above the search: what the choice is about (how full the model's context is). */
  header?: ReactNode;
  /** Filter tabs under the search (the conversation picker). */
  filters?: ReactNode;
  sections: PickerSection<T>[];
  getKey: (item: T) => string;
  renderItem: (item: T, state: { active: boolean; query: string }) => ReactNode;
  onSelect: (item: T) => void;
  /** "42 more · type to filter". */
  remainder?: ReactNode;
  /** Create agent / New conversation / New bundle · All bundles →. */
  footer?: ReactNode;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Row height in px, for windowing long lists; a function when rows differ. */
  itemHeight?: number | ((item: T) => number);
  /** The list's tallest height in px before it scrolls. */
  maxHeight?: number;
  /** Fill the container: no border, ground or set width, and the list takes the height left. */
  fill?: boolean;
  /** Panel width in px. */
  width?: number;
  /** Which edge of the trigger the popup lines up with. */
  align?: "start" | "end";
  /** On a phone: opens as a sheet from the bottom with this title, instead of beside its trigger. */
  sheet?: string;
  /** What the popup hangs from, when that is not the trigger: the box the trigger is in. */
  anchor?: RefObject<HTMLElement | null>;
  className?: string;
};

type Row<T> =
  | { kind: "label"; label: ReactNode; key: string }
  | { kind: "loading"; key: string }
  | { kind: "note"; note: ReactNode; key: string }
  | { kind: "item"; item: T; index: number; key: string };

const LABEL_HEIGHT = 28;
const LOADING_HEIGHT = 96;
const MAX_HEIGHT = 360;
const OVERSCAN = 6;

/**
 * The searchable picker (X41), behind the agent, conversation, topic and
 * bundle pickers. ↑ ↓ move, Enter selects, Esc closes, typing filters.
 * Long lists are windowed, so a thousand rows cost the same as ten.
 */
export function Picker<T>({
  label,
  trigger,
  search,
  header,
  filters,
  sections,
  getKey,
  renderItem,
  onSelect,
  remainder,
  footer,
  onEndReached,
  loading,
  empty,
  open: openProp,
  onOpenChange,
  itemHeight = 45,
  maxHeight = MAX_HEIGHT,
  fill,
  onFieldKeyDown,
  keepSelection,
  width = 340,
  align = "start",
  anchor,
  sheet,
  className,
}: PickerProps<T>) {
  const id = useId();
  const [openState, setOpenState] = useState(false);
  const open = trigger ? (openProp ?? openState) : true;
  const setOpen = (v: boolean) => {
    setOpenState(v);
    onOpenChange?.(v);
  };
  const [active, setActive] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);

  const { rows, items, keys, offsets, heights, height } = useMemo(() => {
    const rows: Row<T>[] = [];
    const items: T[] = [];
    const keys: string[] = [];
    sections.forEach((s, si) => {
      if (!s.items.length && !s.loading && !s.note) return;
      if (s.label) rows.push({ kind: "label", label: s.label, key: `label-${si}` });
      s.items.forEach((item) => {
        const key = getKey(item);
        rows.push({ kind: "item", item, index: items.length, key });
        items.push(item);
        keys.push(key);
      });
      if (s.loading) rows.push({ kind: "loading", key: `loading-${si}` });
      if (s.note) rows.push({ kind: "note", note: s.note, key: `note-${si}` });
    });
    const offsets: number[] = [];
    const heights: number[] = [];
    let y = 0;
    for (const r of rows) {
      const h =
        r.kind === "label" || r.kind === "note"
          ? LABEL_HEIGHT
          : r.kind === "loading"
            ? LOADING_HEIGHT
            : typeof itemHeight === "function"
              ? itemHeight(r.item)
              : itemHeight;
      offsets.push(y);
      heights.push(h);
      y += h;
    }
    return { rows, items, keys, offsets, heights, height: y };
  }, [sections, getKey, itemHeight]);

  const rowHeight = typeof itemHeight === "number" ? itemHeight : 45;

  // New words or a new list start at the top. With `keepSelection`, a list that only changes
  // under the same words leaves the highlight on the same row.
  useEffect(() => setActive(0), [search.value, keepSelection ? null : sections]);
  const activeKey = useRef<string | undefined>(undefined);
  const words = useRef(search.value);
  useEffect(() => {
    if (!keepSelection) return;
    const changed = words.current !== search.value;
    words.current = search.value;
    const at = changed || activeKey.current === undefined ? -1 : keys.indexOf(activeKey.current);
    if (at >= 0) setActive(at);
    else activeKey.current = keys[changed ? 0 : active];
  }, [keys, keepSelection, search.value]);
  useEffect(() => {
    activeKey.current = keys[active];
    // Only a move of the highlight updates what is remembered, not a change of the list.
  }, [active]);

  // Ask for the next page when the end is in view (once per list length).
  const endedAt = useRef(-1);
  useEffect(() => {
    if (!onEndReached || loading || !open) return;
    const el = list.current;
    if (!el) return;
    const atEnd = el.scrollTop + el.clientHeight >= height - 2 * rowHeight;
    if (atEnd && endedAt.current !== items.length) {
      endedAt.current = items.length;
      onEndReached();
    }
  }, [scrollTop, height, items.length, loading, open, onEndReached, rowHeight]);

  // Keep the active row in view.
  useEffect(() => {
    const el = list.current;
    const row = rows.findIndex((r) => r.kind === "item" && r.index === active);
    if (!el || row < 0) return;
    const top = offsets[row];
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + heights[row] > el.scrollTop + el.clientHeight) el.scrollTop = top + heights[row] - el.clientHeight;
  }, [active, rows, offsets, heights]);

  const field = useRef<HTMLInputElement>(null);
  const focusField = !!trigger && (search.autoFocus ?? true);
  useEffect(() => {
    // A finger gets the list first: the keyboard would cover it.
    if (!open || !focusField || !window.matchMedia?.("(pointer: fine)").matches) return;
    // The popup is hidden until it has been placed, and a hidden field can't take the focus.
    const frame = requestAnimationFrame(() => field.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [open, focusField]);

  // Close on a click outside, and on Escape wherever the focus is.
  useEffect(() => {
    // A sheet is a dialog, which closes itself.
    if (!trigger || !open || sheet) return;
    const onDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node) && !inFloating(e.target)) setOpen(false);
    };
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) setOpen(false);
    };
    document.addEventListener("pointerdown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  });

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    onFieldKeyDown?.(e);
    if (e.defaultPrevented) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(items.length - 1, a + 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(0, a - 1));
    } else if (e.key === "Enter" && items[active] !== undefined) {
      e.preventDefault();
      onSelect(items[active]);
      if (trigger) setOpen(false);
    } else if (e.key === "Escape" && trigger) {
      e.preventDefault();
      setOpen(false);
    }
  };

  // A filling list's height isn't known here, so it draws every row.
  const filled = fill || !!sheet;
  const viewport = filled ? height : Math.min(height, maxHeight);
  let first = 0;
  while (first < rows.length - 1 && offsets[first + 1] <= scrollTop) first++;
  let last = first;
  while (last < rows.length - 1 && offsets[last] < scrollTop + viewport) last++;
  const from = Math.max(0, first - OVERSCAN);
  const to = Math.min(rows.length, last + OVERSCAN + 1);
  const listId = `${id}-list`;
  const optionId = (i: number) => `${id}-opt-${i}`;

  const panel = (
    <motion.div
      // The inline panel is page furniture: it does not arrive, so it does not animate.
      {...(trigger && !sheet ? popoverMotion : {})}
      className={cx(
        "flex flex-col overflow-hidden",
        filled ? "min-h-0 w-full flex-1" : "rounded-xl border border-border-strong",
        !filled && (trigger ? "surface-float shadow-popover" : "bg-surface"),
        className,
      )}
      style={filled ? undefined : { width }}
    >
      {header}
      <label className="flex items-center gap-8 border-b border-border px-14 py-12">
        <Icon name="search" size={15} tone="faint" />
        {search.prefix}
        <input
          ref={field}
          autoFocus={!trigger && search.autoFocus}
          role="combobox"
          aria-expanded
          aria-controls={listId}
          aria-activedescendant={items.length ? optionId(active) : undefined}
          aria-label={search.placeholder}
          placeholder={search.placeholder}
          value={search.value}
          onChange={(e) => search.onChange(e.target.value)}
          onKeyDown={onKeyDown}
          className="min-w-0 flex-1 bg-transparent type-body text-fg caret-live outline-none placeholder:text-faint"
        />
        {search.total != null && <span className="type-mono-xs text-faint whitespace-nowrap">{search.total}</span>}
        {search.suffix}
      </label>
      {filters && <div className="flex shrink-0 gap-4 overflow-x-auto px-10 pt-8 *:shrink-0">{filters}</div>}
      <div
        ref={list}
        id={listId}
        role="listbox"
        aria-label={label}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className={cx("relative overflow-y-auto", filled && "min-h-0 flex-1")}
        style={filled ? undefined : { height: viewport }}
      >
        <div style={{ height, position: "relative" }}>
          {rows.slice(from, to).map((r, i) => {
            const at = offsets[from + i];
            if (r.kind === "label") {
              return (
                <div
                  key={r.key}
                  role="presentation"
                  className="absolute inset-x-0 flex items-end px-14 pb-4 type-label uppercase text-faint"
                  style={{ top: at, height: LABEL_HEIGHT }}
                >
                  {r.label}
                </div>
              );
            }
            if (r.kind === "note") {
              return (
                <div
                  key={r.key}
                  role="presentation"
                  className="absolute inset-x-0 flex items-center px-14 type-small text-faint"
                  style={{ top: at, height: LABEL_HEIGHT }}
                >
                  {r.note}
                </div>
              );
            }
            if (r.kind === "loading") {
              return (
                // A listbox may hold only options, so the placeholder is for the eye.
                <Skeleton
                  key={r.key}
                  role="presentation"
                  aria-hidden
                  aria-label={undefined}
                  variant="lines"
                  lines={3}
                  className="absolute inset-x-0 px-14 py-14"
                  style={{ top: at, height: LOADING_HEIGHT }}
                />
              );
            }
            const isActive = r.index === active;
            return (
              <div
                key={r.key}
                id={optionId(r.index)}
                role="option"
                aria-selected={isActive}
                onPointerMove={() => setActive(r.index)}
                onClick={() => {
                  onSelect(r.item);
                  if (trigger) setOpen(false);
                }}
                className={cx("absolute inset-x-0 flex cursor-pointer items-center px-14 transition-colors", isActive && "bg-raised")}
                style={{ top: at, height: heights[from + i] }}
              >
                {renderItem(r.item, { active: isActive, query: search.value })}
              </div>
            );
          })}
        </div>
        {loading && items.length === 0 ? (
          <Skeleton variant="lines" lines={3} className="px-14 py-14" />
        ) : loading ? (
          <div role="status" className="flex justify-center py-10 type-small text-faint">
            Loading…
          </div>
        ) : (
          items.length === 0 &&
          !sections.some((s) => s.loading) &&
          empty && (
            <div role="status" className="flex flex-col items-center gap-4 px-14 py-20 text-center type-small text-muted">
              {empty}
            </div>
          )
        )}
      </div>
      {remainder && <p className="px-14 pt-6 pb-10 type-small text-faint">{remainder}</p>}
      {footer && <div className="flex items-center gap-16 border-t border-border px-14 py-10">{footer}</div>}
    </motion.div>
  );

  if (!trigger) return panel;
  return (
    <div ref={root} className="relative inline-flex">
      {cloneElement(trigger, {
        onClick: () => setOpen(!open),
        "aria-expanded": open,
        "aria-haspopup": "dialog",
      })}
      {sheet ? (
        <SlideOver open={open} side="bottom" title={sheet} onClose={() => setOpen(false)}>
          <div className="flex h-[60dvh] min-h-0 flex-col">{panel}</div>
        </SlideOver>
      ) : (
        <Presence>
          {open && (
            <Floating key="picker" anchor={anchor ?? root} align={align}>
              {panel}
            </Floating>
          )}
        </Presence>
      )}
    </div>
  );
}

/**
 * Bolds what matched, as picker rows do: the part of `text` that holds the query, or the given
 * `ranges`, `[start, end)` in characters.
 */
export function HighlightMatch({ text, query = "", ranges }: { text: string; query?: string; ranges?: readonly (readonly [number, number])[] }) {
  // By code point, so a range counted in characters lands right after an emoji.
  const chars = Array.from(text);
  let marks = ranges;
  if (!marks) {
    const q = query.trim();
    const at = q ? text.toLowerCase().indexOf(q.toLowerCase()) : -1;
    if (at < 0) return <>{text}</>;
    const start = Array.from(text.slice(0, at)).length;
    marks = [[start, start + Array.from(q).length]];
  }
  const parts: ReactNode[] = [];
  let done = 0;
  marks.forEach(([start, end], i) => {
    parts.push(chars.slice(done, start).join(""));
    parts.push(
      <mark key={i} className="bg-transparent font-semibold text-fg">
        {chars.slice(start, end).join("")}
      </mark>,
    );
    done = end;
  });
  parts.push(chars.slice(done).join(""));
  return <>{parts}</>;
}

/** A footer action: "+ Create agent", "All bundles →". */
export function PickerAction({ icon, children, ...rest }: { icon?: "plus"; children: ReactNode } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" className="inline-flex items-center gap-8 rounded-xs type-ui-medium text-fg hover:underline" {...rest}>
      {icon && <Icon name={icon} size={14} />}
      {children}
    </button>
  );
}
