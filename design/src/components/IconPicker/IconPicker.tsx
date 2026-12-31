import { useRef, type HTMLAttributes, type KeyboardEvent } from "react";
import { Icon } from "../../icons/Icon";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";

export type IconPickerProps = {
  "aria-label": string;
  /** The icons offered, in order. The cell before them is "no icon". */
  icons: IconName[];
  /** The chosen icon; null is no icon. */
  value: IconName | null;
  onChange: (value: IconName | null) => void;
  /** Shown in the "no icon" cell: what a tile without an icon reads as. */
  letter: string;
} & Omit<HTMLAttributes<HTMLDivElement>, "onChange">;

const spoken = (icon: IconName) => icon.replace(/-/g, " ");

/**
 * One icon of a short set, or none, which shows a first letter. A radio group: ← → ↑ ↓ choose
 * the neighbour, Home and End the ends, and Tab leaves it.
 */
export function IconPicker({ icons, value, onChange, letter, className, ...rest }: IconPickerProps) {
  const cells = useRef<(HTMLButtonElement | null)[]>([]);
  const choices: (IconName | null)[] = [null, ...icons];
  const chosen = Math.max(0, choices.indexOf(value));

  const move = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    const to = e.key === "Home" ? 0 : e.key === "End" ? choices.length - 1 : step && chosen + step;
    if (to === undefined) return;
    e.preventDefault();
    const next = (to + choices.length) % choices.length;
    onChange(choices[next]);
    cells.current[next]?.focus();
  };

  return (
    <div role="radiogroup" onKeyDown={move} className={cx("flex flex-wrap gap-8", className)} {...rest}>
      {choices.map((icon, i) => (
        <button
          key={icon ?? "none"}
          ref={(el) => {
            cells.current[i] = el;
          }}
          type="button"
          role="radio"
          aria-checked={i === chosen}
          aria-label={icon ? spoken(icon) : "No icon, show the first letter"}
          title={icon ? spoken(icon) : "No icon"}
          tabIndex={i === chosen ? 0 : -1}
          onClick={() => onChange(icon)}
          className={cx(
            "grid size-36 place-items-center rounded-md border transition-colors",
            i === chosen ? "translate-y-1 border-fg well text-fg shadow-well" : "border-border-strong key text-muted shadow-key hover:bg-raised hover:text-fg",
          )}
        >
          {icon ? <Icon name={icon} size={16} /> : <span aria-hidden className="type-ui-medium uppercase">{letter}</span>}
        </button>
      ))}
    </div>
  );
}
