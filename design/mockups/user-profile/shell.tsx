// The shell around the screens, from the real components.
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { AgentMenu, ContextSidebar, Floating, Icon, IconButton, Menu, MenuDivider, MenuItem, NavItem, PageBar, PageCrown, PageHeader, Rail, SessionList, SettingsNav, ShellFrame, SidebarAgent, type AgentProfile, type RailEntry } from "../../src/index";
import { useDismiss } from "../../src/lib/dismiss";
import { Face, faceOf, go, person, Role, usePeople } from "./people";

export const PROFILES: Record<string, AgentProfile> = { aria: { style: "sigil", color: "blue" }, milo: { style: "pixel", color: "orange" }, nori: { style: "bauhaus", color: "green" } };
const TILES: RailEntry[] = ["Aria", "Milo", "Nori"].map((name) => ({ type: "tile", item: { agentId: name.toLowerCase(), name, state: "live", href: "#h2" } }));

/** The person at the rail's foot. Their menu gains "Your profile"; today it only signs out. */
function RailMe({ shown }: { shown: boolean }) {
  usePeople();
  const me = person("danu")!;
  const [open, setOpen] = useState(shown);
  useEffect(() => setOpen(shown), [shown]);
  const anchor = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [, settled] = useState(0);
  useEffect(() => settled(1), []);
  useDismiss(open, () => setOpen(false), panel, anchor);
  return (
    <div ref={anchor} className="flex w-full justify-center">
      <span className="flex h-31 items-center">
        <button type="button" data-person={me.id} data-no-portrait={open || undefined} aria-label={me.name} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)} className={`flex rounded-md hover:opacity-80 ${open ? "ring-2 ring-border-hover ring-offset-2 ring-offset-shell" : ""}`}><Face src={faceOf(me)} size={26} /></button>
      </span>
      {open && anchor.current && (
        <Floating anchor={anchor} side="right" gap={8} ref={panel}>
          <Menu aria-label="Account" className="w-240">
            <div className="flex items-center gap-10 pt-4 pr-4 pb-6 pl-8">
              <Face src={faceOf(me)} size={40} />
              <span className="flex min-w-0 flex-1 flex-col gap-2">
                <span className="flex items-center gap-8"><span className="truncate type-ui-strong text-fg">{me.name}</span><Role>{me.role}</Role></span>
                <span className="truncate type-mono-xs text-faint">@{me.id}</span>
              </span>
            </div>
            <MenuDivider />
            <MenuItem icon="user" label="Your profile" selected={false} onClick={() => { setOpen(false); go("u1"); }} />
            <MenuItem icon="smile" label="Change your avatar" selected={false} onClick={() => { setOpen(false); go("u2"); }} />
            <MenuDivider />
            <MenuItem icon="logout" label="Sign out" selected={false} onClick={() => setOpen(false)} />
          </Menu>
        </Floating>
      )}
    </div>
  );
}

const ChatSide = () => (
  <ContextSidebar hrefFor={() => "#h2"} facts={{ usage: "$0.42" }} agent={<AgentMenu trigger={<SidebarAgent agentId="aria" name="Aria" state="live" />} onSelect={() => {}} />}>
    <SessionList onNew={() => {}} groups={[{ label: "Today", items: [{ key: "1", title: "Trip to Yogyakarta", time: "now", href: "#h2", active: true }, { key: "2", title: "Reading list for March", time: "2h", href: "#h2" }] }]} />
  </ContextSidebar>
);

/** A space's column, as the Spaces mockup draws it. */
const RoomSide = () => (
  <nav aria-label="Space" className="flex h-full w-256 shrink-0 flex-col gap-8 bg-shell pt-32 pr-12 pb-32 pl-0">
    <div className="flex min-h-46 w-full shrink-0 items-center gap-10 px-8 py-4">
      <span aria-hidden className="grid size-32 shrink-0 place-items-center rounded-md border border-border-strong bg-ground text-fg"><Icon name="flag" size={16} /></span>
      <span className="flex min-w-0 flex-1 flex-col gap-2"><span className="truncate type-body-strong text-fg">Launch</span><span className="type-mono-xs text-faint">3 people · 2 agents</span></span>
    </div>
    <span className="flex h-34 items-center pl-10 type-mono-xs text-faint">Rooms</span>
    {["general", "deployment-room", "incidents"].map((r) => <NavItem key={r} icon="channels" label={r} href="#h1" active={r === "deployment-room"} />)}
  </nav>
);

export function Shell({ at, onTheme, children }: { at: string; onTheme: () => void; children: ReactNode }) {
  const chat = at === "h1" || at === "h2" || at === "m1";
  const rail = (
    <Rail homeHref="#h2" homeActive={false} activeAgentId={chat && at !== "h1" ? "aria" : undefined} agents={TILES} apps={[]} createLabel="New" createChoices={[]} settingsHref="#u1" onSearch={() => {}}
      sidebarToggle={{ collapsed: false, onToggle: () => {} }} onToggleTheme={onTheme} user={<RailMe shown={at === "m1"} />} />
  );
  return <ShellFrame rail={rail} sidebar={at === "h1" ? <RoomSide /> : chat ? <ChatSide /> : <SettingsNav active={at === "h3" ? "users" : "profile"} hrefFor={(p) => (p === "users" ? "#h3" : "#u1")} />} sidebarKey={at === "h1" ? "space" : chat ? "aria" : "settings"}>{children}</ShellFrame>;
}

export const Bell = () => <IconButton variant="ghost" icon="bell" aria-label="Notifications" count={2} />;

/** webui's PageFrame: the bar floats, the page scrolls under it. */
export function Page({ title, actions, children, wide }: { title: string; actions?: ReactNode; children: ReactNode; wide?: boolean }) {
  const [melting, setMelting] = useState(false);
  return (
    <div className="relative isolate flex min-h-0 flex-1 flex-col" style={{ "--page-top": "56px", "--melt-at": "56px" } as CSSProperties}>
      <PageCrown />
      <div className="pointer-events-none absolute inset-x-0 top-0 z-20 [&>*]:pointer-events-auto"><PageBar wrap actions={<>{actions}<Bell /></>}><PageHeader title={title} size="bar" /></PageBar></div>
      <div onScroll={(e) => setMelting(e.currentTarget.scrollTop > 0)} data-melting={melting || undefined} className="melt-under flex min-h-0 flex-1 flex-col overflow-y-auto pt-(--page-top)">
        <div className={`mx-auto flex min-h-full w-full flex-col px-16 py-20 sm:px-24 sm:py-24 ${wide ? "max-w-5xl" : "max-w-3xl"}`}>{children}</div>
      </div>
    </div>
  );
}

export function Over({ close, onClose = () => go(close!), flush, children }: { close?: string; onClose?: () => void; /** To the edges, on a phone. */ flush?: boolean; children: ReactNode }) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && !document.querySelector("dialog[open]") && onClose();
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  });
  return <div className={`absolute inset-0 z-40 flex overflow-y-auto bg-ground/60 ${flush ? "" : "p-20"}`} onPointerDown={(e) => e.target === e.currentTarget && onClose()}><div className={flush ? "min-h-full w-full" : "m-auto"}>{children}</div></div>;
}
