import type { HTMLAttributes, ReactNode } from "react";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { NavItem } from "../NavItem/NavItem";

/** The agent's essentials (Artifacts shows only to people who may view them), always one click away; everything else lives in the agent card's menu. */
export type EssentialPage = "memory" | "artifacts" | "tasks" | "triggers" | "skills" | "functions" | "learning";

/** The pages behind the agent card, in the menu's groups. */
export type MenuPage = "channels" | "addons" | "mcp" | "usage" | "secrets" | "config";

export const ESSENTIALS: { page: EssentialPage; label: string; icon: IconName }[] = [
  { page: "memory", label: "Memory", icon: "memory" },
  { page: "artifacts", label: "Artifacts", icon: "folder" },
  { page: "tasks", label: "Schedule", icon: "calendar" },
  { page: "triggers", label: "Triggers", icon: "zap" },
  { page: "skills", label: "Skills", icon: "skills" },
  { page: "functions", label: "Functions", icon: "functions" },
  { page: "learning", label: "Learning", icon: "notebook-pen" },
];

export const MENU_GROUPS: { label: string; pages: { page: MenuPage; label: string; icon: IconName }[] }[] = [
  {
    label: "Connections",
    pages: [
      { page: "channels", label: "Channels", icon: "channels" },
      { page: "addons", label: "Addons", icon: "addons" },
      { page: "mcp", label: "MCP", icon: "mcp" },
    ],
  },
  {
    label: "Running it",
    pages: [
      { page: "usage", label: "Usage", icon: "usage" },
      { page: "secrets", label: "Secrets", icon: "key" },
      { page: "config", label: "Config", icon: "settings" },
    ],
  },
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
  /** Starts a new conversation: a "New" item above the essentials. Omit it to hide the item. */
  onNew?: () => void;
  /** Below the essentials: the session list. It takes the rest of the height and scrolls itself. */
  children?: ReactNode;
} & HTMLAttributes<HTMLElement>;

/** The 208px column beside the rail: the agent, its essentials, and what the page puts below them. */
export function ContextSidebar({ agent, active, hiddenPages, hrefFor, counts, onNew, children, className, ...rest }: ContextSidebarProps) {
  const hidden = new Set(hiddenPages);
  return (
    <nav aria-label="Agent" className={cx("flex h-full w-256 shrink-0 flex-col gap-8 bg-shell pr-12 pl-0 pt-12 pb-14", className)} {...rest}>
      <div className="shrink-0">{agent}</div>
      <div className="flex shrink-0 flex-col gap-2 pt-4">
        {onNew && <NavItem icon="chat-plus" label="New" onSelect={onNew} />}
        {ESSENTIALS.filter((p) => !hidden.has(p.page)).map((p) => (
          <NavItem
            key={p.page}
            icon={p.icon}
            label={p.label}
            href={hrefFor(p.page)}
            active={active === p.page}
            count={counts?.[p.page]?.value}
            countLabel={counts?.[p.page]?.label}
          />
        ))}
      </div>
      {children}
    </nav>
  );
}
