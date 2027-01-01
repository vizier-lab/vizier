import { useEffect, useState, type HTMLAttributes, type ReactNode, type Ref } from "react";
import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { NavItem } from "../NavItem/NavItem";
import { SearchField } from "../SearchField/SearchField";
import { Select } from "../Select/Select";
import { Switch } from "../Switch/Switch";
import type { AppSidebarDescription, AppSidebarEvent, AppSidebarRow } from "./types";

export type AppSidebarHeaderProps = {
  name: string;
  /** The version line. */
  subline: string;
  icon?: string | null;
  picture?: string | null;
  /** The app's menu is open. */
  open: boolean;
  onClick: () => void;
  ref?: Ref<HTMLButtonElement>;
};

/** The app at the top of its sidebar, which opens its menu. Always drawn from the app itself. */
export function AppSidebarHeader({ name, subline, icon, picture, open, onClick, ref }: AppSidebarHeaderProps) {
  return (
    <button
      ref={ref}
      type="button"
      aria-label={`App menu, ${name}`}
      aria-haspopup="menu"
      aria-expanded={open}
      onClick={onClick}
      className={cx("flex min-h-46 w-full shrink-0 items-center gap-10 rounded-md px-8 py-4 text-left transition-colors", open ? "bg-raised" : "hover:bg-surface")}
    >
      <span aria-hidden className="grid size-32 shrink-0 place-items-center rounded-md border border-border-strong key text-fg shadow-key">
        {picture ? (
          <img src={picture} alt="" className="size-full rounded-md object-cover" />
        ) : iconNames.includes(icon as IconName) ? (
          <Icon name={icon as IconName} size={16} />
        ) : (
          <span className="type-ui-medium uppercase">{Array.from(name.trim())[0] ?? "?"}</span>
        )}
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-2">
        <span className="truncate type-body-strong text-fg">{name}</span>
        <span className="truncate type-mono-xs text-faint">{subline}</span>
      </span>
      <Icon name="chevron-down" size={14} tone="faint" />
    </button>
  );
}

export type AppSidebarProps = {
  /** The app and its menu; left out where something else names the app. */
  header?: ReactNode;
  description: AppSidebarDescription;
  /** The page isn't ready: what it said last is shown and can't be pressed. */
  disabled?: boolean;
  onEvent: (event: AppSidebarEvent) => void;
} & Omit<HTMLAttributes<HTMLElement>, "onChange">;

/** An app's sidebar: the app says what is in it, and these are the only things it can say. */
export function AppSidebar({ header, description, disabled, onEvent, className, ...rest }: AppSidebarProps) {
  const { context, search, action, rows = [], groups = [], filters = [], foot = [], status, current } = description;
  // What the person just chose shows at once; the next description has the last word.
  const [chosen, setChosen] = useState<Record<string, boolean | string>>({});
  const [query, setQuery] = useState(search?.value ?? "");
  useEffect(() => setChosen({}), [description]);
  useEffect(() => setQuery(search?.value ?? ""), [search?.value]);

  const row = (r: AppSidebarRow) => (
    <NavItem
      key={r.id}
      icon={r.icon}
      label={r.label}
      fact={r.fact}
      count={r.due}
      countLabel={r.due ? `${r.due} need you` : undefined}
      active={current === r.id}
      disabled={disabled}
      onSelect={() => onEvent({ type: "select", id: r.id })}
    />
  );

  return (
    <nav className={cx("flex h-full min-h-0 flex-col gap-12", className)} {...rest}>
      {header}
      {(context || search) && (
        <div className="flex shrink-0 flex-col gap-8">
          {context && (
            <Select
              aria-label={context.label}
              disabled={disabled}
              value={String(chosen[context.id] ?? context.value)}
              options={context.options}
              onChange={(value) => {
                setChosen((held) => ({ ...held, [context.id]: value }));
                onEvent({ type: "context", id: context.id, value });
              }}
            />
          )}
          {search && (
            <SearchField
              aria-label={search.placeholder}
              placeholder={search.placeholder}
              disabled={disabled}
              value={query}
              onValueChange={(value) => {
                setQuery(value);
                onEvent({ type: "search", value });
              }}
            />
          )}
        </div>
      )}
      {(action || rows.length > 0) && (
        <div className="flex shrink-0 flex-col gap-2">
          {action && row({ icon: "plus", ...action })}
          {rows.map(row)}
        </div>
      )}
      {/* Rows and groups can outgrow the window; the foot stays. */}
      <div className="flex min-h-0 flex-1 flex-col gap-8 overflow-y-auto">
        {groups.map((group) => (
          <div key={group.id} role="group" aria-label={group.label} className="flex flex-col gap-2">
            <div className="flex h-24 shrink-0 items-center justify-between pr-4 pl-10 type-mono-xs text-faint">
              <span className="truncate">{group.label}</span>
              {group.add && (
                <button
                  type="button"
                  aria-label={group.add.label}
                  title={group.add.label}
                  disabled={disabled}
                  onClick={() => onEvent({ type: "add", id: group.add!.id })}
                  className="grid size-24 shrink-0 place-items-center rounded-sm text-muted hover:bg-surface hover:text-fg disabled:opacity-40"
                >
                  <Icon name="plus" size={14} />
                </button>
              )}
            </div>
            {group.rows.map(row)}
          </div>
        ))}
      </div>
      {(filters.length > 0 || foot.length > 0 || status) && (
        <div className="flex shrink-0 flex-col gap-2">
          {filters.map((f) =>
            f.type === "switch" ? (
              <div key={f.id} className="flex h-31 items-center justify-between gap-8 px-10 type-body text-muted">
                <span className="truncate">{f.label}</span>
                <Switch
                  aria-label={f.label}
                  disabled={disabled}
                  checked={Boolean(chosen[f.id] ?? f.value)}
                  onCheckedChange={(value) => {
                    setChosen((held) => ({ ...held, [f.id]: value }));
                    onEvent({ type: "filter", id: f.id, value });
                  }}
                />
              </div>
            ) : (
              <Select
                key={f.id}
                aria-label={f.label}
                disabled={disabled}
                value={String(chosen[f.id] ?? f.value)}
                options={f.options}
                onChange={(value) => {
                  setChosen((held) => ({ ...held, [f.id]: value }));
                  onEvent({ type: "filter", id: f.id, value });
                }}
              />
            ),
          )}
          {foot.map(row)}
          {status && (
            <p role="status" className="truncate px-10 pt-6 type-mono-xs text-faint">
              {status}
            </p>
          )}
        </div>
      )}
    </nav>
  );
}
