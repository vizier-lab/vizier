import { useEffect, useId, useRef, useState, type HTMLAttributes, type MouseEvent, type PointerEvent as ReactPointerEvent, type ReactNode, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { motion } from "motion/react";
import { Sigil, SIGIL_SIZES } from "../../brand/Sigil/Sigil";
import { SigilArrival } from "../../brand/Sigil/SigilArrival";
import { DotGrid } from "../DotGrid/DotGrid";
import { Icon } from "../../icons/Icon";
import { iconNames, type IconName } from "../../icons/map";
import { cx } from "../../lib/cx";
import { motionDurations, motionEases } from "../../tokens/tokens";
import type { AgentState } from "../Status/Status";
import { Presence } from "../../lib/Motion";
import { usePortraits } from "../AgentPortrait/AgentPortraits";
import { RailAgentMenu, type RailAgentPage } from "./RailAgentMenu";
import { FolderFace, folderLabel, folderUnread } from "./RailFolder";
import { DropField } from "../DropZone/DropField";
import { hit, type DragTarget, type Drop } from "./railDrag";
import { RailTileMenu } from "./RailTileMenu";
import { RailCreateDialog } from "./RailCreateDialog";
import { StatusDot } from "./StatusDot";
import { SHELL_SIDEBAR_ID } from "./ShellFrame";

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
  /** Starting, or fetching a model: its dots flicker over its face. Still a link. */
  busy?: boolean;
  /** Replies not yet read in this person's chats; a count on the tile's corner. */
  unread?: number;
  /** Pages this person may not see of this agent, in its right-click menu. */
  hiddenPages?: readonly RailAgentPage[];
  /** Shown there but not reachable. */
  disabledPages?: readonly RailAgentPage[];
};

/** An agent app's tile. */
export type RailApp = {
  kind: "app";
  appId: string;
  name: string;
  /** An icon of the set, by name; an unknown or missing one shows the name's first letter. */
  icon?: string | null;
  /** The person's own picture, shown instead of the icon: a URL. */
  picture?: string | null;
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

/** What a section is made of: a tile, or a folder of tiles of the same kind. */
export type RailEntry =
  | { type: "tile"; item: RailItem }
  | { type: "folder"; id: string; tiles: RailItem[]; open: boolean };

/** A folder's key in a gesture. */
export const folderKey = (id: string) => `folder:${id}`;

/** What a drag, a key press or a menu asks for. Keys are `railKey`s and `folderKey`s. */
export type RailGesture =
  | { kind: "reorder"; key: string; target: string; place: "before" | "after" }
  | { kind: "group"; key: string; target: string }
  | { kind: "add"; key: string; folder: string }
  | { kind: "step"; key: string; by: -1 | 1 }
  | { kind: "leave"; key: string }
  | { kind: "ungroup"; folder: string };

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
  /** The agents' tiles and folders, in the order they are shown. */
  agents: RailEntry[];
  /** The apps' tiles and folders, in the order they are shown. */
  apps: RailEntry[];
  /** The agent whose pages are open; its tile carries the marker. */
  activeAgentId?: string;
  /** The app open; its tile carries the marker. */
  activeAppId?: string;
  /**
   * Called when a tile is dropped, moved with Alt+↑ or Alt+↓, or chosen from a menu, with what was
   * asked. The rail never rearranges on its own: it shows what it is given. Tiles can be moved,
   * and folders have a menu, when it is set.
   */
  onArrange?: (section: RailSection, gesture: RailGesture) => void;
  /** Opens or closes a folder in place. */
  onToggleFolder?: (folderId: string) => void;
  /** The dashed "+" after the tiles; omit it for people who may not create one. */
  addHref?: string;
  addActive?: boolean;
  /** The same "+" as a button opening a dialog of these choices. Used in place of `addHref` when set. */
  createChoices?: RailCreateChoice[];
  /** A file that makes an agent is held over the rail: dots light around it, and the "+" is where it goes. */
  receiving?: boolean;
  /** The label of that "+". */
  createLabel?: string;
  /** Bringing something in from a file, a tile of its own after the "+". */
  onImport?: () => void;
  importLabel?: string;
  settingsHref: string;
  settingsActive?: boolean;
  /** Opens search; omit it where there is nothing to search. */
  onSearch?: () => void;
  /** The keys for the buttons at the foot, for their tooltips, e.g. "Ctrl K". */
  shortcuts?: { search?: string; theme?: string; settings?: string };
  /** Search is open. */
  searchActive?: boolean;
  /** Shuts or opens the column beside the rail; omit it on pages that have no column to shut. */
  sidebarToggle?: {
    collapsed: boolean;
    onToggle: () => void;
    /** Shown in the tooltip, e.g. "Ctrl B". */
    shortcut?: string;
  };
  /** The light and dark switch; omit it when the current look has only one of them. */
  onToggleTheme?: () => void;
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

/**
 * A tile is a key; the one that is open stays down, as a well. The well keeps a clear border: without
 * one, the border it gets back when it comes up would fade in from the text's color, a flash.
 */
const seat = (held?: boolean) =>
  held
    ? "translate-y-1 border border-transparent well-shell text-fg shadow-well"
    : "border border-border-strong bg-ground text-fg shadow-key-shell hover:border-border-hover active:translate-y-1 active:shadow-none";

/** Home and the foot's icons: flat until they are where you are, then held down like a tile. */
const iconSeat = (held?: boolean) => (held ? "well-shell text-fg shadow-well" : "text-muted hover:bg-surface hover:text-fg");

/** The marker that tells which tile is open. One element shared by all tiles, so it slides. */
function Marker({ id }: { id: string }) {
  return (
    <motion.span
      layoutId={id}
      aria-hidden
      className="absolute top-1/2 -left-8 h-22 w-2 -translate-y-1/2 rounded-pill bg-accent"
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

function RailLink({ label, href, active, marker, small, children, className, onClick, onContextMenu, menuOpen, agentId }: {
  /** The agent it opens: its portrait, where the app shows one, takes the place of the label. */
  agentId?: string;
  /** A square the size of the foot's buttons instead of a whole tile. */
  small?: boolean;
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
  const portrait = usePortraits() && !!agentId;
  return (
    <RailTip label={label} muted={menuOpen || portrait}>
      <a
        href={href}
        data-agent={agentId}
        aria-label={label}
        aria-current={active ? "page" : undefined}
        aria-haspopup={onContextMenu ? "menu" : undefined}
        aria-expanded={onContextMenu ? !!menuOpen : undefined}
        draggable={false}
        onClick={onClick}
        onContextMenu={onContextMenu}
        className={cx(TILE, small && "size-34!", className)}
      >
        {active && marker && <Marker id={marker} />}
        {children}
      </a>
    </RailTip>
  );
}

/** "Search · Ctrl K", or only the name while no keys are set for it. */
const withKeys = (name: string, keys?: string) => (keys ? `${name} · ${keys}` : name);

function RailButton({ icon, label, tip, active, marker, href, onSelect, expanded, controls }: {
  icon: IconName;
  label: string;
  /** The tooltip, when it says more than the name. */
  tip?: string;
  active?: boolean;
  marker?: string;
  href?: string;
  onSelect?: () => void;
  expanded?: boolean;
  controls?: string;
}) {
  // A square like Home: a bare icon needs no whole tile, and the foot's buttons stack tight.
  const cls = cx(
    "relative grid size-34 shrink-0 place-items-center rounded-lg transition-colors duration-[var(--vz-duration-base)]",
    iconSeat(active),
  );
  return (
    <RailTip label={tip ?? label}>
      {href !== undefined ? (
        <a href={href} aria-label={label} aria-current={active ? "page" : undefined} className={cls}>
          {active && marker && <Marker id={marker} />}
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

/** Where a dragged tile is, and what dropping it there would do. */
type DragState = {
  key: string;
  section: RailSection;
  /** The pointer, and where on the tile it took hold, so the picture stays under the same spot. */
  x: number;
  y: number;
  ox: number;
  oy: number;
  drop: Drop | null;
  /** After the let-go: the picture glides to where the tile now is (`{x, y}`), or fades if it is gone. */
  settle?: "pending" | "gone" | { x: number; y: number };
};

const MOVE_THRESHOLD = 5;

/**
 * The narrow strip at the left edge of the app: Home, a section of agent tiles and folders, a
 * section of app tiles and folders, and at the foot the theme, settings and the person. Choosing a
 * tile opens that agent's pages in the context sidebar beside it.
 *
 * Dragging is by pointer: over the middle of a tile it groups, over an edge or a gap it reorders.
 * The rail only reports the gesture (`onArrange`); what to do with it is the caller's.
 */
export function Rail({
  homeHref,
  homeActive,
  agents,
  apps,
  activeAgentId,
  activeAppId,
  onArrange,
  onToggleFolder,
  addHref,
  addActive,
  createChoices,
  receiving = false,
  createLabel = "Create",
  onImport,
  importLabel = "Import",
  settingsHref,
  settingsActive,
  onSearch,
  shortcuts,
  searchActive,
  sidebarToggle,
  onToggleTheme,
  agentMenu,
  user,
  className,
  ...rest
}: RailProps) {
  const marker = useId();
  const sections: Record<RailSection, RailEntry[]> = { agents, apps };
  const sectionOf = new Map<string, RailSection>();
  /** A tile's folder, by the tile's key. */
  const parentOf = new Map<string, string>();
  const folders = new Map<string, Extract<RailEntry, { type: "folder" }>>();
  const items = new Map<string, RailItem>();
  (["agents", "apps"] as const).forEach((section) => {
    for (const entry of sections[section]) {
      if (entry.type === "tile") {
        items.set(railKey(entry.item), entry.item);
        sectionOf.set(railKey(entry.item), section);
      } else {
        folders.set(folderKey(entry.id), entry);
        sectionOf.set(folderKey(entry.id), section);
        for (const tile of entry.tiles) {
          items.set(railKey(tile), tile);
          sectionOf.set(railKey(tile), section);
          parentOf.set(railKey(tile), entry.id);
        }
      }
    }
  });

  const nav = useRef<HTMLElement>(null);
  // A drop is not a click: the link under the pointer must not open.
  const dragged = useRef(false);
  const [drag, setDrag] = useState<DragState | null>(null);
  const dropRef = useRef<Drop | null>(null);
  const stopDrag = useRef<(() => void) | null>(null);
  useEffect(() => () => stopDrag.current?.(), []);
  // Whose right-click menu is open, and the tile it hangs from.
  const [menuFor, setMenuFor] = useState<string>();
  const menuAnchor = useRef<HTMLElement | null>(null);
  const [tileMenu, setTileMenu] = useState<string>();
  const [creating, setCreating] = useState(false);
  // What the last keyboard move did, for a screen reader.
  const [moved, setMoved] = useState("");

  const menuAgent = menuFor ? agents.concat(apps).flatMap((e) => (e.type === "tile" ? [e.item] : e.tiles)).find((i) => i.kind !== "app" && i.agentId === menuFor) : undefined;
  const nameOf = (key: string) => {
    const item = items.get(key);
    return item ? item.name : key.startsWith("folder:") ? "Folder" : "Tile";
  };

  const targetsFor = (section: RailSection): DragTarget[] => {
    const out: DragTarget[] = [];
    nav.current?.querySelectorAll<HTMLElement>(`[data-rail-key][data-rail-section="${section}"]`).forEach((node) => {
      const box = node.getBoundingClientRect();
      out.push({
        key: node.dataset.railKey!,
        type: node.dataset.railType as DragTarget["type"],
        top: box.top,
        height: box.height,
        parent: node.dataset.railParent ? folderKey(node.dataset.railParent) : undefined,
        pending: node.dataset.railPending === "true",
      });
    });
    return out;
  };

  /** Press on a tile or a folder: it becomes a drag once the pointer has moved a little. */
  const press = (e: ReactPointerEvent, key: string) => {
    const section = sectionOf.get(key);
    if (!onArrange || !section || e.button !== 0 || drag) return;
    const [x0, y0] = [e.clientX, e.clientY];
    const grabbed = e.currentTarget.getBoundingClientRect();
    const [ox, oy] = [x0 - grabbed.left, y0 - grabbed.top];
    const parent = parentOf.get(key);
    const dragging = { key, isFolder: key.startsWith("folder:"), parent: parent ? folderKey(parent) : undefined, parentSize: parent ? folders.get(folderKey(parent))?.tiles.length : undefined };
    let started = false;
    // Measured once, where everything stood before it began to make room: the tiles move live
    // while dragging, and a pointer over a tile's old place must keep meaning the same thing.
    let targets: DragTarget[] | null = null;
    const move = (ev: PointerEvent) => {
      if (!started) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < MOVE_THRESHOLD) return;
        started = true;
        dragged.current = true;
        targets = targetsFor(section);
      }
      const drop = hit(ev.clientY, dragging, targets ?? []);
      dropRef.current = drop;
      setDrag({ key, section, x: ev.clientX, y: ev.clientY, ox, oy, drop });
    };
    const finish = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", esc, true);
      stopDrag.current = null;
      dropRef.current = null;
      setTimeout(() => (dragged.current = false), 0);
      if (!started) return setDrag(null);
      // Let go: the picture glides to the tile's place once the list has settled there.
      setDrag((d) => d && { ...d, drop: null, settle: "pending" });
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          const node = nav.current?.querySelector<HTMLElement>(`[data-rail-key="${CSS.escape(key)}"]`);
          const box = node?.getBoundingClientRect();
          setDrag((d) => d && { ...d, settle: box ? { x: box.left, y: box.top } : "gone" });
        }),
      );
    };
    const up = () => {
      const drop = dropRef.current;
      finish();
      if (!started || !drop) return;
      if (drop.type === "reorder") onArrange(section, { kind: "reorder", key, target: drop.target, place: drop.place });
      else if (drop.type === "group") onArrange(section, { kind: "group", key, target: drop.target });
      else onArrange(section, { kind: "add", key, folder: drop.folder });
    };
    const esc = (ev: globalThis.KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.stopPropagation();
      dropRef.current = null;
      finish();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("keydown", esc, true);
    stopDrag.current = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", esc, true);
    };
  };

  /** Alt+↑ and Alt+↓ move a focused tile or folder one place. */
  const stepKey = (e: KeyboardEvent<HTMLElement>, key: string) => {
    const section = sectionOf.get(key);
    if (!onArrange || !section || !e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    const focused = document.activeElement as HTMLElement | null;
    const by = e.key === "ArrowUp" ? -1 : 1;
    onArrange(section, { kind: "step", key, by });
    setMoved(`${nameOf(key)} moved ${by < 0 ? "up" : "down"}`);
    // The tile moved with the focus in it: keep it there.
    requestAnimationFrame(() => focused?.focus());
  };

  const cueTarget = drag?.drop ? (drag.drop.type === "add" ? drag.drop.folder : drag.drop.target) : undefined;
  const entryKey = (e: RailEntry) => (e.type === "tile" ? railKey(e.item) : folderKey(e.id));
  // Among whole tiles and folders the others make room as the tile is carried, and no line is
  // needed. Into or out of a folder the list holds still and a line shows where it would land.
  const live = (() => {
    if (!drag || drag.drop?.type !== "reorder") return false;
    const list = sections[drag.section];
    return list.some((e) => entryKey(e) === drag.key) && list.some((e) => entryKey(e) === (drag.drop as { target: string }).target);
  })();
  const view: Record<RailSection, RailEntry[]> = { ...sections };
  if (live && drag && drag.drop?.type === "reorder") {
    const { target, place } = drag.drop;
    const next = sections[drag.section].filter((e) => entryKey(e) !== drag.key);
    const moved = sections[drag.section].find((e) => entryKey(e) === drag.key)!;
    const at = next.findIndex((e) => entryKey(e) === target) + (place === "after" ? 1 : 0);
    next.splice(at, 0, moved);
    view[drag.section] = next;
  }
  const cueFor = (key: string): "group" | "before" | "after" | undefined => {
    if (!drag?.drop || cueTarget !== key) return undefined;
    if (drag.drop.type === "reorder") return live ? undefined : drag.drop.place;
    return "group";
  };
  // The pointer shows what is held for as long as it is.
  useEffect(() => {
    if (!drag) return;
    const before = document.body.style.cursor;
    document.body.style.cursor = "grabbing";
    return () => void (document.body.style.cursor = before);
  }, [drag === null]);
  // The folder a member is being dragged out of turns dashed once the pointer has left it.
  const leaving = (() => {
    if (!drag?.drop) return undefined;
    const parent = parentOf.get(drag.key);
    if (!parent || !cueTarget) return undefined;
    return cueTarget === folderKey(parent) || parentOf.get(cueTarget) === parent ? undefined : parent;
  })();

  const cueMarks = (key: string) => {
    const cue = cueFor(key);
    return (
      <>
        {(cue === "before" || cue === "after") && (
          <span aria-hidden className={cx("absolute left-1/2 z-4 h-3 w-30 -translate-x-1/2 rounded-pill bg-ink", cue === "before" ? "-top-6" : "-bottom-6")} />
        )}
        {cue === "group" && (
          <span aria-hidden className="absolute -top-7 -right-7 z-4 grid size-16 place-items-center rounded-pill bg-ink text-ground ring-2 ring-shell">
            <Icon name="plus" size={10} />
          </span>
        )}
      </>
    );
  };

  /** One place in a list: it can be pressed to drag, is measured by the drag, and shows the cue. */
  const slot = (key: string, type: DragTarget["type"], node: ReactNode, o: { section: RailSection; parent?: string; pending?: boolean; movable?: boolean }) => {
    const cue = cueFor(key);
    return (
      <motion.li
        layout="position"
        transition={{ duration: motionDurations.base, ease: motionEases.standard }}
        key={key}
        data-rail-key={key}
        data-rail-type={type}
        data-rail-section={o.section}
        data-rail-parent={o.parent}
        data-rail-pending={o.pending ? "true" : undefined}
        aria-keyshortcuts={onArrange && !o.pending ? "Alt+ArrowUp Alt+ArrowDown" : undefined}
        onPointerDown={onArrange && o.movable !== false && !o.pending ? (e) => press(e, key) : undefined}
        onKeyDown={onArrange && !o.pending ? (e) => stepKey(e, key) : undefined}
        className={cx(
          // Never `transform`: motion writes it on every frame of a move, and a CSS transition on top makes the tile bounce.
          "relative rounded-lg transition-[scale,box-shadow,opacity] duration-[var(--vz-duration-base)]",
          onArrange && !o.pending && o.movable !== false && "cursor-grab touch-none select-none active:cursor-grabbing",
          drag?.key === key && "opacity-30",
          cue === "group" && "scale-110 ring-2 ring-ink",
        )}
      >
        {cueMarks(key)}
        {node}
      </motion.li>
    );
  };

  const appFace = (app: RailApp) => {
    if (app.picture) return <img src={app.picture} alt="" draggable={false} className="size-full rounded-[inherit] object-cover" />;
    const known = iconNames.includes(app.icon as IconName);
    return known ? (
      <Icon name={app.icon as IconName} size={18} />
    ) : (
      <span aria-hidden className="type-ui-medium uppercase">
        {Array.from(app.name.trim())[0] ?? "?"}
      </span>
    );
  };

  const appTile = (app: RailApp) => {
    const label = [app.name, app.draft ? "draft" : undefined, app.noDriver ? "no driver" : undefined, app.count ? `${app.count} new` : undefined]
      .filter(Boolean)
      .join(", ");
    const key = railKey(app);
    const inFolder = parentOf.has(key);
    return (
      <RailLink
        label={label}
        href={app.href}
        active={app.appId === activeAppId}
        marker={marker}
        className={cx(
          // A draft is unsettled: dashed and flat until it is a real app.
          app.draft ? cx("border border-dashed border-border-strong", app.appId === activeAppId ? "well-shell text-fg shadow-well" : "text-muted hover:text-fg") : seat(app.appId === activeAppId),
        )}
        onClick={(e) => dragged.current && e.preventDefault()}
        menuOpen={inFolder ? tileMenu === key : undefined}
        onContextMenu={
          inFolder && onArrange
            ? (e) => {
                e.preventDefault();
                menuAnchor.current = e.currentTarget;
                setTileMenu(key);
              }
            : undefined
        }
      >
        {appFace(app)}
        {app.count ? <UnreadBadge count={app.count} /> : null}
        {app.noDriver && <span aria-hidden className="absolute right-1 bottom-1 size-8 rounded-pill bg-retrying ring-2 ring-shell" />}
      </RailLink>
    );
  };

  // The agents this rail has shown being made: the first time one is drawn made, its face arrives.
  const [made] = useState(() => new Set<string>());
  for (const item of items.values()) if (item.kind !== "app" && item.pending) made.add(item.agentId);
  const agentFace = (a: RailAgent) => {
    const face = {
      size: "rail",
      seat: a.agentId === activeAgentId ? "well" : "key",
      agentId: a.agentId,
      image: a.imageSrc,
      live: a.state === "live" || a.state === "running",
      working: a.state === "running",
    } as const;
    if (a.busy)
      return (
        <>
          <Sigil {...face} working={false} className="opacity-40" />
          <DotGrid size={SIGIL_SIZES.rail.grid} motion="flicker" over className="absolute inset-0 items-center justify-center" />
        </>
      );
    return made.has(a.agentId) ? <SigilArrival {...face} onArrived={() => made.delete(a.agentId)} /> : <Sigil {...face} />;
  };

  const agentTile = (a: RailAgent) =>
    a.pending ? (
      // Not a link yet: there is nowhere to go until the agent exists. Its dots flicker until then,
      // whatever its face will be.
      <RailTip label={`Creating ${a.name}`}>
        <div
          aria-busy="true"
          aria-label={`Creating ${a.name}`}
          className={cx(TILE, "border border-dashed border-border-strong")}
        >
          <DotGrid size={SIGIL_SIZES.rail.grid} motion="flicker" />
        </div>
      </RailTip>
    ) : (
      <RailLink
        label={[a.name, a.busy && "getting ready", a.unread && `${a.unread} unread`].filter(Boolean).join(", ")}
        href={a.href}
        active={a.agentId === activeAgentId}
        marker={marker}
        className={seat(a.agentId === activeAgentId)}
        onClick={(e) => dragged.current && e.preventDefault()}
        menuOpen={agentMenu ? menuFor === a.agentId : undefined}
        agentId={a.agentId}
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
        {agentFace(a)}
        {a.unread ? <UnreadBadge count={a.unread} /> : null}
        <StatusDot state={a.state} />
      </RailLink>
    );

  const tileNode = (item: RailItem) => (item.kind === "app" ? appTile(item) : agentTile(item));

  const folderActive = (tiles: RailItem[]) =>
    tiles.some((t) => (t.kind === "app" ? t.appId === activeAppId : t.agentId === activeAgentId));

  const folderSlot = (entry: Extract<RailEntry, { type: "folder" }>, section: RailSection) => {
    const key = folderKey(entry.id);
    const label = folderLabel(entry.tiles);
    const unread = folderUnread(entry.tiles);
    const menu = onArrange
      ? (e: MouseEvent<HTMLElement>) => {
          e.preventDefault();
          menuAnchor.current = e.currentTarget;
          setTileMenu(key);
        }
      : undefined;
    if (!entry.open) {
      return slot(
        key,
        "folder",
        <RailTip label={label} muted={tileMenu === key}>
          <button
            type="button"
            aria-label={unread ? `${label}, ${unread} unread` : label}
            aria-expanded={false}
            aria-haspopup={menu ? "menu" : undefined}
            onClick={() => !dragged.current && onToggleFolder?.(entry.id)}
            onContextMenu={menu}
            className={cx(TILE, seat(), "p-4")}
          >
            {folderActive(entry.tiles) && <Marker id={marker} />}
            <FolderFace tiles={entry.tiles} />
            {unread ? <UnreadBadge count={unread} /> : null}
          </button>
        </RailTip>,
        { section },
      );
    }
    const cue = cueFor(key);
    return (
      <motion.li
        layout="position"
        transition={{ duration: motionDurations.base, ease: motionEases.standard }}
        key={key}
        className={cx("relative", drag?.key === key && "opacity-30")}
      >
        <div
          data-rail-open={entry.id}
          className={cx(
            "-mx-6 flex w-54 flex-col items-center gap-8 rounded-xl border px-6 pt-6 pb-8 transition-colors duration-[var(--vz-duration-base)]",
            leaving === entry.id ? "border-dashed border-ink bg-transparent" : "border-transparent well-shell shadow-well",
          )}
        >
          <button
            type="button"
            data-rail-key={key}
            data-rail-type="header"
            data-rail-section={section}
            aria-label={`Close folder, ${label}`}
            aria-expanded
            aria-keyshortcuts={onArrange ? "Alt+ArrowUp Alt+ArrowDown" : undefined}
            onClick={() => !dragged.current && onToggleFolder?.(entry.id)}
            onContextMenu={menu}
            onPointerDown={onArrange ? (e) => press(e, key) : undefined}
            onKeyDown={onArrange ? (e) => stepKey(e, key) : undefined}
            className={cx(
              "relative grid size-42 touch-none place-items-center rounded-md text-soft transition-colors hover:bg-border hover:text-fg",
              cue === "group" && "bg-border text-fg ring-2 ring-ink",
            )}
          >
            {cue === "before" && <span aria-hidden className="absolute -top-6 left-1/2 z-4 h-3 w-26 -translate-x-1/2 rounded-pill bg-ink" />}
            <Icon name="folder-open" size={22} />
          </button>
          <ul className="m-0 flex list-none flex-col items-center gap-8 p-0">
            {entry.tiles.map((item) =>
              slot(railKey(item), "member", tileNode(item), { section, parent: entry.id, pending: item.kind !== "app" && item.pending }),
            )}
          </ul>
        </div>
      </motion.li>
    );
  };

  const sectionList = (section: RailSection) => (
    <ul className="m-0 flex list-none flex-col items-center gap-10 p-0">
      {view[section].map((entry) =>
        entry.type === "folder"
          ? folderSlot(entry, section)
          : slot(railKey(entry.item), "tile", tileNode(entry.item), {
              section,
              pending: entry.item.kind !== "app" && entry.item.pending,
            }),
      )}
    </ul>
  );

  /** What is carried: the tile itself, lifted, under the pointer where it was taken. */
  const ghost = drag ? (() => {
    const folder = folders.get(drag.key);
    const item = items.get(drag.key);
    if (!folder && !item) return null;
    const settling = drag.settle;
    const there = typeof settling === "object" ? settling : { x: drag.x - drag.ox, y: drag.y - drag.oy };
    return createPortal(
      <motion.span
        aria-hidden
        initial={{ x: drag.x - drag.ox, y: drag.y - drag.oy, scale: 1, opacity: 1 }}
        animate={
          settling === "gone"
            ? { opacity: 0, scale: 0.6 }
            : settling === undefined
              ? { x: there.x, y: there.y, scale: 1.1, opacity: 1 }
              : { x: there.x, y: there.y, scale: 1, opacity: 1 }
        }
        transition={
          settling === undefined
            ? { x: { duration: 0 }, y: { duration: 0 }, scale: { type: "spring", stiffness: 600, damping: 30 } }
            : { type: "spring", stiffness: 520, damping: 38 }
        }
        onAnimationComplete={() => settling !== undefined && settling !== "pending" && setDrag(null)}
        className={cx(
          "pointer-events-none fixed top-0 left-0 z-70 grid size-42 place-items-center rounded-lg shadow-lift",
          (folder || item?.kind === "app") && "border border-border-strong bg-ground text-fg", folder && "p-4",
        )}
      >
        {folder ? (
          <FolderFace tiles={folder.tiles} />
        ) : item?.kind === "app" ? (
          appFace(item)
        ) : item ? (
          <Sigil size="rail" seat="key" agentId={item.agentId} image={item.imageSrc} />
        ) : null}
      </motion.span>,
      document.body,
    );
  })() : null;

  const hasApps = apps.length > 0;
  const tileMenuFolder = tileMenu ? folders.get(tileMenu) : undefined;
  const tileMenuItem = tileMenu && !tileMenuFolder ? items.get(tileMenu) : undefined;

  return (
    <nav ref={nav} aria-label={hasApps ? "Agents and apps" : "Agents"} className={cx("flex h-full w-66 shrink-0 flex-col items-center gap-10 bg-shell pt-32 pb-32", receiving && "relative isolate", className)} {...rest}>
      {receiving && <DropField className="-z-10" />}
      {/* Home has no frame, so a whole tile under it reads as a gap: this one is shorter, and the
          rule under it sits as far from the icon as from the first tile. */}
      <RailLink label="Home" href={homeHref} active={homeActive} marker={marker} small className={iconSeat(homeActive)}>
        <Icon name="home" size={20} />
      </RailLink>
      <span aria-hidden className="-mt-6 h-px w-22 bg-border-hover" />
      {/* The list clips where it scrolls: this room keeps a first tile's badge, which stands 6px
          above the tile with its ring, inside it without moving anything. */}
      <div className="-mt-6 flex min-h-0 w-full flex-1 flex-col items-center gap-10 overflow-y-auto overflow-x-clip pt-6 [scrollbar-width:none]">
        {sectionList("agents")}
        {hasApps && (
          <>
            {agents.length > 0 && <span aria-hidden className="h-px w-22 bg-border-hover" />}
            {sectionList("apps")}
          </>
        )}
        {onArrange && (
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
                "border border-dashed hover:text-fg",
                // A file held over the rail lights the tile that would take it.
                receiving && !onImport ? "border-solid border-fg bg-ground text-fg" : creating ? "border-border-hover bg-surface text-fg" : "border-border-strong text-muted hover:border-border-hover",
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
              "border border-dashed",
              addActive ? "border-border-hover well-shell text-fg shadow-well" : "border-border-strong text-muted hover:border-border-hover hover:text-fg",
            )}
          >
            <Icon name="plus" size={16} />
          </RailLink>
        ) : null}
        {onImport && (
          <RailTip label={importLabel}>
            <button
              type="button"
              aria-label={importLabel}
              onClick={onImport}
              className={cx(
                TILE,
                "border border-dashed hover:text-fg",
                receiving ? "border-solid border-fg bg-ground text-fg" : "border-border-strong text-muted hover:border-border-hover",
              )}
            >
              <Icon name="download" size={16} />
            </button>
          </RailTip>
        )}
      </div>
      <div className="flex flex-col items-center">
        {onSearch && <RailButton icon="search" label="Search" tip={withKeys("Search", shortcuts?.search)} active={searchActive} onSelect={onSearch} />}
        {sidebarToggle && (
          <RailButton
            icon={sidebarToggle.collapsed ? "sidebar-expand" : "sidebar-collapse"}
            label={sidebarToggle.collapsed ? "Expand sidebar" : "Collapse sidebar"}
            tip={withKeys(sidebarToggle.collapsed ? "Expand sidebar" : "Collapse sidebar", sidebarToggle.shortcut)}
            onSelect={sidebarToggle.onToggle}
            expanded={!sidebarToggle.collapsed}
            controls={SHELL_SIDEBAR_ID}
          />
        )}
        {onToggleTheme && <RailButton icon="theme" label="Theme" tip={withKeys("Theme", shortcuts?.theme)} onSelect={onToggleTheme} />}
        <RailButton icon="settings" label="Settings" tip={withKeys("Settings", shortcuts?.settings)} href={settingsHref} active={settingsActive} marker={marker} />
      </div>
      <span aria-hidden className="-my-4 h-px w-22 bg-border" />
      {user}
      {ghost}
      {createChoices && (
        <RailCreateDialog
          open={creating}
          label={createLabel}
          choices={createChoices}
          onClose={() => setCreating(false)}
        />
      )}
      <Presence>
        {agentMenu && menuAgent && menuAgent.kind !== "app" && (
          <RailAgentMenu
            key={menuAgent.agentId}
            anchor={menuAnchor}
            name={menuAgent.name}
            active={menuAgent.agentId === activeAgentId ? agentMenu.activePage : undefined}
            hiddenPages={menuAgent.hiddenPages}
            disabledPages={menuAgent.disabledPages}
            onNew={() => agentMenu.onNew(menuAgent.agentId)}
            onSelect={(page) => agentMenu.onSelect(menuAgent.agentId, page)}
            onLeave={
              onArrange && parentOf.has(railKey(menuAgent))
                ? () => onArrange("agents", { kind: "leave", key: railKey(menuAgent) })
                : undefined
            }
            onClose={() => setMenuFor(undefined)}
          />
        )}
        {onArrange && tileMenuFolder && (
          <RailTileMenu
            key={tileMenu}
            anchor={menuAnchor}
            label={folderLabel(tileMenuFolder.tiles)}
            items={[
              {
                id: "ungroup",
                label: "Ungroup",
                icon: "undo",
                onSelect: () => onArrange(sectionOf.get(tileMenu!)!, { kind: "ungroup", folder: tileMenu! }),
              },
            ]}
            onClose={() => setTileMenu(undefined)}
          />
        )}
        {onArrange && tileMenuItem && tileMenuItem.kind === "app" && (
          <RailTileMenu
            key={tileMenu}
            anchor={menuAnchor}
            label={tileMenuItem.name}
            items={[
              {
                id: "leave",
                label: "Move out of folder",
                icon: "arrow-up-right",
                onSelect: () => onArrange("apps", { kind: "leave", key: tileMenu! }),
              },
            ]}
            onClose={() => setTileMenu(undefined)}
          />
        )}
      </Presence>
    </nav>
  );
}
