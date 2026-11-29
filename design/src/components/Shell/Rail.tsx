import { useEffect, useId, useRef, useState, type HTMLAttributes, type MouseEvent, type ReactNode, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { motion, Reorder } from "motion/react";
import { Sigil } from "../../brand/Sigil/Sigil";
import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";
import type { AgentState } from "../Status/Status";
import { Presence } from "../../lib/Motion";
import { RailAgentMenu, type RailAgentPage } from "./RailAgentMenu";
import { RailCreateDialog } from "./RailCreateDialog";
import { SHELL_SIDEBAR_ID } from "./ShellFrame";
import { StatusDot } from "./StatusDot";

export type RailAgent = {
  /** Left out for an agent, which is what a tile is unless it says otherwise. */
  kind?: "agent";
  agentId: string;
  name: string;
  state: AgentState;
  href: string;
  /** The agent's own picture, when it has one. */
  imageSrc?: string;
  /** Being created: the tile is busy, not yet a link, and shows a scrim with a spinner. */
  pending?: boolean;
  /** Replies not yet read in this person's chats; a count on the tile's corner. */
  unread?: number;
  /** Pages this person may not see of this agent, in its right-click menu. */
  hiddenPages?: readonly RailAgentPage[];
  /** Shown there but not reachable. */
  disabledPages?: readonly RailAgentPage[];
};

/** An agent app's tile (spec 072). */
export type RailApp = {
  kind: "app";
  appId: string;
  name: string;
  /** An icon of the set, by name; an unknown or missing one shows the name's first letter. */
  icon?: string | null;
  href: string;
  /** The count the app set, plus unread replies in its chats. */
  count?: number;
  /** No version yet: a dashed tile. */
  draft?: boolean;
  /** It has no driver: an amber dot. */
  noDriver?: boolean;
};

/** One tile of the rail. */
export type RailItem = RailAgent | RailApp;

/** A tile's key in its list and in a reorder: `agent:<id>` or `app:<id>`. */
export function railKey(item: RailItem): string {
  return item.kind === "app" ? `app:${item.appId}` : `agent:${item.agentId}`;
}

/** One of the rail's two sections: the agents, or the apps. */
export type RailSection = "agents" | "apps";

/** One choice of the "+" dialog. */
export type RailCreateChoice = {
  id: string;
  label: string;
  /** What choosing it does, in a line under the label. */
  hint: string;
  icon: IconName;
  onSelect: () => void;
};

export type RailProps = {
  homeHref: string;
  homeActive?: boolean;
  /** The agents' tiles, in the order they are shown. */
  agents: RailAgent[];
  /** The apps' tiles, in the order they are shown. */
  apps: RailApp[];
  /** The agent whose pages are open; its tile carries the marker. */
  activeAgentId?: string;
  /** The app open; its tile carries the marker. */
  activeAppId?: string;
  /**
   * Called with the section's tiles' `railKey` in their new order when a tile is dropped, or moved
   * with Alt+↑ or Alt+↓ while it has the focus. Tiles can be moved when it is set.
   */
  onReorder?: (section: RailSection, keys: string[]) => void;
  /** The dashed "+" after the tiles; omit it for people who may not create one. */
  addHref?: string;
  addActive?: boolean;
  /** The same "+" as a button opening a dialog of these choices. Used in place of `addHref` when set. */
  createChoices?: RailCreateChoice[];
  /** The label of that "+". */
  createLabel?: string;
  settingsHref: string;
  settingsActive?: boolean;
  /** The light and dark switch; omit it when the current look has only one of them. */
  onToggleTheme?: () => void;
  /** Shuts or opens the column beside the rail; omit it on pages that have no column to shut. */
  sidebarToggle?: {
    collapsed: boolean;
    onToggle: () => void;
    /** Shown in the tooltip, e.g. "Ctrl B". */
    shortcut?: string;
  };
  /** Right-clicking an agent's tile opens a menu of its pages; omit it to leave the browser's own menu. */
  agentMenu?: {
    /** The page open, for the agent named by `activeAgentId`. */
    activePage?: RailAgentPage;
    onNew: (agentId: string) => void;
    onSelect: (agentId: string, page: RailAgentPage) => void;
  };
  /** The avatar menu at the foot. */
  user: ReactNode;
} & HTMLAttributes<HTMLElement>;



/**
 * A label to the right of a rail control. It is drawn on the body with fixed coordinates, because
 * the rail scrolls and the sidebar beside it would otherwise paint over it.
 */
function RailTip({ label, muted, children }: { label: string; /** Something open beside the control would sit under it. */ muted?: boolean; children: ReactNode }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const show = () => {
    const r = ref.current?.getBoundingClientRect();
    if (r) setAt({ x: r.right + 8, y: r.top + r.height / 2 });
  };
  return (
    <span ref={ref} className="inline-flex" onMouseEnter={show} onMouseLeave={() => setAt(null)} onFocus={show} onBlur={() => setAt(null)}>
      {children}
      {at &&
        !muted &&
        createPortal(
          <span
            role="tooltip"
            style={{ position: "fixed", left: at.x, top: at.y, transform: "translateY(-50%)", zIndex: 70 }}
            className="pointer-events-none rounded-md bg-ink px-8 py-4 type-small whitespace-nowrap text-ground shadow-popover"
          >
            {label}
          </span>,
          document.body,
        )}
    </span>
  );
}

const TILE = "relative grid size-42 shrink-0 place-items-center rounded-lg transition-colors duration-[var(--vz-duration-base)]";

/** The marker that tells which tile is open. One element shared by all tiles, so it slides. */
function Marker({ id }: { id: string }) {
  return (
    <motion.span
      layoutId={id}
      aria-hidden
      className="absolute top-1/2 -left-8 h-22 w-2 -translate-y-1/2 rounded-pill bg-fg"
      transition={{ duration: motionDurations.base, ease: motionEases.standard }}
    />
  );
}

/** A count on a tile's top corner. The tile's accessible name says it too. */
function UnreadBadge({ count }: { count: number }) {
  return (
    <span
      aria-hidden
      className="absolute -top-4 -right-4 grid h-16 min-w-16 place-items-center rounded-pill bg-rank-text px-4 type-mono-xs-medium text-shell ring-2 ring-shell"
    >
      {count > 99 ? "99+" : count}
    </span>
  );
}

function RailLink({ label, href, active, marker, children, className, onClick, onContextMenu, menuOpen }: {
  onClick?: (e: MouseEvent) => void;
  onContextMenu?: (e: MouseEvent<HTMLElement>) => void;
  /** Its right-click menu is open. Left out for a link that has none. */
  menuOpen?: boolean;
  label: string;
  href: string;
  active?: boolean;
  marker?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <RailTip label={label} muted={menuOpen}>
      <a
        href={href}
        aria-label={label}
        aria-current={active ? "page" : undefined}
        aria-haspopup={onContextMenu ? "menu" : undefined}
        aria-expanded={onContextMenu ? !!menuOpen : undefined}
        draggable={false}
        onClick={onClick}
        onContextMenu={onContextMenu}
        className={cx(TILE, className)}
      >
        {active && marker && <Marker id={marker} />}
        {children}
      </a>
    </RailTip>
  );
}

function RailButton({ icon, label, tip, active, href, onSelect, expanded, controls }: {
  icon: IconName;
  label: string;
  /** The tooltip, when it says more than the name. */
  tip?: string;
  active?: boolean;
  href?: string;
  onSelect?: () => void;
  expanded?: boolean;
  controls?: string;
}) {
  const cls = cx(
    "grid size-42 shrink-0 place-items-center rounded-lg transition-colors duration-[var(--vz-duration-base)]",
    active ? "bg-ink text-ground" : "text-muted hover:bg-surface hover:text-fg",
  );
  return (
    <RailTip label={tip ?? label}>
      {href !== undefined ? (
        <a href={href} aria-label={label} aria-current={active ? "page" : undefined} className={cls}>
          <Icon name={icon} size={18} />
        </a>
      ) : (
        <button type="button" aria-label={label} aria-expanded={expanded} aria-controls={controls} onClick={onSelect} className={cls}>
          <Icon name={icon} size={18} />
        </button>
      )}
    </RailTip>
  );
}

/**
 * The narrow strip at the left edge of the app: Home, a section of agent tiles, a section of app
 * tiles, and at the foot the theme, settings and the person. Choosing a tile opens that agent's
 * pages in the context sidebar beside it.
 */
export function Rail({
  homeHref,
  homeActive,
  agents,
  apps,
  activeAgentId,
  activeAppId,
  onReorder,
  addHref,
  addActive,
  createChoices,
  createLabel = "Create",
  settingsHref,
  settingsActive,
  onToggleTheme,
  sidebarToggle,
  agentMenu,
  user,
  className,
  ...rest
}: RailProps) {
  const marker = useId();
  // The order shown while a tile is dragged; it follows the tiles given whenever they change.
  const agentKeys = agents.map((a) => `agent:${a.agentId}`);
  const appKeys = apps.map((a) => `app:${a.appId}`);
  const [order, setOrder] = useState<Record<RailSection, string[]>>({ agents: agentKeys, apps: appKeys });
  const key = `${agentKeys.join("\u0000")}\u0001${appKeys.join("\u0000")}`;
  // The order as it stands after a drop, which the drag's end reads: the state it set is not in the
  // handler's hands yet.
  const latest = useRef(order);
  useEffect(() => {
    const next = { agents: agentKeys, apps: appKeys };
    latest.current = next;
    setOrder(next);
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  // A drop is not a click: the link under the pointer must not open.
  const dragged = useRef(false);
  const byKey = new Map<string, RailItem>([
    ...agents.map((a) => [railKey(a), a] as const),
    ...apps.map((a) => [railKey(a), a] as const),
  ]);
  // Whose right-click menu is open, and the tile it hangs from.
  const [menuFor, setMenuFor] = useState<string>();
  const menuAnchor = useRef<HTMLElement | null>(null);
  const menuAgent = menuFor ? agents.find((a) => a.agentId === menuFor) : undefined;
  const [creating, setCreating] = useState(false);
  // What the last keyboard move did, for a screen reader.
  const [moved, setMoved] = useState("");

  /** Put a section's tiles in a new order, and remember it for the drag that made it. */
  const setSectionOrder = (section: RailSection, next: string[]) => {
    const all = { ...latest.current, [section]: next };
    latest.current = all;
    setOrder(all);
  };

  /** Move a tile one place within its own section, past nothing that is still being created. */
  const move = (section: RailSection, id: string, by: -1 | 1) => {
    const list = latest.current[section];
    const from = list.indexOf(id);
    const to = from + by;
    if (from < 0 || to < 0 || to >= list.length) return;
    const other = byKey.get(list[to]);
    if (other && other.kind !== "app" && other.pending) return;
    const next = [...list];
    next.splice(from, 1);
    next.splice(to, 0, id);
    setSectionOrder(section, next);
    onReorder?.(section, next);
    setMoved(`${byKey.get(id)?.name ?? "Tile"} moved to place ${to + 1} of ${next.length}`);
  };

  const appTile = (app: RailApp) => {
    const known = iconNames.includes(app.icon as IconName);
    const label = [app.name, app.draft ? "draft" : undefined, app.noDriver ? "no driver" : undefined, app.count ? `${app.count} new` : undefined]
      .filter(Boolean)
      .join(", ");
    return (
      <RailLink
        label={label}
        href={app.href}
        active={app.appId === activeAppId}
        marker={marker}
        className={cx(
          "text-fg",
          app.draft ? "border border-dashed border-border-strong text-muted" : "bg-surface hover:bg-raised",
        )}
        onClick={(e) => dragged.current && e.preventDefault()}
      >
        {known ? (
          <Icon name={app.icon as IconName} size={18} />
        ) : (
          <span aria-hidden className="type-ui-medium uppercase">
            {Array.from(app.name.trim())[0] ?? "?"}
          </span>
        )}
        {app.count ? <UnreadBadge count={app.count} /> : null}
        {app.noDriver && <span aria-hidden className="absolute right-1 bottom-1 size-8 rounded-pill bg-retrying ring-2 ring-shell" />}
      </RailLink>
    );
  };
  const agentTile = (a: RailAgent) =>
    a.pending ? (
      // Not a link yet: there is nowhere to go until the agent exists. The scrim keeps its sigil
      // visible (it is already drawn from the id) while the spinner says the work is still running.
      <RailTip label={`Creating ${a.name}`}>
        <div
          aria-busy="true"
          aria-label={`Creating ${a.name}`}
          className={cx(TILE, "rounded-md border border-dashed border-border-strong")}
        >
          <Sigil size="rail" agentId={a.agentId} image={a.imageSrc} />
          <span aria-hidden className="absolute inset-0 grid place-items-center rounded-md bg-shell/70">
            <span className="size-24 animate-spin rounded-pill border-[3px] border-border-strong border-t-live motion-reduce:animate-none" />
          </span>
        </div>
      </RailTip>
    ) : (
      <RailLink
        label={a.unread ? `${a.name}, ${a.unread} unread` : a.name}
        href={a.href}
        active={a.agentId === activeAgentId}
        marker={marker}
        className="rounded-md hover:opacity-90"
        onClick={(e) => dragged.current && e.preventDefault()}
        menuOpen={agentMenu ? menuFor === a.agentId : undefined}
        onContextMenu={
          agentMenu
            ? (e) => {
                e.preventDefault();
                menuAnchor.current = e.currentTarget;
                setMenuFor(a.agentId);
              }
            : undefined
        }
      >
        <Sigil size="rail" agentId={a.agentId} image={a.imageSrc} live={a.state === "live" || a.state === "running"} />
        {a.unread ? <UnreadBadge count={a.unread} /> : null}
        <StatusDot state={a.state} />
      </RailLink>
    );

  /** One section's tiles: a plain list, or a reorder group when they can be moved. */
  const sectionList = (section: RailSection, tiles: RailItem[], render: (item: RailItem) => ReactNode) => {
    const keys = order[section];
    if (!onReorder) {
      return (
        <ul className="m-0 flex list-none flex-col items-center gap-10 p-0">
          {tiles.map((item) => (
            <li key={railKey(item)} className="relative">
              {render(item)}
            </li>
          ))}
        </ul>
      );
    }
    return (
      <Reorder.Group
        axis="y"
        values={keys}
        onReorder={(next) => {
          setSectionOrder(section, next);
          onReorder?.(section, next);
        }}
        className="m-0 flex list-none flex-col items-center gap-10 p-0"
      >
        {keys.map((id) => {
          const item = byKey.get(id);
          if (!item) return null;
          // A tile that is still being created is not dragged: it has no place in the order yet.
          if (item.kind !== "app" && item.pending) {
            return (
              <li key={id} className="relative">
                {render(item)}
              </li>
            );
          }
          return (
            <Reorder.Item
              key={id}
              value={id}
              className="relative cursor-grab active:cursor-grabbing"
              whileDrag={{ scale: 1.08, zIndex: 5 }}
              onDragStart={() => (dragged.current = true)}
              onDragEnd={() => {
                onReorder?.(section, latest.current[section]);
                setTimeout(() => (dragged.current = false), 0);
              }}
              aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
              onKeyDown={(e: KeyboardEvent<HTMLLIElement>) => {
                if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
                e.preventDefault();
                const focused = document.activeElement as HTMLElement | null;
                move(section, id, e.key === "ArrowUp" ? -1 : 1);
                // The tile moved with the focus in it: keep it there.
                requestAnimationFrame(() => focused?.focus());
              }}
            >
              {render(item)}
            </Reorder.Item>
          );
        })}
      </Reorder.Group>
    );
  };

  return (
    <nav aria-label={apps.length ? "Agents and apps" : "Agents"} className={cx("flex h-full w-66 shrink-0 flex-col items-center gap-10 bg-shell pt-16 pb-14", className)} {...rest}>
      <RailLink label="Home" href={homeHref} active={homeActive} marker={marker} className={cx("rounded-lg", homeActive ? "bg-surface text-fg" : "text-muted hover:bg-surface hover:text-fg")}>
        <Icon name="home" size={20} />
      </RailLink>
      <span aria-hidden className="h-px w-22 bg-border-hover" />
      {/* The list clips where it scrolls: this room keeps a first tile's badge, which stands 6px
          above the tile with its ring, inside it without moving anything. */}
      <div className="-mt-6 flex min-h-0 w-full flex-1 flex-col items-center gap-10 overflow-y-auto overflow-x-clip pt-6 [scrollbar-width:none]">
        {sectionList("agents", agents, (item) => agentTile(item as RailAgent))}
        {apps.length > 0 && (
          <>
            {agents.length > 0 && <span aria-hidden className="h-px w-22 bg-border-hover" />}
            {sectionList("apps", apps, (item) => appTile(item as RailApp))}
          </>
        )}
        {onReorder && (
          <span role="status" className="sr-only">
            {moved}
          </span>
        )}
        {createChoices ? (
          <RailTip label={createLabel}>
            <button
              type="button"
              aria-label={createLabel}
              aria-haspopup="dialog"
              aria-expanded={creating}
              onClick={() => setCreating(true)}
              className={cx(
                TILE,
                "border text-muted hover:text-fg",
                creating ? "border-border-hover bg-surface text-fg" : "border-border-strong hover:border-border-hover",
              )}
            >
              <Icon name="plus" size={16} />
            </button>
          </RailTip>
        ) : addHref !== undefined ? (
          <RailLink
            label="New agent"
            href={addHref}
            active={addActive}
            className={cx(
              "border text-muted",
              addActive ? "border-ink bg-ink text-ground" : "border-border-strong hover:border-border-hover hover:text-fg",
            )}
          >
            <Icon name="plus" size={16} />
          </RailLink>
        ) : null}
      </div>
      <div className="flex flex-col items-center">
        {/* First in a group anchored to the foot, so Theme and Settings don't move when it comes and goes. */}
        {sidebarToggle && (
          <RailButton
            icon={sidebarToggle.collapsed ? "sidebar-expand" : "sidebar-collapse"}
            label={sidebarToggle.collapsed ? "Expand sidebar" : "Collapse sidebar"}
            tip={`${sidebarToggle.collapsed ? "Expand sidebar" : "Collapse sidebar"}${sidebarToggle.shortcut ? ` (${sidebarToggle.shortcut})` : ""}`}
            onSelect={sidebarToggle.onToggle}
            expanded={!sidebarToggle.collapsed}
            controls={SHELL_SIDEBAR_ID}
          />
        )}
        {onToggleTheme &&<RailButton icon="theme" label="Theme" onSelect={onToggleTheme} />}
        <RailButton icon="settings" label="Settings" href={settingsHref} active={settingsActive} />
      </div>
      <span aria-hidden className="h-px w-22 bg-border" />
      {user}
      {createChoices && (
        <RailCreateDialog
          open={creating}
          label={createLabel}
          choices={createChoices}
          onClose={() => setCreating(false)}
        />
      )}
      <Presence>
        {agentMenu && menuAgent && (
          <RailAgentMenu
            key={menuAgent.agentId}
            anchor={menuAnchor}
            name={menuAgent.name}
            active={menuAgent.agentId === activeAgentId ? agentMenu.activePage : undefined}
            hiddenPages={menuAgent.hiddenPages}
            disabledPages={menuAgent.disabledPages}
            onNew={() => agentMenu.onNew(menuAgent.agentId)}
            onSelect={(page) => agentMenu.onSelect(menuAgent.agentId, page)}
            onClose={() => setMenuFor(undefined)}
          />
        )}
      </Presence>
    </nav>
  );
}
