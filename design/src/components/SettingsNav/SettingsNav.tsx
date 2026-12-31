import type { HTMLAttributes } from "react";
import type { IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { NavItem } from "../NavItem/NavItem";
import { NavSection } from "../NavSection/NavSection";

export type SettingsPage = "profile" | "appearance" | "shortcuts" | "api-keys" | "agent-changes" | "providers" | "users" | "roles" | "cleanup" | "channels" | "addons" | "mcp" | "secrets" | "plugins";

const GROUPS: { label: string; pages: { page: SettingsPage; label: string; icon: IconName }[] }[] = [
  {
    label: "Account",
    pages: [
      { page: "profile", label: "Profile", icon: "user" },
      { page: "appearance", label: "Appearance", icon: "theme" },
      { page: "shortcuts", label: "Shortcuts", icon: "keyboard" },
      { page: "api-keys", label: "API keys", icon: "key" },
      { page: "agent-changes", label: "Agent changes", icon: "history" },
    ],
  },
  {
    label: "Administration",
    pages: [
      { page: "providers", label: "Providers", icon: "cloud" },
      { page: "users", label: "Users", icon: "users" },
      { page: "roles", label: "Roles", icon: "shield" },
      { page: "plugins", label: "Plugins", icon: "package" },
      { page: "cleanup", label: "Cleanup", icon: "broom" },
    ],
  },
  {
    label: "Connections",
    pages: [
      { page: "channels", label: "Channels", icon: "chat" },
      { page: "addons", label: "Addons", icon: "addons" },
      { page: "mcp", label: "MCP servers", icon: "mcp" },
      { page: "secrets", label: "Global secrets", icon: "key" },
    ],
  },
];

export type SettingsNavProps = {
  active: SettingsPage;
  hrefFor: (page: SettingsPage) => string;
  /** Administration shows only to people who may administer. */
  showAdministration?: boolean;
  /** What every agent on the install may use, for people who decide that. */
  showIntegrations?: boolean;
  /** The secrets that global MCP servers use, for people who manage those. */
  showGlobalSecrets?: boolean;
  /** Cleanup of old conversations, under Administration, for people whose role has it, even
   * when they see nothing else there. */
  showCleanup?: boolean;
  /** Installing plugins, for people whose role has it. */
  showPlugins?: boolean;
} & HTMLAttributes<HTMLElement>;

/** The Settings rail. */
export function SettingsNav({ active, hrefFor, showAdministration = true, showIntegrations = true, showGlobalSecrets = true, showCleanup = true, showPlugins = true, className, ...rest }: SettingsNavProps) {
  const shown = (group: string, page: SettingsPage) => {
    if (page === "cleanup") return showCleanup;
    if (page === "secrets") return showGlobalSecrets;
    if (page === "plugins") return showPlugins;
    if (group === "Administration") return showAdministration;
    if (group === "Connections") return showIntegrations;
    return true;
  };
  const groups = GROUPS.map((g) => ({ ...g, pages: g.pages.filter((p) => shown(g.label, p.page)) })).filter((g) => g.pages.length > 0);
  return (
    <nav aria-label="Settings" className={cx("flex h-full w-256 shrink-0 flex-col gap-4 bg-shell pr-12 pl-0 pt-32", className)} {...rest}>
      <h2 className="flex h-52 items-center px-14 type-title text-fg">Settings</h2>
      {groups.map((g) => (
        <NavSection key={g.label} label={g.label}>
          {g.pages.map((p) => (
            <NavItem key={p.page} icon={p.icon} label={p.label} href={hrefFor(p.page)} active={active === p.page} />
          ))}
        </NavSection>
      ))}
    </nav>
  );
}
