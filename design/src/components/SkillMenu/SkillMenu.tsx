import type { HTMLAttributes } from "react";
import { cx } from "../../lib/cx";
import { HighlightMatch } from "../Picker/Picker";
import { suggestRow, useActiveInView } from "../../lib/suggestList";

export type SkillMenuItem = {
  name: string;
  description: string;
  /** In a Workspace: the member agents that have it, so `/name @` offers only those. */
  agents?: string[];
  /** Where it comes from, when that is worth saying: "project". Two skills can share a name. */
  source?: string;
};

export type SkillMenuProps = {
  /** Skills matching what was typed after "/". */
  items: SkillMenuItem[];
  query: string;
  /** Index of the highlighted row. */
  active: number;
  onPick: (item: SkillMenuItem) => void;
  /** The pointer moved onto a row: it takes the highlight from the keys. */
  onActiveChange?: (index: number) => void;
  /** Rows a thumb can hit. */
  touch?: boolean;
  /** The composer's text field controls this list via aria-activedescendant. */
  id: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "id">;

/**
 * The slash menu (X33): built-in commands and the agent's skills, filtered as you type. The
 * composer opens it inside its box, so it draws no frame, and owns the keys (↑ ↓ Tab Enter).
 */
export function SkillMenu({ items, query, active, onPick, onActiveChange, touch, id, className, ...rest }: SkillMenuProps) {
  const list = useActiveInView(active, items.length);
  return (
    <div className={cx("flex min-h-0 flex-col", className)} {...rest}>
      {items.length === 0 ? (
        <p id={id} role="status" className="px-14 py-12 type-small text-muted">
          No skill matches “/{query}”. Enter sends it as a message.
        </p>
      ) : (
        // One grid for every row, so the descriptions share a column instead of each row
        // starting where its own name ends. Capped and scrolling, as the mention menu is.
        <div
          ref={list}
          id={id}
          role="listbox"
          aria-label="Commands and skills"
          className="relative grid max-h-240 grid-cols-[max-content_minmax(0,1fr)] gap-x-10 overflow-y-auto p-6"
        >
          {items.map((s, i) => (
            <div
              key={`${s.source ?? ""}/${s.name}`}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === active}
              // The text field keeps the focus; the pick waits for the click, so a finger can scroll.
              onPointerDown={(e) => e.preventDefault()}
              onMouseDown={(e) => e.preventDefault()}
              onPointerMove={() => i !== active && onActiveChange?.(i)}
              onClick={() => onPick(s)}
              className={cx("col-span-2 grid grid-cols-subgrid", suggestRow(i === active, touch))}
            >
              <span className="whitespace-nowrap type-code-medium text-fg">
                /<HighlightMatch text={s.name} query={query} />
              </span>
              {/* A phone shows the names alone: twenty characters of clipped prose is noise. */}
              <span className="flex min-w-0 items-baseline gap-8 max-sm:hidden">
                <span className="min-w-0 truncate type-small text-muted">{s.description}</span>
                {s.source && <span className="ml-auto shrink-0 type-mono-xs text-faint">{s.source}</span>}
                {s.agents && s.agents.length > 0 && (
                  <span className="ml-auto shrink-0 type-mono-xs text-faint">{s.agents.map((a) => `@${a}`).join(" ")}</span>
                )}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
