import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { ListItem, type ListItemProps } from "../ListItem/ListItem";

export type AppRowProps = {
  name: string;
  /** An icon of the set, by name; an unknown or missing one shows the name's first letter. */
  icon?: string | null;
  /** The person's own picture, shown instead of the icon: a URL. */
  picture?: string | null;
  /** Its driver, "draft", or why it has none. */
  detail?: string;
  /** It has no driver: the detail reads amber. */
  noDriver?: boolean;
  /** The app's count and unread replies. */
  count?: number;
} & Omit<ListItemProps, "title" | "subtitle" | "leading" | "trailing">;

/** An agent app in the phone's lists, shaped like an `AgentRow` beside it. */
export function AppRow({ name, icon, picture, detail, noDriver, count, ...rest }: AppRowProps) {
  const known = iconNames.includes(icon as IconName);
  return (
    <ListItem
      shape="flush"
      leading={
        <span aria-hidden className="grid size-32 shrink-0 place-items-center rounded-lg bg-surface text-fg">
          {picture ? (
            <img src={picture} alt="" className="size-full rounded-[inherit] object-cover" />
          ) : known ? (
            <Icon name={icon as IconName} size={16} />
          ) : (
            <span className="type-ui-medium uppercase">{Array.from(name.trim())[0] ?? "?"}</span>
          )}
        </span>
      }
      title={<span className="type-body-strong">{name}</span>}
      subtitle={detail ? <span className={cx("type-mono-xs", noDriver ? "text-retrying" : "text-faint")}>{detail}</span> : undefined}
      trailing={
        <span className="flex items-center gap-8">
          {!!count && (
            <span className="grid h-16 min-w-16 place-items-center rounded-pill bg-rank-text px-4 type-mono-xs-medium text-shell">
              <span aria-hidden>{count > 99 ? "99+" : count}</span>
              <span className="sr-only">{count} new</span>
            </span>
          )}
          <Icon name="chevron-right" size={15} tone="faint" />
        </span>
      }
      {...rest}
    />
  );
}
