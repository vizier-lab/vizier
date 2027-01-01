import { useRef, useState, type HTMLAttributes, type KeyboardEvent } from "react";
import { appIcons } from "../../icons/apps";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { SearchField } from "../SearchField/SearchField";

export type IconPickerProps = {
  "aria-label": string;
  /** The icons offered, by group. */
  groups?: typeof appIcons;
  /** The chosen icon; null is no icon (the first letter), undefined is nothing chosen here. */
  value: IconName | null | undefined;
  onChange: (value: IconName | null) => void;
  /** Shown in the "no icon" cell: what a tile without an icon reads as. */
  letter: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

const spoken = (icon: IconName) => icon.replace(/-/g, " ");

/**
 * One icon of many, or none, which shows a first letter: a search over names, other words and
 * groups above a radio group, where ← → ↑ ↓ choose the neighbour, Home and End the ends, and Tab
 * leaves it.
 */
export function IconPicker({ groups = appIcons, value, onChange, letter, className, "aria-label": label, ...rest }: IconPickerProps) {
  const [query, setQuery] = useState("");
  const grid = useRef<HTMLDivElement>(null);
  const words = query.trim().toLowerCase();
  const shown = groups
    .map(({ group, icons }) => ({
      group,
      icons: icons.filter((i) => !words || `${spoken(i.name)} ${i.words} ${group}`.toLowerCase().includes(words)).map((i) => i.name),
    }))
    .filter((g) => g.icons.length);
  const choices: (IconName | null)[] = [...(words ? [] : [null]), ...shown.flatMap((g) => g.icons)];
  const chosen = value === undefined ? -1 : choices.indexOf(value);
  const total = groups.reduce((n, g) => n + g.icons.length, 0);

  const move = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    const at = Math.max(chosen, 0);
    const to = e.key === "Home" ? 0 : e.key === "End" ? choices.length - 1 : step && at + step;
    if (to === undefined || !choices.length) return;
    e.preventDefault();
    const next = (to + choices.length) % choices.length;
    onChange(choices[next]);
    grid.current?.querySelectorAll<HTMLElement>('[role="radio"]')[next]?.focus();
  };

  const cell = (icon: IconName | null) => {
    const at = choices.indexOf(icon);
    const on = at === chosen;
    return (
      <button
        key={icon ?? "letter"}
        type="button"
        role="radio"
        aria-checked={on}
        aria-label={icon ? spoken(icon) : "No icon, show the first letter"}
        title={icon ? spoken(icon) : "First letter"}
        tabIndex={on || (chosen < 0 && at === 0) ? 0 : -1}
        onClick={() => onChange(icon)}
        className={cx(
          "grid size-36 place-items-center rounded-md border transition-colors",
          on ? "translate-y-1 border-fg well text-fg shadow-well" : "border-border-strong key text-muted shadow-key hover:bg-raised hover:text-fg",
        )}
      >
        {icon ? <Icon name={icon} size={16} /> : <span aria-hidden className="type-ui-medium uppercase">{letter}</span>}
      </button>
    );
  };

  return (
    <div className={cx("flex flex-col gap-10", className)} {...rest}>
      <SearchField aria-label="Search icons" placeholder={`Search ${total} icons`} value={query} onValueChange={setQuery} />
      <div ref={grid} role="radiogroup" aria-label={label} onKeyDown={move} className="flex h-292 flex-col gap-12 overflow-y-auto pb-4">
        {!words && <div className="flex">{cell(null)}</div>}
        {shown.map(({ group, icons }) => (
          <div key={group} className="flex flex-col gap-6">
            <span className="type-small text-faint">{group}</span>
            <div className="flex flex-wrap gap-8">{icons.map(cell)}</div>
          </div>
        ))}
        {!shown.length && <p className="type-small text-faint">No icon by that name. Try another word, or upload a picture.</p>}
      </div>
    </div>
  );
}
