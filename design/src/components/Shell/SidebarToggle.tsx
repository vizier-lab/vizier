import { IconButton } from "../IconButton/IconButton";
import { Tooltip } from "../Tooltip/Tooltip";
import { SHELL_SIDEBAR_ID } from "./ShellFrame";

export type SidebarToggleProps = {
  /** The column beside the rail is shut. */
  collapsed: boolean;
  onToggle: () => void;
  /** Shown in the tooltip, e.g. "Ctrl B". */
  shortcut?: string;
};

/**
 * Shuts or opens the column beside the rail. It sits before the page's title (`PageBar`'s `lead`),
 * in the same place whether the column is open or shut.
 */
export function SidebarToggle({ collapsed, onToggle, shortcut }: SidebarToggleProps) {
  const label = collapsed ? "Expand sidebar" : "Collapse sidebar";
  return (
    <Tooltip label={label} shortcut={shortcut} side="bottom">
      <IconButton
        variant="ghost"
        iconSize={18}
        icon={collapsed ? "sidebar-expand" : "sidebar-collapse"}
        aria-label={label}
        aria-expanded={!collapsed}
        aria-controls={SHELL_SIDEBAR_ID}
        onClick={onToggle}
      />
    </Tooltip>
  );
}
