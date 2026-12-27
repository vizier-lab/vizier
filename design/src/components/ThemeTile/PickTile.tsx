import type { ButtonHTMLAttributes, ReactNode } from "react";
import { Icon } from "../../icons/Icon";
import { cx } from "../../lib/cx";

export type PickTileProps = {
  name: string;
  /** A second line, such as "Dark only". */
  detail?: string;
  selected?: boolean;
  /** The miniature. */
  children: ReactNode;
} & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "name">;

/** A look to pick: a miniature of it over its name. */
export function PickTile({ name, detail, selected, className, type = "button", children, ...rest }: PickTileProps) {
  return (
    <button
      type={type}
      aria-pressed={selected ?? false}
      className={cx(
        "flex min-w-0 flex-col gap-6 rounded-lg border bg-panel p-6 text-left transition-colors",
        selected ? "border-live" : "border-border hover:border-border-hover",
        className,
      )}
      // A second pixel of edge, drawn so the tile doesn't shift when it is selected.
      style={selected ? { boxShadow: "0 0 0 1px var(--vz-live)" } : undefined}
      {...rest}
    >
      {children}
      <span className="flex min-w-0 flex-col gap-2">
        <span className="flex min-w-0 items-center justify-between gap-4 type-small-medium text-fg">
          <span className="truncate">{name}</span>
          {selected && <Icon name="check" size={13} className="shrink-0 text-live-text" />}
        </span>
        {detail && <span className="truncate type-small text-faint">{detail}</span>}
      </span>
    </button>
  );
}
