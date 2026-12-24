import { useId, type HTMLAttributes, type ReactNode } from "react";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { NavItem } from "../NavItem/NavItem";

/** The pages in the agent's column: Activity at the top (what it made, when it runs by itself), Connections and Usage at its foot. */
export type EssentialPage = "artifacts" | "tasks" | "triggers" | "connections" | "usage";

/** The pages behind the agent card, in the menu's groups. */
export type MenuPage = "memory" | "skills" | "functions" | "learning" | "config" | "secrets" | "export";

/** The tabs of the Connections page. */
export type ConnectionsTab = "channels" | "addons" | "mcp";

type SidebarPage = { page: EssentialPage; label: string; icon: IconName; group: "activity" | "foot" };

export const ESSENTIALS: SidebarPage[] = [
  { page: "artifacts", label: "Artifacts", icon: "folder", group: "activity" },
  { page: "tasks", label: "Schedule", icon: "calendar", group: "activity" },
  { page: "triggers", label: "Triggers", icon: "radio", group: "activity" },
  { page: "connections", label: "Connections", icon: "connections", group: "foot" },
  { page: "usage", label: "Usage", icon: "usage", group: "foot" },
];

export const MENU_GROUPS: { label: string; pages: { page: MenuPage; label: string; icon: IconName }[] }[] = [
  {
    label: "Capabilities",
    pages: [
      { page: "memory", label: "Memory", icon: "memory" },
      { page: "skills", label: "Skills", icon: "skills" },
      { page: "functions", label: "Functions", icon: "functions" },
      { page: "learning", label: "Learning", icon: "notebook-pen" },
    ],
  },
  {
    label: "Agent",
    pages: [
      { page: "secrets", label: "Secrets", icon: "key" },
      { page: "export", label: "Export", icon: "download" },
      { page: "config", label: "Config", icon: "settings" },
    ],
  },
];

export const CONNECTIONS_TABS: { tab: ConnectionsTab; label: string }[] = [
  { tab: "channels", label: "Channels" },
  { tab: "addons", label: "Addons" },
  { tab: "mcp", label: "MCP" },
];

export type ContextSidebarProps = {
  /** The SidebarAgent (inside its menu's popover). */
  agent: ReactNode;
  active?: EssentialPage;
  /** Pages the person may not see. */
  hiddenPages?: EssentialPage[];
  hrefFor: (page: EssentialPage) => string;
  /** How many things on a page wait for the person; a page without one shows nothing. */
  counts?: Partial<Record<EssentialPage, { value: number; label: string }>>;
  /** A short fact at the end of a row, such as today's spend on Usage. */
  facts?: Partial<Record<EssentialPage, ReactNode>>;
  /** Between Activity and the foot: the session list. It takes the rest of the height and scrolls itself. */
  children?: ReactNode;
} & HTMLAttributes<HTMLElement>;

/**
 * The 256px column beside the rail: the agent, its Activity, what the page puts below them,
 * and Connections and Usage at the foot, parted by space alone.
 */
export function ContextSidebar({ agent, active, hiddenPages, hrefFor, counts, facts, children, className, ...rest }: ContextSidebarProps) {
  const hidden = new Set(hiddenPages);
  const activityId = useId();
  const item = (p: SidebarPage) => (
    <NavItem
      key={p.page}
      icon={p.icon}
      label={p.label}
      href={hrefFor(p.page)}
      active={active === p.page}
      count={counts?.[p.page]?.value}
      countLabel={counts?.[p.page]?.label}
      fact={facts?.[p.page]}
    />
  );
  const activity = ESSENTIALS.filter((p) => p.group === "activity" && !hidden.has(p.page));
  const foot = ESSENTIALS.filter((p) => p.group === "foot" && !hidden.has(p.page));
  return (
    <nav aria-label="Agent" className={cx("flex h-full w-256 shrink-0 flex-col gap-8 bg-shell pr-12 pl-0 pt-32 pb-32", className)} {...rest}>
      <div className="shrink-0">{agent}</div>
      {activity.length > 0 && (
        <div role="group" aria-labelledby={activityId} className="flex shrink-0 flex-col gap-2">
          <div id={activityId} className="flex h-24 items-center px-10 type-mono-xs text-faint">
            Activity
          </div>
          {activity.map(item)}
        </div>
      )}
      {children ?? <div className="flex-1" />}
      {foot.length > 0 && (
        <div className="flex shrink-0 flex-col gap-2 pt-12">
          {foot.map(item)}
        </div>
      )}
    </nav>
  );
}
